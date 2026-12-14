//! Runtime de Motor: abre la ventana, ejecuta el bucle de juego con paso fijo,
//! recoge el input y llama a los métodos de tu [`Game`]. También simula la
//! física, anima y dibuja las entidades del mundo, y recarga los assets.

mod app;
mod assets;
mod context;
mod game;
pub mod input;
mod stats;

pub use app::{
    AppConfig, CONTROL_ENV, Headless, PROFILE_LINE_PREFIX, RunError, SCREENSHOT_ENV,
    SCREENSHOT_FRAME_ENV, run,
};
pub use assets::{AssetError, Assets};
pub use context::Context;
pub use game::Game;
pub use input::{Input, KeyCode, MouseButton};
