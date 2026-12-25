//! El [`Context`] es lo que el juego recibe en cada llamada: input, tiempo,
//! dibujo, cámara y órdenes para el motor (salir, cargar texturas, vsync...).

use std::path::{Path, PathBuf};

use motor_audio::{Audio, SoundId};
use motor_core::math::{Rect, Vec2};
use motor_core::{Color, FpsCounter, Time};
use motor_render::{
    Camera2D, DrawList, FontError, FontId, FrameStats, Renderer, TextureError, TextureFilter,
    TextureId,
};
use motor_scene::{ComponentRegistry, Entity, LoadedScene, Physics, SceneError, World};
use serde_json::Value;

use crate::assets::{AssetError, Assets, SceneLoader};
use crate::input::Input;

/// Acceso del juego al motor durante un cuadro.
pub struct Context {
    /// Estado del teclado y el ratón.
    pub input: Input,
    /// Reloj del juego.
    pub time: Time,
    /// Lista de dibujo del cuadro: `ctx.draw.rect(...)`, `ctx.draw.text(...)`...
    pub draw: DrawList,
    /// Cámara con la que se ve el mundo.
    pub camera: Camera2D,
    /// Color con el que se limpia la pantalla antes de dibujar.
    pub clear_color: Color,
    /// Entidades y componentes. El motor simula su física y dibuja sus
    /// sprites y mapas de tiles automáticamente.
    pub world: World,
    /// Física 2D del mundo (gravedad, consultas de solapamiento, rayos...).
    pub physics: Physics,
    /// Sonido.
    pub audio: Audio,
    /// Caché de imágenes, sonidos y prefabs, con recarga en caliente.
    pub assets: Assets,
    /// Componentes que se pueden usar en escenas y prefabs JSON. Registra
    /// aquí los del juego: `ctx.components.register::<Moneda>("moneda")`.
    pub components: ComponentRegistry,
    /// ¿Dibujar automáticamente los sprites y tilemaps del mundo? (Sí, por defecto.)
    pub draw_world: bool,
    /// Simulación en pausa: no se llama a `fixed_update` ni avanzan la física
    /// y las animaciones. `update` y `render` siguen (para menús y mensajes).
    pub paused: bool,
    /// Pausa del depurador (botón Pausa del IDE): congela también los scripts.
    pub debug_paused: bool,
    /// Estando en la pausa del depurador, avanzar un solo paso (se apaga sola).
    pub debug_step: bool,
    /// Dibujar colisionadores y sensores encima del juego (`F2` o botón del IDE).
    pub debug_hitboxes: bool,
    /// El IDE pidió ver las entidades y variables en vivo (orden `inspeccionar`).
    pub inspect_stream: bool,

    pub(crate) renderer: Option<Renderer>,
    pub(crate) fps: FpsCounter,
    pub(crate) window_size: (u32, u32),
    pub(crate) title: String,
    pub(crate) title_dirty: bool,
    pub(crate) vsync: bool,
    pub(crate) vsync_dirty: bool,
    pub(crate) exit_requested: bool,
    pub(crate) last_stats: FrameStats,
    /// Panel de rendimiento (F3) visible.
    show_stats: bool,
    /// El IDE pidió el informe del profiler (orden `perfil`).
    pub(crate) profile_stream: bool,
    /// Se pidió medir todo el juego (`AppConfig::profile`).
    pub(crate) profile_always: bool,
}

impl Context {
    pub(crate) fn new(
        time: Time,
        title: String,
        vsync: bool,
        camera: Camera2D,
        assets: Assets,
        audio: Audio,
    ) -> Self {
        Self {
            input: Input::default(),
            time,
            draw: DrawList::default(),
            camera,
            clear_color: Color::srgb_u8(24, 24, 37),
            world: World::new(),
            physics: Physics::default(),
            audio,
            assets,
            components: ComponentRegistry::default(),
            draw_world: true,
            paused: false,
            debug_paused: false,
            debug_step: false,
            debug_hitboxes: false,
            inspect_stream: false,
            renderer: None,
            fps: FpsCounter::default(),
            window_size: (0, 0),
            title,
            title_dirty: false,
            vsync,
            vsync_dirty: false,
            exit_requested: false,
            last_stats: FrameStats::default(),
            show_stats: false,
            profile_stream: false,
            profile_always: false,
        }
    }

    /// Contexto sin ventana, GPU ni sonido, para pruebas automáticas y
    /// herramientas. Funciona todo, pero no se dibuja nada: las imágenes solo se\n    /// comprueban (y se lee su tamaño) y las fuentes no se cargan.
    ///
    /// `fixed_hz` es la frecuencia de los pasos fijos (60 en un juego normal).
    pub fn headless(assets_dir: impl AsRef<Path>, fixed_hz: u32) -> Self {
        let step = std::time::Duration::from_secs_f64(1.0 / f64::from(fixed_hz.max(1)));
        let mut ctx = Self::new(
            Time::new(step),
            "Motor (sin ventana)".to_owned(),
            false,
            Camera2D::default(),
            Assets::new(assets_dir.as_ref(), false),
            Audio::silent(),
        );
        ctx.window_size = (1280, 720);
        ctx
    }

    // --- Ventana y bucle ---------------------------------------------------

    /// Pide al motor que cierre el juego al terminar este cuadro.
    pub fn exit(&mut self) {
        self.exit_requested = true;
    }

    /// Cambia el título de la ventana.
    pub fn set_title(&mut self, title: impl Into<String>) {
        self.title = title.into();
        self.title_dirty = true;
    }

    /// Título actual de la ventana (sin el contador de FPS).
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Tamaño de la ventana en píxeles físicos.
    pub fn window_size(&self) -> (u32, u32) {
        self.window_size
    }

    /// Cuadros por segundo (se actualiza cada medio segundo).
    pub fn fps(&self) -> f32 {
        self.fps.fps()
    }

    /// Duración media de un cuadro en milisegundos.
    pub fn frame_time_ms(&self) -> f32 {
        self.fps.frame_time_ms()
    }

    /// ¿Está activa la sincronización vertical?
    pub fn vsync(&self) -> bool {
        self.vsync
    }

    /// Activa o desactiva la sincronización vertical.
    ///
    /// Con vsync los FPS se limitan a la frecuencia del monitor (60, 144...);
    /// sin vsync el juego dibuja tan rápido como puede.
    pub fn set_vsync(&mut self, on: bool) {
        if self.vsync != on {
            self.vsync = on;
            self.vsync_dirty = true;
        }
    }

    /// Estadísticas de dibujo del cuadro anterior (cuadriláteros y llamadas a la GPU).
    pub fn render_stats(&self) -> FrameStats {
        self.last_stats
    }

    /// Nombre de la GPU con la que se dibuja (`None` sin ventana).
    pub fn gpu_name(&self) -> Option<String> {
        let info = self.renderer.as_ref()?.adapter_info();
        Some(format!("{} ({:?})", info.name, info.backend))
    }

    /// ¿Se ve el panel de rendimiento (F3)?
    pub fn show_stats(&self) -> bool {
        self.show_stats
    }

    /// Muestra u oculta el panel de rendimiento (lo mismo que pulsar F3).
    /// Mientras se ve, el profiler mide ([`motor_core::profile`]).
    pub fn set_show_stats(&mut self, on: bool) {
        self.show_stats = on;
        self.sync_profiler();
    }

    /// Enciende el profiler si alguien lo necesita (panel, IDE o configuración)
    /// y lo apaga si no.
    pub(crate) fn sync_profiler(&self) {
        let wanted = self.show_stats || self.profile_stream || self.profile_always;
        if wanted != motor_core::profile::is_enabled() {
            motor_core::profile::set_enabled(wanted);
        }
    }

    // --- Coordenadas -------------------------------------------------------

    /// Convierte una posición de pantalla (píxeles, Y hacia abajo) al mundo.
    pub fn screen_to_world(&self, screen: Vec2) -> Vec2 {
        self.camera.screen_to_world(screen, self.window_size)
    }

    /// Convierte una posición del mundo a la pantalla (píxeles, Y hacia abajo).
    pub fn world_to_screen(&self, world: Vec2) -> Vec2 {
        self.camera.world_to_screen(world, self.window_size)
    }

    /// Posición del ratón en coordenadas del mundo.
    pub fn mouse_world(&self) -> Vec2 {
        let (x, y) = self.input.mouse_position();
        self.screen_to_world(Vec2::new(x, y))
    }

    /// Tamaño del área del mundo que se ve ahora mismo.
    pub fn visible_world_size(&self) -> Vec2 {
        self.camera.visible_size(self.window_size)
    }

    /// Rectángulo del mundo que se ve ahora mismo.
    pub fn visible_world_rect(&self) -> Rect {
        Rect::from_center_size(self.camera.position, self.visible_world_size())
    }

    // --- Mundo, escenas y assets --------------------------------------------

    /// Carga una imagen de la carpeta de assets (solo la primera vez; luego
    /// devuelve la misma). Se recarga sola al guardarla si hay recarga en caliente.
    /// Sin ventana ([`Context::headless`]) solo comprueba que la imagen existe y
    /// devuelve la textura blanca.
    pub fn texture(&mut self, path: &str) -> Result<TextureId, TextureError> {
        match self.renderer.as_mut() {
            Some(renderer) => self.assets.texture(renderer, path, None),
            None => self.assets.texture_headless(path).map(|(id, _)| id),
        }
    }

    /// Como [`Context::texture`], eligiendo el filtro.
    pub fn texture_with(
        &mut self,
        path: &str,
        filter: TextureFilter,
    ) -> Result<TextureId, TextureError> {
        match self.renderer.as_mut() {
            Some(renderer) => self.assets.texture(renderer, path, Some(filter)),
            None => self.assets.texture_headless(path).map(|(id, _)| id),
        }
    }

    /// Carga un sonido (WAV u OGG) de la carpeta de assets.
    pub fn sound(&mut self, path: &str) -> Result<SoundId, AssetError> {
        Ok(self.assets.sound(&mut self.audio, path)?)
    }

    /// Carga una escena JSON de la carpeta de assets y crea sus entidades.
    ///
    /// No borra lo que ya hay: llama antes a [`Context::clear_world`] si quieres
    /// cambiar de nivel.
    pub fn load_scene(&mut self, path: &str) -> Result<LoadedScene, SceneError> {
        let full = self.assets.path(path);
        let json = std::fs::read_to_string(&full)
            .map_err(|e| SceneError::Asset(format!("{}: {e}", full.display())))?;
        let mut loader = SceneLoader {
            assets: &mut self.assets,
            renderer: self.renderer.as_mut(),
        };
        let scene = motor_scene::load_scene(&mut self.world, &json, &self.components, &mut loader)
            .map_err(|e| match e {
                SceneError::Json(e) => SceneError::Invalid(format!("{path}: JSON no válido: {e}")),
                SceneError::Invalid(e) => SceneError::Invalid(format!("{path}: {e}")),
                other => other,
            })?;
        log::info!(
            "escena «{}» cargada: {} entidades",
            if scene.name.is_empty() {
                path
            } else {
                &scene.name
            },
            scene.entities.len()
        );
        Ok(scene)
    }

    /// Crea una entidad a partir de un prefab (`assets/prefabs/<nombre>.json`).
    pub fn spawn_prefab(&mut self, name: &str, position: Vec2) -> Result<Entity, SceneError> {
        let mut loader = SceneLoader {
            assets: &mut self.assets,
            renderer: self.renderer.as_mut(),
        };
        motor_scene::spawn_prefab(
            &mut self.world,
            name,
            position,
            &self.components,
            &mut loader,
        )
    }

    /// Crea una entidad descrita en JSON, con el mismo formato que las
    /// entidades de una escena. Devuelve la entidad y todas las creadas
    /// (ella primero, luego sus hijos).
    pub fn spawn_json(&mut self, def: &Value) -> Result<(Entity, Vec<Entity>), SceneError> {
        let mut loader = SceneLoader {
            assets: &mut self.assets,
            renderer: self.renderer.as_mut(),
        };
        motor_scene::spawn_entity(&mut self.world, def, &self.components, &mut loader)
    }

    /// Borra todas las entidades y cuerpos físicos.
    pub fn clear_world(&mut self) {
        self.world.clear();
        self.physics.clear();
    }

    /// Archivos de la carpeta de assets que cambiaron en este cuadro
    /// (rutas relativas, con `/`). Las imágenes y sonidos se recargan solos;
    /// usa esta lista para recargar, por ejemplo, el nivel actual.
    pub fn changed_assets(&self) -> &[String] {
        self.assets.changed()
    }

    // --- Recursos ----------------------------------------------------------

    /// Carga una imagen PNG (filtro suave).
    pub fn load_texture(&mut self, path: impl AsRef<Path>) -> Result<TextureId, TextureError> {
        self.load_texture_with(path, TextureFilter::Linear)
    }

    /// Carga una imagen PNG eligiendo el filtro (usa `Nearest` para *pixel art*).
    pub fn load_texture_with(
        &mut self,
        path: impl AsRef<Path>,
        filter: TextureFilter,
    ) -> Result<TextureId, TextureError> {
        self.renderer_mut()
            .ok_or(TextureError::NotReady)?
            .load_texture(path, filter)
    }

    /// Carga una imagen PNG desde memoria (por ejemplo, `include_bytes!("nave.png")`).
    pub fn load_texture_bytes(
        &mut self,
        bytes: &[u8],
        filter: TextureFilter,
    ) -> Result<TextureId, TextureError> {
        self.renderer_mut()
            .ok_or(TextureError::NotReady)?
            .load_texture_bytes(bytes, filter)
    }

    /// Crea una textura a partir de píxeles RGBA (sRGB, filas de arriba abajo).
    pub fn create_texture(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
        filter: TextureFilter,
    ) -> Result<TextureId, TextureError> {
        self.renderer_mut()
            .ok_or(TextureError::NotReady)?
            .create_texture(width, height, rgba, filter)
    }

    /// Tamaño en píxeles de una textura.
    pub fn texture_size(&self, texture: TextureId) -> Option<(u32, u32)> {
        self.renderer.as_ref()?.texture_size(texture)
    }

    /// Carga una fuente TrueType/OpenType.
    pub fn load_font(&mut self, path: impl AsRef<Path>) -> Result<FontId, FontError> {
        match self.renderer_mut() {
            Some(renderer) => renderer.load_font(path),
            None => Err(FontError::Invalid(
                "el renderizador aún no está listo".to_owned(),
            )),
        }
    }

    /// Ancho y alto aproximados de un texto de tamaño `size` con la fuente `font`.
    pub fn measure_text(&mut self, text: &str, font: FontId, size: f32) -> Vec2 {
        self.renderer_mut()
            .map_or(Vec2::ZERO, |r| r.measure_text(text, font, size))
    }

    /// Guarda el próximo cuadro como imagen PNG.
    pub fn screenshot(&mut self, path: impl Into<PathBuf>) {
        if let Some(renderer) = self.renderer_mut() {
            renderer.request_screenshot(path);
        }
    }

    fn renderer_mut(&mut self) -> Option<&mut Renderer> {
        self.renderer.as_mut()
    }
}
