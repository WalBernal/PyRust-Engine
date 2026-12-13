//! Componentes básicos del mundo.
//!
//! En un ECS (*Entity-Component-System*) una **entidad** es solo un
//! identificador; sus datos son **componentes** (posición, sprite, cuerpo
//! físico...) y la lógica vive en **sistemas**: funciones que recorren todas
//! las entidades que tienen ciertos componentes.

use std::collections::HashMap;

use motor_core::Color;
use motor_core::math::{Vec2, vec2};
use motor_render::{Anchor, Animation, SpriteSheet, TextureId};

/// Posición, rotación y escala **locales** (relativas al padre, si lo hay).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    /// Posición en unidades del mundo.
    pub position: Vec2,
    /// Rotación en radianes (antihoraria).
    pub rotation: f32,
    /// Escala (1 = tamaño original).
    pub scale: Vec2,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            rotation: 0.0,
            scale: Vec2::ONE,
        }
    }
}

impl Transform {
    /// Transformación en una posición, sin rotar ni escalar.
    pub fn from_position(position: Vec2) -> Self {
        Self {
            position,
            ..Self::default()
        }
    }

    /// Atajo para `from_position(vec2(x, y))`.
    pub fn from_xy(x: f32, y: f32) -> Self {
        Self::from_position(vec2(x, y))
    }

    /// Interpola entre `self` (t = 0) y `other` (t = 1).
    pub fn lerp(&self, other: &Transform, t: f32) -> Transform {
        Transform {
            position: self.position.lerp(other.position, t),
            rotation: self.rotation + (other.rotation - self.rotation) * t,
            scale: self.scale.lerp(other.scale, t),
        }
    }

    /// Combina con un padre: el resultado está en el espacio del padre del padre.
    pub fn compose(parent: &Transform, local: &Transform) -> Transform {
        let (sin, cos) = parent.rotation.sin_cos();
        let scaled = local.position * parent.scale;
        let rotated = vec2(
            scaled.x * cos - scaled.y * sin,
            scaled.x * sin + scaled.y * cos,
        );
        Transform {
            position: parent.position + rotated,
            rotation: parent.rotation + local.rotation,
            scale: parent.scale * local.scale,
        }
    }
}

/// Transformación final en el mundo, calculada por el motor a partir de la
/// jerarquía. Léela para dibujar o para seguir a una entidad con la cámara;
/// para mover una entidad, cambia su [`Transform`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct GlobalTransform(pub Transform);

/// Transformación en el paso fijo anterior: permite dibujar posiciones
/// interpoladas y que el movimiento se vea suave a cualquier tasa de refresco.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PrevTransform(pub Transform);

/// Hace que la entidad siga a otra: su [`Transform`] pasa a ser relativo al padre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parent(pub hecs::Entity);

/// Nombre legible (útil para depurar y para el futuro editor).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Name(pub String);

/// Etiquetas libres para clasificar entidades ("jugador", "moneda", "peligro"...).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Tags(pub Vec<String>);

impl Tags {
    /// ¿Tiene la etiqueta `tag`?
    pub fn has(&self, tag: &str) -> bool {
        self.0.iter().any(|t| t == tag)
    }
}

/// Sprite dibujado automáticamente en la posición de la entidad.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpriteRenderer {
    /// Textura (o hoja de sprites completa).
    pub texture: TextureId,
    /// Tamaño en unidades del mundo (se multiplica por la escala).
    pub size: Vec2,
    /// Tinte.
    pub color: Color,
    /// Capa de dibujo.
    pub layer: i32,
    /// Punto de referencia.
    pub anchor: Anchor,
    /// Espejo horizontal (por ejemplo, personaje mirando a la izquierda).
    pub flip_x: bool,
    /// Espejo vertical.
    pub flip_y: bool,
    /// Si la textura es una hoja de sprites, cómo se divide.
    pub sheet: Option<SpriteSheet>,
    /// Cuadro de la hoja que se muestra.
    pub frame: u32,
    /// ¿Se dibuja?
    pub visible: bool,
}

impl SpriteRenderer {
    /// Sprite con la textura completa.
    pub fn new(texture: TextureId, size: Vec2) -> Self {
        Self {
            texture,
            size,
            color: Color::WHITE,
            layer: 0,
            anchor: Anchor::Center,
            flip_x: false,
            flip_y: false,
            sheet: None,
            frame: 0,
            visible: true,
        }
    }
}

/// Reproduce animaciones con nombre sobre el [`SpriteRenderer`] de la entidad.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SpriteAnimator {
    /// Animaciones disponibles.
    pub animations: HashMap<String, Animation>,
    /// Animación actual.
    pub current: String,
    /// Segundos desde que empezó la animación actual.
    pub time: f32,
    /// Velocidad de reproducción (1 = normal).
    pub speed: f32,
}

impl SpriteAnimator {
    /// Cambia de animación (si ya es la actual, no la reinicia).
    pub fn play(&mut self, name: &str) {
        if self.current != name {
            self.current = name.to_owned();
            self.time = 0.0;
        }
    }

    /// ¿Terminó la animación actual? (Siempre `false` si está en bucle.)
    pub fn finished(&self) -> bool {
        self.animations
            .get(&self.current)
            .is_some_and(|a| a.is_finished(self.time))
    }

    /// Cuadro que corresponde mostrar ahora.
    pub fn frame(&self) -> Option<u32> {
        self.animations
            .get(&self.current)
            .map(|a| a.frame_at(self.time))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn componer_con_un_padre_girado_y_escalado() {
        let parent = Transform {
            position: vec2(10.0, 0.0),
            rotation: std::f32::consts::FRAC_PI_2,
            scale: Vec2::splat(2.0),
        };
        let local = Transform::from_xy(1.0, 0.0);
        let global = Transform::compose(&parent, &local);
        // (1, 0) escalado ×2 y girado 90° = (0, 2); más la posición del padre.
        assert!((global.position - vec2(10.0, 2.0)).length() < 1e-5);
        assert_eq!(global.scale, Vec2::splat(2.0));
    }

    #[test]
    fn el_animador_no_reinicia_la_misma_animacion() {
        let mut anim = SpriteAnimator {
            animations: HashMap::from([("correr".to_owned(), Animation::looping(4, 4, 10.0))]),
            current: "correr".to_owned(),
            time: 0.35,
            speed: 1.0,
        };
        anim.play("correr");
        assert_eq!(anim.frame(), Some(7));
        anim.play("saltar");
        assert_eq!(anim.time, 0.0);
        assert_eq!(anim.frame(), None);
    }
}
