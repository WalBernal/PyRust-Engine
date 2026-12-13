//! Hojas de sprites (*sprite sheets*) y animaciones por cuadros.
//!
//! Una hoja de sprites es una imagen con muchos cuadros del mismo tamaño
//! colocados en cuadrícula. Se numeran de izquierda a derecha y de arriba abajo,
//! empezando en 0:
//!
//! ```text
//! ┌───┬───┬───┬───┐
//! │ 0 │ 1 │ 2 │ 3 │
//! ├───┼───┼───┼───┤
//! │ 4 │ 5 │ 6 │ 7 │
//! └───┴───┴───┴───┘
//! ```

use crate::draw::{Sprite, TexRegion, TextureId};

/// Una textura dividida en cuadros iguales.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpriteSheet {
    /// Textura completa.
    pub texture: TextureId,
    /// Ancho de cada cuadro en píxeles.
    pub frame_width: u32,
    /// Alto de cada cuadro en píxeles.
    pub frame_height: u32,
    /// Número de columnas.
    pub columns: u32,
    /// Número de filas.
    pub rows: u32,
}

impl SpriteSheet {
    /// Divide una textura de `texture_size` píxeles en cuadros de `frame_width × frame_height`.
    pub fn new(
        texture: TextureId,
        texture_size: (u32, u32),
        frame_width: u32,
        frame_height: u32,
    ) -> Self {
        let frame_width = frame_width.max(1);
        let frame_height = frame_height.max(1);
        Self {
            texture,
            frame_width,
            frame_height,
            columns: (texture_size.0 / frame_width).max(1),
            rows: (texture_size.1 / frame_height).max(1),
        }
    }

    /// Número total de cuadros.
    pub fn frame_count(&self) -> u32 {
        self.columns * self.rows
    }

    /// Región de la textura que ocupa el cuadro `index` (da la vuelta si se pasa).
    pub fn region(&self, index: u32) -> TexRegion {
        let index = index % self.frame_count();
        let col = index % self.columns;
        let row = index / self.columns;
        TexRegion::new(
            (col * self.frame_width) as f32,
            (row * self.frame_height) as f32,
            self.frame_width as f32,
            self.frame_height as f32,
        )
    }

    /// Sprite listo para dibujar con el cuadro `index`.
    pub fn sprite(&self, index: u32) -> Sprite {
        Sprite::new(self.texture).region(self.region(index))
    }
}

/// Animación: una secuencia de cuadros consecutivos de una hoja.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Animation {
    /// Primer cuadro.
    pub first: u32,
    /// Número de cuadros.
    pub count: u32,
    /// Cuadros por segundo.
    pub fps: f32,
    /// ¿Vuelve a empezar al terminar?
    pub looping: bool,
}

impl Animation {
    /// Animación en bucle.
    pub fn looping(first: u32, count: u32, fps: f32) -> Self {
        Self {
            first,
            count: count.max(1),
            fps,
            looping: true,
        }
    }

    /// Animación que se reproduce una vez y se queda en el último cuadro.
    pub fn once(first: u32, count: u32, fps: f32) -> Self {
        Self {
            looping: false,
            ..Self::looping(first, count, fps)
        }
    }

    /// Duración total en segundos.
    pub fn duration(&self) -> f32 {
        self.count as f32 / self.fps.max(f32::EPSILON)
    }

    /// Cuadro de la hoja que toca mostrar `seconds` después de empezar.
    pub fn frame_at(&self, seconds: f32) -> u32 {
        let step = (seconds.max(0.0) * self.fps).floor() as u32;
        let offset = if self.looping {
            step % self.count
        } else {
            step.min(self.count - 1)
        };
        self.first + offset
    }

    /// ¿Terminó? (Siempre `false` si está en bucle.)
    pub fn is_finished(&self, seconds: f32) -> bool {
        !self.looping && seconds >= self.duration()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regiones_de_la_cuadricula() {
        let sheet = SpriteSheet::new(TextureId(1), (128, 64), 32, 32);
        assert_eq!((sheet.columns, sheet.rows, sheet.frame_count()), (4, 2, 8));
        assert_eq!(sheet.region(0), TexRegion::new(0.0, 0.0, 32.0, 32.0));
        assert_eq!(sheet.region(5), TexRegion::new(32.0, 32.0, 32.0, 32.0));
        // Da la vuelta.
        assert_eq!(sheet.region(8), sheet.region(0));
    }

    #[test]
    fn animacion_en_bucle() {
        let anim = Animation::looping(4, 4, 10.0);
        assert_eq!(anim.frame_at(0.0), 4);
        assert_eq!(anim.frame_at(0.25), 6);
        assert_eq!(anim.frame_at(0.45), 4); // 4 pasos → vuelve al primero
        assert!(!anim.is_finished(100.0));
    }

    #[test]
    fn animacion_de_una_vez_se_queda_en_el_ultimo_cuadro() {
        let anim = Animation::once(0, 3, 6.0);
        assert!((anim.duration() - 0.5).abs() < 1e-6);
        assert_eq!(anim.frame_at(10.0), 2);
        assert!(anim.is_finished(0.5));
        assert!(!anim.is_finished(0.49));
    }
}
