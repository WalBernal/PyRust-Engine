//! Colores.
//!
//! [`Color`] guarda los valores en espacio **lineal**, que es el que usa la GPU
//! para mezclar y sumar luz correctamente. Los colores que conocemos de editores
//! de imagen o CSS (`#FF8800`, `rgb(255, 136, 0)`) están en espacio **sRGB**:
//! para crearlos usa [`Color::srgb`], [`Color::srgb_u8`] o [`Color::hsv`], que
//! hacen la conversión por ti.

/// Color RGBA en espacio lineal, con componentes entre 0 y 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    /// Rojo (lineal).
    pub r: f32,
    /// Verde (lineal).
    pub g: f32,
    /// Azul (lineal).
    pub b: f32,
    /// Opacidad: 0 = transparente, 1 = opaco.
    pub a: f32,
}

impl Color {
    /// Negro.
    pub const BLACK: Self = Self::linear_rgba(0.0, 0.0, 0.0, 1.0);
    /// Blanco.
    pub const WHITE: Self = Self::linear_rgba(1.0, 1.0, 1.0, 1.0);
    /// Rojo puro.
    pub const RED: Self = Self::linear_rgba(1.0, 0.0, 0.0, 1.0);
    /// Verde puro.
    pub const GREEN: Self = Self::linear_rgba(0.0, 1.0, 0.0, 1.0);
    /// Azul puro.
    pub const BLUE: Self = Self::linear_rgba(0.0, 0.0, 1.0, 1.0);
    /// Totalmente transparente.
    pub const TRANSPARENT: Self = Self::linear_rgba(0.0, 0.0, 0.0, 0.0);

    /// Crea un color directamente en espacio lineal.
    pub const fn linear_rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    /// Crea un color opaco a partir de valores sRGB entre 0 y 1.
    pub fn srgb(r: f32, g: f32, b: f32) -> Self {
        Self::linear_rgba(srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), 1.0)
    }

    /// Crea un color opaco a partir de valores sRGB entre 0 y 255 (como en CSS).
    pub fn srgb_u8(r: u8, g: u8, b: u8) -> Self {
        Self::srgb(
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
        )
    }

    /// Lee un color sRGB escrito como en CSS: `"#rrggbb"` o `"#rrggbbaa"`.
    ///
    /// ```
    /// # use motor_core::Color;
    /// assert_eq!(Color::from_hex("#ffffff"), Some(Color::WHITE));
    /// assert_eq!(Color::from_hex("rojo"), None);
    /// ```
    pub fn from_hex(text: &str) -> Option<Self> {
        let hex = text.strip_prefix('#')?;
        if !hex.is_ascii() || (hex.len() != 6 && hex.len() != 8) {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
        let color = Self::srgb_u8(byte(0)?, byte(2)?, byte(4)?);
        Some(if hex.len() == 8 {
            color.with_alpha(f32::from(byte(6)?) / 255.0)
        } else {
            color
        })
    }

    /// Crea un color a partir de tono (grados, 0..360), saturación y brillo (0..1).
    pub fn hsv(hue_degrees: f32, saturation: f32, value: f32) -> Self {
        let h = hue_degrees.rem_euclid(360.0) / 60.0;
        let s = saturation.clamp(0.0, 1.0);
        let v = value.clamp(0.0, 1.0);

        let c = v * s;
        let x = c * (1.0 - (h % 2.0 - 1.0).abs());
        let m = v - c;
        let (r, g, b) = match h as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        Self::srgb(r + m, g + m, b + m)
    }

    /// Componentes sRGB entre 0 y 255 (como en CSS); la opacidad, también 0..255.
    ///
    /// ```
    /// # use motor_core::Color;
    /// assert_eq!(Color::from_hex("#ff8000").unwrap().to_srgba_u8(), [255, 128, 0, 255]);
    /// ```
    pub fn to_srgba_u8(self) -> [u8; 4] {
        let byte = |c: f32| (c.clamp(0.0, 1.0) * 255.0).round() as u8;
        [
            byte(linear_to_srgb(self.r)),
            byte(linear_to_srgb(self.g)),
            byte(linear_to_srgb(self.b)),
            byte(self.a),
        ]
    }

    /// Devuelve el mismo color con otra opacidad.
    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// Interpola linealmente entre `self` (t = 0) y `other` (t = 1).
    pub fn lerp(self, other: Self, t: f32) -> Self {
        Self {
            r: self.r + (other.r - self.r) * t,
            g: self.g + (other.g - self.g) * t,
            b: self.b + (other.b - self.b) * t,
            a: self.a + (other.a - self.a) * t,
        }
    }
}

impl Default for Color {
    fn default() -> Self {
        Self::BLACK
    }
}

/// Convierte un componente sRGB (0..1) a lineal.
fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Convierte un componente lineal (0..1) a sRGB.
fn linear_to_srgb(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ida_y_vuelta_srgb_u8() {
        for v in [0u8, 1, 10, 54, 128, 200, 254, 255] {
            assert_eq!(Color::srgb_u8(v, v, v).to_srgba_u8(), [v, v, v, 255]);
        }
    }

    fn casi_igual(a: Color, b: Color) -> bool {
        const EPS: f32 = 1e-4;
        (a.r - b.r).abs() < EPS
            && (a.g - b.g).abs() < EPS
            && (a.b - b.b).abs() < EPS
            && (a.a - b.a).abs() < EPS
    }

    #[test]
    fn extremos_srgb_no_cambian() {
        assert!(casi_igual(Color::srgb_u8(255, 255, 255), Color::WHITE));
        assert!(casi_igual(Color::srgb_u8(0, 0, 0), Color::BLACK));
    }

    #[test]
    fn gris_medio_srgb_es_mas_oscuro_en_lineal() {
        let gris = Color::srgb(0.5, 0.5, 0.5);
        assert!((gris.r - 0.214).abs() < 1e-3);
    }

    #[test]
    fn hsv_colores_primarios() {
        assert!(casi_igual(Color::hsv(0.0, 1.0, 1.0), Color::RED));
        assert!(casi_igual(Color::hsv(120.0, 1.0, 1.0), Color::GREEN));
        assert!(casi_igual(Color::hsv(240.0, 1.0, 1.0), Color::BLUE));
        // El tono da la vuelta: 360° = 0°, -120° = 240°.
        assert!(casi_igual(Color::hsv(360.0, 1.0, 1.0), Color::RED));
        assert!(casi_igual(Color::hsv(-120.0, 1.0, 1.0), Color::BLUE));
    }

    #[test]
    fn lerp_en_los_extremos_y_la_mitad() {
        assert!(casi_igual(
            Color::BLACK.lerp(Color::WHITE, 0.0),
            Color::BLACK
        ));
        assert!(casi_igual(
            Color::BLACK.lerp(Color::WHITE, 1.0),
            Color::WHITE
        ));
        assert!(casi_igual(
            Color::BLACK.lerp(Color::WHITE, 0.5),
            Color::linear_rgba(0.5, 0.5, 0.5, 1.0)
        ));
    }
}
