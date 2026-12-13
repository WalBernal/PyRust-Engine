//! **Motor**: motor de videojuegos para proyectos personales y docencia.
//!
//! Este crate solo reúne los módulos del motor bajo un mismo nombre. Lo normal
//! es importar el preludio:
//!
//! ```ignore
//! use motor::prelude::*;
//!
//! struct MiJuego;
//! impl Game for MiJuego {}
//!
//! fn main() -> Result<(), RunError> {
//!     run(AppConfig::new("Mi juego"), MiJuego)
//! }
//! ```

pub use motor_core as core;
pub use motor_render as render;
pub use motor_runtime as runtime;

pub use motor_core::{Color, Time, log};
pub use motor_runtime::{AppConfig, Context, Game, Input, KeyCode, MouseButton, RunError, run};

/// Todo lo necesario para empezar un juego con un solo `use`.
pub mod prelude {
    pub use motor_core::{Color, Time, log};
    pub use motor_runtime::{AppConfig, Context, Game, Input, KeyCode, MouseButton, RunError, run};
}
