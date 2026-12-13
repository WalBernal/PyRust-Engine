//! Renderizado 2D de Motor sobre [wgpu](https://wgpu.rs), que traduce una sola
//! API a Vulkan, DirectX 12, Metal o WebGPU según la plataforma.
//!
//! - [`DrawList`]: lo que el juego quiere dibujar (rectángulos, círculos,
//!   líneas, sprites y texto).
//! - [`Camera2D`]: qué parte del mundo se ve.
//! - [`Renderer`]: ordena, agrupa (*batching*) y envía todo a la GPU.

mod atlas;
mod batch;
pub mod camera;
pub mod draw;
mod renderer;
pub mod sprite_sheet;
mod text;

pub use camera::{Camera2D, Scaling};
pub use draw::{Anchor, DrawList, FontId, Space, Sprite, TexRegion, Text, TextureId};
pub use renderer::{FrameStats, RenderError, Renderer, TextureError, TextureFilter};
pub use sprite_sheet::{Animation, SpriteSheet};
pub use text::FontError;
