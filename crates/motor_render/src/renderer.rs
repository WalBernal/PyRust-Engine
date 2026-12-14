//! El renderizador: dueño de todos los recursos de GPU de una ventana.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use motor_core::math::{Rect, Vec2, vec2};
use motor_core::{Color, profile};
use winit::event_loop::OwnedDisplayHandle;
use winit::window::Window;

use crate::atlas::{AtlasRegion, ShelfPacker};
use crate::batch::{self, Batch, Instance, QuadKey};
use crate::camera::{Camera2D, screen_projection};
use crate::draw::{
    Command, DrawList, FontId, QuadCmd, QuadSource, Space, TexRegion, TextCmd, TextureId,
};
use crate::text::{FontError, GlyphAtlas, GlyphQuad, LayoutStatus, MAX_GLYPH_PX, TextSystem};

/// Textura interna con las formas básicas y los glifos de texto.
const BUILTIN: TextureId = TextureId(0);
const ATLAS_SIZE: u32 = 2048;
const ATLAS_PADDING: u32 = 2;
/// Tamaño del disco (para círculos) dentro del atlas interno.
const DISK_SIZE: u32 = 128;
/// El disco tiene 1 px de margen para el borde suavizado: lo compensamos al dibujar.
const DISK_SCALE: f32 = (DISK_SIZE as f32 / 2.0) / (DISK_SIZE as f32 / 2.0 - 1.0);
const INITIAL_INSTANCES: usize = 1024;

/// Cómo se filtra una textura al ampliarla o reducirla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextureFilter {
    /// Suave (interpola píxeles vecinos). Para ilustraciones y fotos.
    #[default]
    Linear,
    /// Píxeles nítidos, sin suavizar. Para *pixel art*.
    Nearest,
}

/// Errores al crear o cargar texturas.
#[derive(Debug)]
pub enum TextureError {
    /// No se pudo leer el archivo.
    Io(PathBuf, std::io::Error),
    /// El archivo no es una imagen válida o el formato no está soportado.
    Decode(image::ImageError),
    /// Los datos no coinciden con el tamaño indicado o el tamaño no es válido.
    InvalidData(String),
    /// El renderizador todavía no existe (la ventana no se ha creado).
    NotReady,
}

impl fmt::Display for TextureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(path, e) => write!(f, "no se pudo leer {}: {e}", path.display()),
            Self::Decode(e) => write!(f, "imagen no válida: {e}"),
            Self::InvalidData(e) => write!(f, "datos de textura no válidos: {e}"),
            Self::NotReady => write!(f, "el renderizador aún no está listo"),
        }
    }
}

impl std::error::Error for TextureError {}

impl From<image::ImageError> for TextureError {
    fn from(e: image::ImageError) -> Self {
        Self::Decode(e)
    }
}

/// Errores al iniciar el renderizado.
#[derive(Debug)]
pub enum RenderError {
    /// No se pudo crear la superficie de dibujo de la ventana.
    Surface(wgpu::CreateSurfaceError),
    /// No hay ninguna GPU (adaptador) compatible.
    Adapter(wgpu::RequestAdapterError),
    /// La GPU no aceptó crear el dispositivo lógico.
    Device(wgpu::RequestDeviceError),
    /// La GPU no puede presentar imágenes en esta ventana.
    IncompatibleSurface,
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Surface(e) => write!(f, "no se pudo crear la superficie de dibujo: {e}"),
            Self::Adapter(e) => write!(f, "no se encontró una GPU compatible: {e}"),
            Self::Device(e) => write!(f, "no se pudo inicializar la GPU: {e}"),
            Self::IncompatibleSurface => write!(f, "la GPU no puede dibujar en esta ventana"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<wgpu::CreateSurfaceError> for RenderError {
    fn from(e: wgpu::CreateSurfaceError) -> Self {
        Self::Surface(e)
    }
}

impl From<wgpu::RequestAdapterError> for RenderError {
    fn from(e: wgpu::RequestAdapterError) -> Self {
        Self::Adapter(e)
    }
}

impl From<wgpu::RequestDeviceError> for RenderError {
    fn from(e: wgpu::RequestDeviceError) -> Self {
        Self::Device(e)
    }
}

/// Estadísticas del último cuadro dibujado.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameStats {
    /// Cuadriláteros dibujados (sprites, formas y letras).
    pub quads: u32,
    /// Llamadas de dibujo a la GPU. Cuantas menos, mejor.
    pub draw_calls: u32,
    /// Cuadriláteros que no se enviaron por caer fuera de la vista (*culling*).
    pub culled: u32,
}

struct GpuTexture {
    texture: wgpu::Texture,
    bind_group: wgpu::BindGroup,
    size: (u32, u32),
}

/// Dueño de todos los recursos de GPU de una ventana.
pub struct Renderer {
    instance: wgpu::Instance,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    /// Variante sRGB del formato de la superficie: los colores lineales se ven "gamma correctos".
    view_format: wgpu::TextureFormat,
    adapter_info: wgpu::AdapterInfo,
    minimized: bool,
    can_capture: bool,

    pipeline: wgpu::RenderPipeline,
    texture_layout: wgpu::BindGroupLayout,
    sampler_linear: wgpu::Sampler,
    sampler_nearest: wgpu::Sampler,
    globals_world: wgpu::Buffer,
    globals_screen: wgpu::Buffer,
    globals_world_bind: wgpu::BindGroup,
    globals_screen_bind: wgpu::BindGroup,
    instance_buffer: wgpu::Buffer,
    instance_capacity: usize,
    textures: Vec<GpuTexture>,

    text: TextSystem,
    packer: ShelfPacker,
    white_uv: [f32; 4],
    disk_uv: [f32; 4],
    atlas_full: bool,

    // Memoria reutilizada entre cuadros (evita reservar en cada cuadro).
    keys: Vec<QuadKey>,
    instances: Vec<Instance>,
    batches: Vec<Batch>,
    glyphs: Vec<GlyphQuad>,
    scratch: batch::Scratch,
    /// Cuadriláteros descartados en el último cuadro por caer fuera de la vista.
    culled: u32,

    screenshot: Option<PathBuf>,
    stats: FrameStats,
}

impl Renderer {
    /// Inicializa la GPU y la conecta con `window`.
    pub async fn new(
        display: OwnedDisplayHandle,
        window: Arc<Window>,
        vsync: bool,
    ) -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle(
            Box::new(display),
        ));
        let surface = instance.create_surface(Arc::clone(&window))?;

        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                ..Default::default()
            })
            .await?;
        let adapter_info = adapter.get_info();
        log::info!(
            "GPU: {} ({:?}, {:?})",
            adapter_info.name,
            adapter_info.backend,
            adapter_info.device_type
        );

        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("motor"),
                ..Default::default()
            })
            .await?;

        let caps = surface.get_capabilities(&adapter);
        let Some(&format) = caps.formats.first() else {
            return Err(RenderError::IncompatibleSurface);
        };
        let view_format = format.add_srgb_suffix();
        // Para hacer capturas de pantalla necesitamos poder copiar desde la superficie.
        let can_capture = caps.usages.contains(wgpu::TextureUsages::COPY_SRC);
        let mut usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        if can_capture {
            usage |= wgpu::TextureUsages::COPY_SRC;
        }

        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            view_formats: vec![view_format],
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            desired_maximum_frame_latency: 2,
            present_mode: present_mode(vsync),
        };

        // --- Pipeline de sprites -------------------------------------------
        let shader = device.create_shader_module(wgpu::include_wgsl!("sprite.wgsl"));

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("motor_globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(64),
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("motor_texture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("motor_sprites"),
            bind_group_layouts: &[Some(&globals_layout), Some(&texture_layout)],
            immediate_size: 0,
        });

        const ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
            0 => Float32x2, // position
            1 => Float32x2, // size
            2 => Float32x2, // anchor
            3 => Float32,   // rotation
            4 => Float32x4, // uv
            5 => Float32x4, // color
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("motor_sprites"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &ATTRIBUTES,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: view_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let sampler = |label, filter| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                ..Default::default()
            })
        };
        let sampler_linear = sampler("motor_linear", wgpu::FilterMode::Linear);
        let sampler_nearest = sampler("motor_nearest", wgpu::FilterMode::Nearest);

        let globals_buffer = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: 64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let globals_world = globals_buffer("motor_globals_world");
        let globals_screen = globals_buffer("motor_globals_screen");
        let globals_bind = |buffer: &wgpu::Buffer| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("motor_globals"),
                layout: &globals_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffer.as_entire_binding(),
                }],
            })
        };
        let globals_world_bind = globals_bind(&globals_world);
        let globals_screen_bind = globals_bind(&globals_screen);

        let instance_buffer = create_instance_buffer(&device, INITIAL_INSTANCES);

        let mut renderer = Self {
            instance,
            window,
            surface,
            device,
            queue,
            config,
            view_format,
            adapter_info,
            minimized: size.width == 0 || size.height == 0,
            can_capture,
            pipeline,
            texture_layout,
            sampler_linear,
            sampler_nearest,
            globals_world,
            globals_screen,
            globals_world_bind,
            globals_screen_bind,
            instance_buffer,
            instance_capacity: INITIAL_INSTANCES,
            textures: Vec::new(),
            text: TextSystem::new(),
            packer: ShelfPacker::new(ATLAS_SIZE, ATLAS_SIZE, ATLAS_PADDING),
            white_uv: [0.0; 4],
            disk_uv: [0.0; 4],
            atlas_full: false,
            keys: Vec::new(),
            instances: Vec::new(),
            batches: Vec::new(),
            glyphs: Vec::new(),
            scratch: batch::Scratch::default(),
            culled: 0,
            screenshot: None,
            stats: FrameStats::default(),
        };

        // --- Atlas interno: disco para círculos + glifos de texto ----------
        let builtin = renderer.add_texture(
            ATLAS_SIZE,
            ATLAS_SIZE,
            None,
            TextureFilter::Linear,
            "motor_atlas",
        );
        debug_assert_eq!(builtin, BUILTIN);
        renderer.reserve_disk();
        renderer.write_atlas(
            AtlasRegion {
                x: 0,
                y: 0,
                w: DISK_SIZE,
                h: DISK_SIZE,
            },
            &disk_pixels(DISK_SIZE),
        );
        let a = ATLAS_SIZE as f32;
        let d = DISK_SIZE as f32;
        renderer.disk_uv = [0.0, 0.0, d / a, d / a];
        // El centro del disco es blanco opaco: de ahí sacan su color los rectángulos.
        let c = d / 2.0;
        renderer.white_uv = [(c - 1.0) / a, (c - 1.0) / a, (c + 1.0) / a, (c + 1.0) / a];

        if !renderer.minimized {
            renderer.configure();
        }
        Ok(renderer)
    }

    /// Información de la GPU elegida (nombre, backend...).
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter_info
    }

    /// Tamaño actual de la superficie en píxeles físicos.
    pub fn size(&self) -> (u32, u32) {
        (self.config.width, self.config.height)
    }

    /// Indica si la sincronización vertical está activa.
    pub fn vsync(&self) -> bool {
        self.config.present_mode == wgpu::PresentMode::AutoVsync
    }

    /// Estadísticas del último cuadro.
    pub fn stats(&self) -> FrameStats {
        self.stats
    }

    /// Ajusta la superficie al nuevo tamaño de la ventana.
    pub fn resize(&mut self, width: u32, height: u32) {
        // Una ventana minimizada mide 0×0 y no se puede configurar.
        self.minimized = width == 0 || height == 0;
        if self.minimized {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.configure();
    }

    /// Activa o desactiva la sincronización vertical (limitar FPS a la pantalla).
    pub fn set_vsync(&mut self, vsync: bool) {
        self.config.present_mode = present_mode(vsync);
        if !self.minimized {
            self.configure();
        }
    }

    // --- Texturas ------------------------------------------------------------

    /// Crea una textura a partir de píxeles RGBA (8 bits por canal, sRGB, filas de arriba abajo).
    pub fn create_texture(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
        filter: TextureFilter,
    ) -> Result<TextureId, TextureError> {
        let max = self.device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > max || height > max {
            return Err(TextureError::InvalidData(format!(
                "tamaño {width}×{height} fuera de rango (1..={max})"
            )));
        }
        let expected = width as usize * height as usize * 4;
        if rgba.len() != expected {
            return Err(TextureError::InvalidData(format!(
                "se esperaban {expected} bytes para {width}×{height} RGBA y hay {}",
                rgba.len()
            )));
        }
        Ok(self.add_texture(width, height, Some(rgba), filter, "motor_texture"))
    }

    /// Carga una imagen PNG desde memoria (por ejemplo con `include_bytes!`).
    pub fn load_texture_bytes(
        &mut self,
        bytes: &[u8],
        filter: TextureFilter,
    ) -> Result<TextureId, TextureError> {
        let image = image::load_from_memory(bytes)?.to_rgba8();
        let (w, h) = image.dimensions();
        self.create_texture(w, h, image.as_raw(), filter)
    }

    /// Carga una imagen PNG desde un archivo.
    pub fn load_texture(
        &mut self,
        path: impl AsRef<Path>,
        filter: TextureFilter,
    ) -> Result<TextureId, TextureError> {
        let path = path.as_ref();
        let bytes = std::fs::read(path).map_err(|e| TextureError::Io(path.to_owned(), e))?;
        let id = self.load_texture_bytes(&bytes, filter)?;
        log::debug!("textura cargada: {}", path.display());
        Ok(id)
    }

    /// Sustituye el contenido de una textura existente (el `TextureId` sigue
    /// siendo válido). Se usa para la recarga en caliente: todo lo que dibuja
    /// con ese identificador pasa a verse con la imagen nueva.
    pub fn replace_texture(
        &mut self,
        id: TextureId,
        width: u32,
        height: u32,
        rgba: &[u8],
        filter: TextureFilter,
    ) -> Result<(), TextureError> {
        if id == BUILTIN || id.0 as usize >= self.textures.len() {
            return Err(TextureError::InvalidData(format!(
                "la textura {} no existe o no se puede reemplazar",
                id.0
            )));
        }
        let max = self.device.limits().max_texture_dimension_2d;
        if width == 0 || height == 0 || width > max || height > max {
            return Err(TextureError::InvalidData(format!(
                "tamaño {width}×{height} fuera de rango (1..={max})"
            )));
        }
        if rgba.len() != width as usize * height as usize * 4 {
            return Err(TextureError::InvalidData(format!(
                "se esperaban {} bytes y hay {}",
                width as usize * height as usize * 4,
                rgba.len()
            )));
        }
        self.textures[id.0 as usize] =
            self.build_texture(width, height, Some(rgba), filter, "motor_texture");
        Ok(())
    }

    /// Tamaño en píxeles de una textura.
    pub fn texture_size(&self, id: TextureId) -> Option<(u32, u32)> {
        self.textures.get(id.0 as usize).map(|t| t.size)
    }

    // --- Texto -----------------------------------------------------------------

    /// Carga una fuente TrueType/OpenType desde un archivo.
    pub fn load_font(&mut self, path: impl AsRef<Path>) -> Result<FontId, FontError> {
        self.text.load_font(path.as_ref())
    }

    /// Carga una fuente TrueType/OpenType desde memoria.
    pub fn load_font_bytes(&mut self, bytes: &[u8]) -> Result<FontId, FontError> {
        self.text.load_font_bytes(bytes)
    }

    /// Ancho y alto aproximados que ocupará un texto de tamaño `size`.
    pub fn measure_text(&mut self, text: &str, font: FontId, size: f32) -> Vec2 {
        self.text.measure(text, font, size)
    }

    // --- Capturas --------------------------------------------------------------

    /// Guarda el próximo cuadro como imagen PNG en `path`.
    pub fn request_screenshot(&mut self, path: impl Into<PathBuf>) {
        self.screenshot = Some(path.into());
    }

    // --- Dibujo ----------------------------------------------------------------

    /// Dibuja un cuadro: limpia con `clear` y dibuja `list` vista desde `camera`.
    pub fn render(&mut self, list: &DrawList, camera: &Camera2D, clear: Color) {
        self.stats = FrameStats::default();
        if self.minimized {
            return;
        }

        let viewport = (self.config.width, self.config.height);
        let world = camera.view_projection(viewport).to_cols_array();
        let screen = screen_projection(viewport).to_cols_array();
        self.queue
            .write_buffer(&self.globals_world, 0, bytemuck::cast_slice(&world));
        self.queue
            .write_buffer(&self.globals_screen, 0, bytemuck::cast_slice(&screen));

        // 1. Órdenes → cuadriláteros → batches
        {
            let _z = profile::zone("GPU");
            {
                let _z = profile::zone("preparar");
                let visible = camera.visible_size(viewport);
                let views = Views {
                    world: Rect::from_center_size(camera.position, visible),
                    screen: Rect::from_corners(
                        Vec2::ZERO,
                        vec2(viewport.0 as f32, viewport.1 as f32),
                    ),
                };
                self.resolve(list, camera.pixels_per_unit(viewport), views);
            }
            {
                let _z = profile::zone("ordenar");
                batch::build(
                    &mut self.keys,
                    &mut self.instances,
                    &mut self.batches,
                    &mut self.scratch,
                );
            }
            let _z = profile::zone("subir");
            self.upload_instances();
        }

        // 2. Imagen de la ventana en la que dibujar (con vsync, aquí se espera a la pantalla)
        let Some(frame) = self.acquire_frame() else {
            return;
        };
        let presenting = profile::zone("presentar");
        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.view_format),
            ..Default::default()
        });

        // 3. Grabar comandos
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("motor_main"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(to_wgpu_color(clear)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            if !self.batches.is_empty() {
                pass.set_pipeline(&self.pipeline);
                pass.set_vertex_buffer(0, self.instance_buffer.slice(..));
                for batch in &self.batches {
                    let Some(texture) = self.textures.get(batch.texture.0 as usize) else {
                        continue;
                    };
                    let globals = match batch.space {
                        Space::World => &self.globals_world_bind,
                        Space::Screen => &self.globals_screen_bind,
                    };
                    pass.set_bind_group(0, globals, &[]);
                    pass.set_bind_group(1, &texture.bind_group, &[]);
                    pass.draw(0..4, batch.instances.clone());
                    self.stats.draw_calls += 1;
                }
            }
        }
        self.stats.quads = self.instances.len() as u32;
        self.stats.culled = self.culled;

        let capture = self.prepare_capture(&mut encoder, &frame.texture);

        // 4. Enviar y presentar
        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(frame);
        drop(presenting);
        profile::counter("cuadriláteros", u64::from(self.stats.quads));
        profile::counter("fuera de la vista", u64::from(self.culled));
        profile::counter("llamadas de dibujo", u64::from(self.stats.draw_calls));

        if let Some(capture) = capture {
            match self.finish_capture(&capture) {
                Ok(()) => log::info!("captura guardada en {}", capture.path.display()),
                Err(e) => log::error!("no se pudo guardar la captura: {e}"),
            }
        }

        if self.atlas_full {
            self.atlas_full = false;
            log::warn!("el atlas de texto se llenó: se vacía y se reconstruye");
            self.text.clear_cache();
            self.packer.reset();
            self.reserve_disk();
        }
    }

    /// Convierte las órdenes de la lista en cuadriláteros (claves + instancias),
    /// descartando los que caen fuera de la vista.
    fn resolve(&mut self, list: &DrawList, pixels_per_unit: f32, views: Views) {
        self.keys.clear();
        self.instances.clear();
        self.culled = 0;
        let commands = &list.commands;
        let mut start = 0;
        while start < commands.len() {
            if let Command::Text(text) = &commands[start] {
                self.resolve_text(text, pixels_per_unit);
                start += 1;
                continue;
            }
            // Un tramo de cuadriláteros seguidos (lo normal: casi todo).
            let end = commands[start..]
                .iter()
                .position(|c| matches!(c, Command::Text(_)))
                .map_or(commands.len(), |p| start + p);
            self.resolve_quads(&commands[start..end], views);
            start = end;
        }
    }

    /// Resuelve un tramo de cuadriláteros seguidos.
    ///
    /// (Se probó a repartirlo entre varios hilos: con 50 000 sprites no se
    /// ganaba nada, porque lo que cuesta es escribir la memoria, no calcular.
    /// Ver `docs/rendimiento.md`.)
    fn resolve_quads(&mut self, run: &[Command], views: Views) {
        let ctx = QuadContext {
            textures: &self.textures,
            white_uv: self.white_uv,
            disk_uv: self.disk_uv,
            views,
        };
        for command in run {
            let Command::Quad(q) = command else {
                continue;
            };
            match resolve_quad(q, &ctx) {
                Resolved::Quad(key, instance) => {
                    self.keys.push(key);
                    self.instances.push(instance);
                }
                Resolved::Culled => self.culled += 1,
                Resolved::Invalid => {}
            }
        }
    }

    fn resolve_text(&mut self, cmd: &TextCmd, pixels_per_unit: f32) {
        let text = &cmd.text;
        // Rasterizamos al tamaño real en pantalla para que se vea nítido.
        let screen_px = match cmd.space {
            Space::World => text.size * pixels_per_unit,
            Space::Screen => text.size,
        };
        let px = screen_px.round().clamp(1.0, MAX_GLYPH_PX);
        let units_per_px = text.size / px;

        self.glyphs.clear();
        let texture = &self.textures[BUILTIN.0 as usize].texture;
        let queue = &self.queue;
        let mut upload =
            |region: AtlasRegion, rgba: &[u8]| write_region(queue, texture, region, rgba);
        let mut atlas = GlyphAtlas {
            packer: &mut self.packer,
            upload: &mut upload,
        };
        let status = self.text.layout(
            &text.content,
            text.font,
            px,
            text.anchor.factors(),
            &mut atlas,
            &mut self.glyphs,
        );
        if status == LayoutStatus::AtlasFull {
            self.atlas_full = true;
        }

        let a = ATLAS_SIZE as f32;
        for glyph in &self.glyphs {
            let r = glyph.region;
            let mut uv = [
                r.x as f32 / a,
                r.y as f32 / a,
                (r.x + r.w) as f32 / a,
                (r.y + r.h) as f32 / a,
            ];
            let size = glyph.size * units_per_px;
            let position = match cmd.space {
                // Mundo (Y arriba): anclamos la esquina inferior izquierda del glifo.
                Space::World => text.position + glyph.min * units_per_px,
                // Pantalla (Y abajo): anclamos la esquina superior izquierda y
                // redondeamos a píxeles enteros para que las letras queden nítidas.
                Space::Screen => {
                    uv.swap(1, 3);
                    let top_left = vec2(glyph.min.x, -(glyph.min.y + glyph.size.y)) * units_per_px;
                    (text.position + top_left).round()
                }
            };
            self.keys.push(QuadKey {
                space: cmd.space,
                layer: cmd.layer,
                texture: BUILTIN,
            });
            self.instances.push(Instance {
                position: position.to_array(),
                size: size.to_array(),
                anchor: [0.0, 0.0],
                rotation: 0.0,
                uv,
                color: color_array(text.color),
            });
        }
    }

    fn upload_instances(&mut self) {
        if self.instances.is_empty() {
            return;
        }
        if self.instances.len() > self.instance_capacity {
            self.instance_capacity = self.instances.len().next_power_of_two();
            self.instance_buffer = create_instance_buffer(&self.device, self.instance_capacity);
            log::debug!("búfer de instancias ampliado a {}", self.instance_capacity);
        }
        self.queue.write_buffer(
            &self.instance_buffer,
            0,
            bytemuck::cast_slice(&self.instances),
        );
    }

    fn acquire_frame(&mut self) -> Option<wgpu::SurfaceTexture> {
        match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => Some(frame),
            // La ventana está oculta o la GPU tardó demasiado: saltamos el cuadro.
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => None,
            // La superficie ya no coincide con la ventana: la reconfiguramos.
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                drop(frame);
                self.configure();
                None
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.configure();
                None
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                log::error!("error de validación al obtener la textura de la superficie");
                None
            }
            // Se perdió la superficie (p. ej. cambio de GPU): la creamos de nuevo.
            wgpu::CurrentSurfaceTexture::Lost => {
                match self.instance.create_surface(Arc::clone(&self.window)) {
                    Ok(surface) => {
                        self.surface = surface;
                        self.configure();
                    }
                    Err(e) => log::error!("no se pudo recrear la superficie: {e}"),
                }
                None
            }
        }
    }

    fn prepare_capture(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
    ) -> Option<Capture> {
        let path = self.screenshot.take()?;
        if !self.can_capture {
            log::warn!("esta GPU no permite copiar la imagen de la ventana: no se puede capturar");
            return None;
        }
        let (width, height) = (texture.width(), texture.height());
        let padded_row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("motor_screenshot"),
            size: u64::from(padded_row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        Some(Capture {
            path,
            buffer,
            width,
            height,
            padded_row,
            format: texture.format(),
        })
    }

    fn finish_capture(&self, capture: &Capture) -> Result<(), String> {
        let bgra = match capture.format {
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb => true,
            wgpu::TextureFormat::Rgba8Unorm | wgpu::TextureFormat::Rgba8UnormSrgb => false,
            other => return Err(format!("formato de superficie no soportado: {other:?}")),
        };

        let slice = capture.buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        receiver
            .recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;

        let mut rgba = Vec::with_capacity(capture.width as usize * capture.height as usize * 4);
        {
            let data = slice.get_mapped_range().map_err(|e| format!("{e:?}"))?;
            let row_bytes = capture.width as usize * 4;
            for row in data.chunks_exact(capture.padded_row as usize) {
                let (pixels, _) = row[..row_bytes].as_chunks::<4>();
                for px in pixels {
                    if bgra {
                        rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                    } else {
                        rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
                    }
                }
            }
        }
        capture.buffer.unmap();

        if let Some(parent) = capture.path.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        image::save_buffer(
            &capture.path,
            &rgba,
            capture.width,
            capture.height,
            image::ColorType::Rgba8,
        )
        .map_err(|e| e.to_string())
    }

    // --- Utilidades internas -----------------------------------------------

    fn configure(&self) {
        self.surface.configure(&self.device, &self.config);
    }

    fn reserve_disk(&mut self) {
        let region = self.packer.alloc(DISK_SIZE, DISK_SIZE);
        debug_assert_eq!(region.map(|r| (r.x, r.y)), Some((0, 0)));
    }

    fn write_atlas(&self, region: AtlasRegion, rgba: &[u8]) {
        write_region(
            &self.queue,
            &self.textures[BUILTIN.0 as usize].texture,
            region,
            rgba,
        );
    }

    fn add_texture(
        &mut self,
        width: u32,
        height: u32,
        rgba: Option<&[u8]>,
        filter: TextureFilter,
        label: &str,
    ) -> TextureId {
        let texture = self.build_texture(width, height, rgba, filter, label);
        self.textures.push(texture);
        TextureId((self.textures.len() - 1) as u32)
    }

    fn build_texture(
        &self,
        width: u32,
        height: u32,
        rgba: Option<&[u8]>,
        filter: TextureFilter,
        label: &str,
    ) -> GpuTexture {
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        if let Some(rgba) = rgba {
            self.queue.write_texture(
                texture.as_image_copy(),
                rgba,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(width * 4),
                    rows_per_image: None,
                },
                size,
            );
        }
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let sampler = match filter {
            TextureFilter::Linear => &self.sampler_linear,
            TextureFilter::Nearest => &self.sampler_nearest,
        };
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
            ],
        });
        GpuTexture {
            texture,
            bind_group,
            size: (width, height),
        }
    }
}

/// Lo que se ve en cada espacio: lo que cae fuera no se manda a la GPU.
#[derive(Debug, Clone, Copy)]
struct Views {
    /// Rectángulo del mundo que muestra la cámara.
    world: Rect,
    /// La ventana, en píxeles.
    screen: Rect,
}

/// Lo que hace falta para resolver un cuadrilátero (solo lectura).
struct QuadContext<'a> {
    textures: &'a [GpuTexture],
    white_uv: [f32; 4],
    disk_uv: [f32; 4],
    views: Views,
}

enum Resolved {
    Quad(QuadKey, Instance),
    /// Fuera de la vista.
    Culled,
    /// Textura que no existe.
    Invalid,
}

fn resolve_quad(q: &QuadCmd, ctx: &QuadContext<'_>) -> Resolved {
    let (texture, mut uv, natural_size, size_scale) = match q.source {
        QuadSource::Solid => (BUILTIN, ctx.white_uv, Vec2::ONE, 1.0),
        QuadSource::Disk => (BUILTIN, ctx.disk_uv, Vec2::ONE, DISK_SCALE),
        QuadSource::Texture(id, region) => {
            let Some(t) = ctx.textures.get(id.0 as usize) else {
                return Resolved::Invalid;
            };
            let (w, h) = (t.size.0 as f32, t.size.1 as f32);
            let r = region.unwrap_or(TexRegion::new(0.0, 0.0, w, h));
            let uv = [r.x / w, r.y / h, (r.x + r.w) / w, (r.y + r.h) / h];
            (id, uv, vec2(r.w, r.h), 1.0)
        }
    };
    let size = q.size.unwrap_or(natural_size) * size_scale;

    // Culling: sea cual sea el anclaje y el giro, el cuadrilátero cabe en un
    // círculo de radio igual a su diagonal alrededor de `position`.
    let view = match q.space {
        Space::World => ctx.views.world,
        Space::Screen => ctx.views.screen,
    };
    let radius = size.length();
    let p = q.position;
    if p.x + radius < view.min.x
        || p.x - radius > view.max.x
        || p.y + radius < view.min.y
        || p.y - radius > view.max.y
    {
        return Resolved::Culled;
    }

    if q.flip_x {
        uv.swap(0, 2);
    }
    if q.flip_y {
        uv.swap(1, 3);
    }
    if q.space == Space::Screen {
        uv.swap(1, 3);
    }
    Resolved::Quad(
        QuadKey {
            space: q.space,
            layer: q.layer,
            texture,
        },
        Instance {
            position: p.to_array(),
            size: size.to_array(),
            anchor: shader_anchor(q.anchor.factors(), q.space),
            rotation: q.rotation,
            uv,
            color: color_array(q.color),
        },
    )
}

/// Copia de la imagen de la ventana pendiente de guardar.
struct Capture {
    path: PathBuf,
    buffer: wgpu::Buffer,
    width: u32,
    height: u32,
    padded_row: u32,
    format: wgpu::TextureFormat,
}

fn create_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("motor_instances"),
        size: (capacity * std::mem::size_of::<Instance>()) as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn write_region(queue: &wgpu::Queue, texture: &wgpu::Texture, region: AtlasRegion, rgba: &[u8]) {
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture,
            mip_level: 0,
            origin: wgpu::Origin3d {
                x: region.x,
                y: region.y,
                z: 0,
            },
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(region.w * 4),
            rows_per_image: None,
        },
        wgpu::Extent3d {
            width: region.w,
            height: region.h,
            depth_or_array_layers: 1,
        },
    );
}

/// Disco blanco con borde suavizado (alfa = cobertura).
fn disk_pixels(size: u32) -> Vec<u8> {
    let center = size as f32 / 2.0;
    let radius = center - 1.0;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - center;
            let dy = y as f32 + 0.5 - center;
            let distance = (dx * dx + dy * dy).sqrt();
            let coverage = (radius - distance + 0.5).clamp(0.0, 1.0);
            pixels.extend_from_slice(&[255, 255, 255, (coverage * 255.0).round() as u8]);
        }
    }
    pixels
}

/// Convierte el anclaje visual (y: 0 = arriba) al sistema de esquinas del shader.
fn shader_anchor(factors: Vec2, space: Space) -> [f32; 2] {
    match space {
        // En el mundo, la esquina 0 del shader está abajo.
        Space::World => [factors.x, 1.0 - factors.y],
        // En pantalla, la esquina 0 está arriba.
        Space::Screen => [factors.x, factors.y],
    }
}

fn color_array(c: Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a]
}

fn present_mode(vsync: bool) -> wgpu::PresentMode {
    if vsync {
        wgpu::PresentMode::AutoVsync
    } else {
        wgpu::PresentMode::AutoNoVsync
    }
}

fn to_wgpu_color(c: Color) -> wgpu::Color {
    wgpu::Color {
        r: f64::from(c.r),
        g: f64::from(c.g),
        b: f64::from(c.b),
        a: f64::from(c.a),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disco_opaco_en_el_centro_y_transparente_en_las_esquinas() {
        let size = 16;
        let px = disk_pixels(size);
        let alpha = |x: u32, y: u32| px[((y * size + x) * 4 + 3) as usize];
        assert_eq!(alpha(8, 8), 255);
        assert_eq!(alpha(0, 0), 0);
        assert_eq!(alpha(15, 15), 0);
    }

    #[test]
    fn anclaje_visual_a_sistema_del_shader() {
        let arriba_izq = vec2(0.0, 0.0);
        assert_eq!(shader_anchor(arriba_izq, Space::World), [0.0, 1.0]);
        assert_eq!(shader_anchor(arriba_izq, Space::Screen), [0.0, 0.0]);
    }
}
