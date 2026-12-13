//! Matemáticas 2D.
//!
//! Los vectores y matrices vienen de [`glam`] (rápido, con SIMD). Aquí añadimos
//! [`Rect`], un rectángulo alineado con los ejes (AABB) para colisiones simples.
//!
//! **Convención de coordenadas del mundo:** el eje Y apunta **hacia arriba**
//! (como en matemáticas) y el origen está en el centro de la cámara.

pub use glam::{Mat4, Vec2, Vec3, Vec4, vec2, vec3, vec4};

/// Rectángulo alineado con los ejes, definido por sus esquinas mínima y máxima.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Esquina inferior izquierda.
    pub min: Vec2,
    /// Esquina superior derecha.
    pub max: Vec2,
}

impl Rect {
    /// Crea un rectángulo a partir de dos esquinas cualesquiera.
    pub fn from_corners(a: Vec2, b: Vec2) -> Self {
        Self {
            min: a.min(b),
            max: a.max(b),
        }
    }

    /// Crea un rectángulo a partir de su centro y su tamaño.
    pub fn from_center_size(center: Vec2, size: Vec2) -> Self {
        let half = size.abs() * 0.5;
        Self {
            min: center - half,
            max: center + half,
        }
    }

    /// Centro del rectángulo.
    pub fn center(&self) -> Vec2 {
        (self.min + self.max) * 0.5
    }

    /// Ancho y alto.
    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }

    /// Mitad del ancho y del alto.
    pub fn half_size(&self) -> Vec2 {
        self.size() * 0.5
    }

    /// ¿Contiene el punto `p`? (bordes incluidos)
    pub fn contains(&self, p: Vec2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }

    /// ¿Se solapan los dos rectángulos? (tocarse por el borde no cuenta)
    pub fn intersects(&self, other: &Rect) -> bool {
        self.min.x < other.max.x
            && self.max.x > other.min.x
            && self.min.y < other.max.y
            && self.max.y > other.min.y
    }

    /// Si se solapan, devuelve el desplazamiento **mínimo** que hay que aplicar a
    /// `self` para separarlo de `other`. Solo tiene componente en un eje: el de
    /// menor penetración. Es la base de una respuesta de colisión sencilla:
    ///
    /// ```
    /// # use motor_core::math::{Rect, vec2};
    /// let pelota = Rect::from_center_size(vec2(9.0, 0.0), vec2(4.0, 4.0));
    /// let pared = Rect::from_center_size(vec2(12.0, 0.0), vec2(4.0, 20.0));
    /// let empuje = pelota.penetration(&pared).unwrap();
    /// assert_eq!(empuje, vec2(-1.0, 0.0)); // hay que moverla 1 unidad a la izquierda
    /// ```
    pub fn penetration(&self, other: &Rect) -> Option<Vec2> {
        if !self.intersects(other) {
            return None;
        }
        let push_left = other.min.x - self.max.x; // negativo
        let push_right = other.max.x - self.min.x; // positivo
        let push_down = other.min.y - self.max.y;
        let push_up = other.max.y - self.min.y;

        let dx = if -push_left < push_right {
            push_left
        } else {
            push_right
        };
        let dy = if -push_down < push_up {
            push_down
        } else {
            push_up
        };

        if dx.abs() < dy.abs() {
            Some(Vec2::new(dx, 0.0))
        } else {
            Some(Vec2::new(0.0, dy))
        }
    }

    /// Devuelve el rectángulo desplazado.
    pub fn translated(&self, offset: Vec2) -> Self {
        Self {
            min: self.min + offset,
            max: self.max + offset,
        }
    }

    /// Devuelve el rectángulo agrandado `amount` por cada lado (negativo = encoger).
    pub fn expanded(&self, amount: f32) -> Self {
        Self {
            min: self.min - Vec2::splat(amount),
            max: self.max + Vec2::splat(amount),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centro_y_tamano() {
        let r = Rect::from_center_size(vec2(10.0, 5.0), vec2(4.0, 2.0));
        assert_eq!(r.min, vec2(8.0, 4.0));
        assert_eq!(r.max, vec2(12.0, 6.0));
        assert_eq!(r.center(), vec2(10.0, 5.0));
        assert_eq!(r.size(), vec2(4.0, 2.0));
    }

    #[test]
    fn esquinas_en_cualquier_orden() {
        let r = Rect::from_corners(vec2(3.0, -1.0), vec2(-1.0, 2.0));
        assert_eq!(r.min, vec2(-1.0, -1.0));
        assert_eq!(r.max, vec2(3.0, 2.0));
    }

    #[test]
    fn contiene_puntos() {
        let r = Rect::from_center_size(Vec2::ZERO, vec2(2.0, 2.0));
        assert!(r.contains(Vec2::ZERO));
        assert!(r.contains(vec2(1.0, 1.0)));
        assert!(!r.contains(vec2(1.1, 0.0)));
    }

    #[test]
    fn interseccion() {
        let a = Rect::from_center_size(Vec2::ZERO, vec2(2.0, 2.0));
        let b = Rect::from_center_size(vec2(1.5, 0.0), vec2(2.0, 2.0));
        let c = Rect::from_center_size(vec2(2.0, 0.0), vec2(2.0, 2.0)); // solo se tocan
        assert!(a.intersects(&b));
        assert!(!a.intersects(&c));
    }

    #[test]
    fn penetracion_por_el_eje_minimo() {
        let suelo = Rect::from_center_size(vec2(0.0, -5.0), vec2(100.0, 10.0));
        // Caja que se hundió 2 unidades en el suelo.
        let caja = Rect::from_center_size(vec2(0.0, 0.0), vec2(4.0, 4.0));
        assert_eq!(caja.penetration(&suelo), Some(vec2(0.0, 2.0)));
        // Sin solapamiento no hay empuje.
        let lejos = caja.translated(vec2(0.0, 50.0));
        assert_eq!(lejos.penetration(&suelo), None);
    }
}
