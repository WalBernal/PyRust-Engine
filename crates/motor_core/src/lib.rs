//! Núcleo de Motor: tipos básicos que comparten todos los módulos
//! (tiempo, color, logging y profiler).
//!
//! Este crate **no** depende de ventanas ni de la GPU, así que todo lo que hay
//! aquí se puede probar con `cargo test` sin pantalla.

pub mod color;
pub mod logging;
pub mod math;
pub mod profile;
pub mod time;

pub use color::Color;
pub use math::{Rect, Vec2, vec2};
pub use time::{FixedTimestep, FpsCounter, MAX_FRAME_DELTA, Time};

/// Reexportamos `log` para que los juegos usen `log::info!` sin añadir dependencias.
pub use log;
