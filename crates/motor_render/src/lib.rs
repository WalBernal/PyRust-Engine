//! Renderizado de Motor sobre [wgpu](https://wgpu.rs), que traduce una sola API
//! a Vulkan, DirectX 12, Metal o WebGPU según la plataforma.
//!
//! Etapa 0: solo limpia la pantalla a un color. En la Etapa 1 aquí vivirán los
//! sprites, las cámaras y el texto.

use std::fmt;
use std::sync::Arc;

use motor_core::Color;
use winit::event_loop::OwnedDisplayHandle;
use winit::window::Window;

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

/// Dueño de todos los recursos de GPU de una ventana.
pub struct Renderer {
    instance: wgpu::Instance,
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    /// Formato con el que dibujamos: la variante sRGB del formato de la superficie,
    /// para que los colores lineales se vean "gamma correctos".
    view_format: wgpu::TextureFormat,
    adapter_info: wgpu::AdapterInfo,
    minimized: bool,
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

        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            view_formats: vec![view_format],
            alpha_mode: wgpu::CompositeAlphaMode::Auto,
            width: size.width.max(1),
            height: size.height.max(1),
            desired_maximum_frame_latency: 2,
            present_mode: present_mode(vsync),
        };

        let renderer = Self {
            instance,
            window,
            surface,
            device,
            queue,
            config,
            view_format,
            adapter_info,
            minimized: size.width == 0 || size.height == 0,
        };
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

    /// Dibuja un cuadro que solo limpia la pantalla con `color`.
    pub fn render_clear(&mut self, color: Color) {
        if self.minimized {
            return;
        }

        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            // La ventana está oculta o la GPU tardó demasiado: saltamos el cuadro.
            wgpu::CurrentSurfaceTexture::Occluded | wgpu::CurrentSurfaceTexture::Timeout => return,
            // La superficie ya no coincide con la ventana: la reconfiguramos.
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                drop(frame);
                self.configure();
                return;
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.configure();
                return;
            }
            wgpu::CurrentSurfaceTexture::Validation => {
                log::error!("error de validación al obtener la textura de la superficie");
                return;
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
                return;
            }
        };

        let view = frame.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(self.view_format),
            ..Default::default()
        });

        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            // Un "render pass" que solo limpia. Los comandos de dibujo irán aquí.
            let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("motor_clear"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(to_wgpu_color(color)),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }

        self.queue.submit([encoder.finish()]);
        self.window.pre_present_notify();
        self.queue.present(frame);
    }

    fn configure(&self) {
        self.surface.configure(&self.device, &self.config);
    }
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
