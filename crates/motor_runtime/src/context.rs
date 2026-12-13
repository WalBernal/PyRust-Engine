//! El [`Context`] es lo que el juego recibe en cada llamada: input, tiempo y
//! órdenes para el motor (salir, cambiar el título, vsync...).

use motor_core::{Color, FpsCounter, Time};

use crate::input::Input;

/// Acceso del juego al motor durante un cuadro.
pub struct Context {
    /// Estado del teclado y el ratón.
    pub input: Input,
    /// Reloj del juego.
    pub time: Time,
    /// Color con el que se limpia la pantalla antes de dibujar.
    pub clear_color: Color,

    pub(crate) fps: FpsCounter,
    pub(crate) window_size: (u32, u32),
    pub(crate) title: String,
    pub(crate) title_dirty: bool,
    pub(crate) vsync: bool,
    pub(crate) vsync_dirty: bool,
    pub(crate) exit_requested: bool,
}

impl Context {
    pub(crate) fn new(time: Time, title: String, vsync: bool) -> Self {
        Self {
            input: Input::default(),
            time,
            clear_color: Color::srgb_u8(24, 24, 37),
            fps: FpsCounter::default(),
            window_size: (0, 0),
            title,
            title_dirty: false,
            vsync,
            vsync_dirty: false,
            exit_requested: false,
        }
    }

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
}
