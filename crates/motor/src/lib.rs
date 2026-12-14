//! **Motor**: motor de videojuegos para proyectos personales y docencia.
//!
//! Este crate solo reúne los módulos del motor bajo un mismo nombre. Lo normal
//! es importar el preludio:
//!
//! ```ignore
//! use motor::prelude::*;
//!
//! struct MiJuego;
//!
//! impl Game for MiJuego {
//!     fn render(&mut self, ctx: &mut Context, _alpha: f32) {
//!         ctx.draw.circle(vec2(0.0, 0.0), 50.0, Color::RED);
//!         ctx.draw.text(Text::new("¡Hola!").at(vec2(0.0, 100.0)));
//!     }
//! }
//!
//! fn main() -> Result<(), RunError> {
//!     run(AppConfig::new("Mi juego"), MiJuego)
//! }
//! ```

pub use motor_audio as audio;
pub use motor_core as core;
pub use motor_render as render;
pub use motor_runtime as runtime;
pub use motor_scene as scene;
pub use serde;
pub use serde_json;

pub use motor_audio::SoundId;
pub use motor_core::{Color, Rect, Time, Vec2, log, profile, vec2};
pub use motor_render::{
    Anchor, Animation, Camera2D, FontId, Scaling, Space, Sprite, SpriteSheet, TexRegion, Text,
    TextureFilter, TextureId,
};
pub use motor_runtime::{
    AppConfig, Context, Game, Headless, Input, KeyCode, MouseButton, RunError, run,
};
pub use motor_scene::{
    BodyKind, CharacterController, Collider, Entity, GlobalTransform, LoadedScene, Name, Parent,
    Physics, RigidBody, SpriteAnimator, SpriteRenderer, Tags, TileMap, Transform, World, teleport,
};

/// Todo lo necesario para empezar un juego con un solo `use`.
pub mod prelude {
    pub use motor_audio::SoundId;
    pub use motor_core::{Color, Rect, Time, Vec2, log, profile, vec2};
    pub use motor_render::{
        Anchor, Animation, Camera2D, FontId, Scaling, Space, Sprite, SpriteSheet, TexRegion, Text,
        TextureFilter, TextureId,
    };
    pub use motor_runtime::{AppConfig, Context, Game, Input, KeyCode, MouseButton, RunError, run};
    pub use motor_scene::{
        BodyKind, CharacterController, Collider, Entity, GlobalTransform, LoadedScene, Name,
        Parent, Physics, RigidBody, SpriteAnimator, SpriteRenderer, Tags, TileMap, Transform,
        World, teleport,
    };
}
