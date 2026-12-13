//! Runtime de Motor: abre la ventana, ejecuta el bucle de juego con paso fijo,
//! recoge el input y llama a los métodos de tu [`Game`].

mod app;
mod context;
mod game;
pub mod input;

pub use app::{AppConfig, RunError, SCREENSHOT_ENV, SCREENSHOT_FRAME_ENV, run};
pub use context::Context;
pub use game::Game;
pub use input::{Input, KeyCode, MouseButton};
