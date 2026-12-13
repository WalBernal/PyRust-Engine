//! El [`Context`] es lo que el juego recibe en cada llamada: input, tiempo,
//! dibujo, cámara y órdenes para el motor (salir, cargar texturas, vsync...).

use std::path::{Path, PathBuf};

use motor_core::math::Vec2;
use motor_core::{Color, FpsCounter, Time};
use motor_render::{
    Camera2D, DrawList, FontError, FontId, FrameStats, Renderer, TextureError, TextureFilter,
    TextureId,
};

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

    pub(crate) renderer: Option<Renderer>,
    pub(crate) fps: FpsCounter,
    pub(crate) window_size: (u32, u32),
    pub(crate) title: String,
    pub(crate) title_dirty: bool,
    pub(crate) vsync: bool,
    pub(crate) vsync_dirty: bool,
    pub(crate) exit_requested: bool,
    pub(crate) last_stats: FrameStats,
}

impl Context {
    pub(crate) fn new(time: Time, title: String, vsync: bool, camera: Camera2D) -> Self {
        Self {
            input: Input::default(),
            time,
            draw: DrawList::default(),
            camera,
            clear_color: Color::srgb_u8(24, 24, 37),
            renderer: None,
            fps: FpsCounter::default(),
            window_size: (0, 0),
            title,
            title_dirty: false,
            vsync,
            vsync_dirty: false,
            exit_requested: false,
            last_stats: FrameStats::default(),
        }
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
