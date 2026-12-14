//! Imagen RGBA editable píxel a píxel y sus herramientas de dibujo.

use std::path::Path;

/// Color RGBA (sin premultiplicar).
pub type Rgba = [u8; 4];

/// Píxel transparente.
pub const TRANSPARENT: Rgba = [0, 0, 0, 0];

/// Imagen en memoria. `(0, 0)` es la esquina superior izquierda.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PixelImage {
    /// Ancho en píxeles.
    pub width: u32,
    /// Alto en píxeles.
    pub height: u32,
    /// Píxeles por filas, de arriba abajo.
    pub pixels: Vec<Rgba>,
}

impl PixelImage {
    /// Imagen transparente.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![TRANSPARENT; (width * height) as usize],
        }
    }

    /// Lee un PNG (u otro formato que entienda `image`).
    pub fn load(path: &Path) -> Result<Self, String> {
        let img = image::open(path)
            .map_err(|e| format!("no se pudo abrir {}: {e}", path.display()))?
            .to_rgba8();
        let (width, height) = img.dimensions();
        let pixels = img
            .pixels()
            .map(|p| {
                // Los píxeles invisibles se guardan siempre igual.
                if p.0[3] == 0 { TRANSPARENT } else { p.0 }
            })
            .collect();
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    /// Guarda como PNG (crea la carpeta si hace falta).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let raw: Vec<u8> = self.pixels.iter().flatten().copied().collect();
        let img = image::RgbaImage::from_raw(self.width, self.height, raw)
            .ok_or("tamaño de imagen incoherente")?;
        img.save(path)
            .map_err(|e| format!("no se pudo guardar {}: {e}", path.display()))
    }

    /// Bytes RGBA seguidos (para subir la imagen como textura).
    pub fn as_bytes(&self) -> Vec<u8> {
        self.pixels.iter().flatten().copied().collect()
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        (x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height)
            .then(|| (y as u32 * self.width + x as u32) as usize)
    }

    /// Color de un píxel (o `None` fuera de la imagen).
    pub fn get(&self, x: i32, y: i32) -> Option<Rgba> {
        self.index(x, y).map(|i| self.pixels[i])
    }

    /// Pinta un píxel; fuera de la imagen no hace nada.
    pub fn set(&mut self, x: i32, y: i32, color: Rgba) {
        if let Some(i) = self.index(x, y) {
            self.pixels[i] = color;
        }
    }

    /// Línea de Bresenham entre dos píxeles (ambos incluidos).
    pub fn line(&mut self, (x0, y0): (i32, i32), (x1, y1): (i32, i32), color: Rgba) {
        let (dx, dy) = ((x1 - x0).abs(), -(y1 - y0).abs());
        let (sx, sy) = ((x1 - x0).signum(), (y1 - y0).signum());
        let (mut x, mut y, mut err) = (x0, y0, dx + dy);
        loop {
            self.set(x, y, color);
            if x == x1 && y == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x += sx;
            }
            if e2 <= dx {
                err += dx;
                y += sy;
            }
        }
    }

    /// Rectángulo entre dos esquinas (en cualquier orden), relleno o solo el borde.
    pub fn rect(&mut self, a: (i32, i32), b: (i32, i32), color: Rgba, filled: bool) {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        for y in y0..=y1 {
            for x in x0..=x1 {
                if filled || x == x0 || x == x1 || y == y0 || y == y1 {
                    self.set(x, y, color);
                }
            }
        }
    }

    /// Bote de pintura: rellena la zona del mismo color (vecinos en cruz).
    pub fn fill(&mut self, x: i32, y: i32, color: Rgba) {
        let Some(target) = self.get(x, y) else {
            return;
        };
        if target == color {
            return;
        }
        let mut stack = vec![(x, y)];
        while let Some((x, y)) = stack.pop() {
            if self.get(x, y) != Some(target) {
                continue;
            }
            self.set(x, y, color);
            stack.extend([(x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)]);
        }
    }

    /// Copia con otro tamaño; el contenido queda anclado arriba a la izquierda.
    pub fn resized(&self, width: u32, height: u32) -> Self {
        let mut out = Self::new(width, height);
        for y in 0..height.min(self.height) as i32 {
            for x in 0..width.min(self.width) as i32 {
                out.set(x, y, self.get(x, y).unwrap_or(TRANSPARENT));
            }
        }
        out
    }

    /// Colores distintos usados en la imagen (sin el transparente), en orden de aparición.
    pub fn used_colors(&self, max: usize) -> Vec<Rgba> {
        let mut out: Vec<Rgba> = Vec::new();
        for &p in &self.pixels {
            if p[3] != 0 && !out.contains(&p) {
                out.push(p);
                if out.len() == max {
                    break;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Rgba = [255, 0, 0, 255];
    const B: Rgba = [0, 0, 255, 255];

    fn count(img: &PixelImage, c: Rgba) -> usize {
        img.pixels.iter().filter(|&&p| p == c).count()
    }

    #[test]
    fn lineas_rectangulos_y_relleno() {
        let mut img = PixelImage::new(8, 8);
        img.line((0, 0), (7, 7), R);
        assert_eq!(count(&img, R), 8);
        assert_eq!(img.get(3, 3), Some(R));
        img.line((7, 0), (7, 0), B);
        assert_eq!(img.get(7, 0), Some(B));

        let mut img = PixelImage::new(8, 8);
        img.rect((6, 6), (1, 1), R, false);
        assert_eq!(count(&img, R), 20, "borde de 6×6");
        img.fill(3, 3, B);
        assert_eq!(
            count(&img, B),
            16,
            "el interior de 4×4, sin salir del borde"
        );
        img.fill(0, 0, B);
        assert_eq!(
            count(&img, B),
            64 - 20,
            "fuera del borde también se rellena"
        );
        img.fill(-1, 0, R); // fuera de la imagen: nada
        img.set(100, 100, R);
        assert_eq!(count(&img, R), 20);
    }

    #[test]
    fn cambiar_tamano_y_colores_usados() {
        let mut img = PixelImage::new(4, 2);
        img.set(3, 1, R);
        img.set(0, 0, B);
        let big = img.resized(6, 6);
        assert_eq!((big.width, big.height), (6, 6));
        assert_eq!(big.get(3, 1), Some(R));
        assert_eq!(big.get(5, 5), Some(TRANSPARENT));
        let small = img.resized(2, 2);
        assert_eq!(count(&small, R), 0);
        assert_eq!(img.used_colors(8), vec![B, R]);
    }

    #[test]
    fn guardar_y_leer_png() {
        let dir = std::env::temp_dir().join("motor_ide_pruebas");
        let path = dir.join("pixels.png");
        let mut img = PixelImage::new(3, 2);
        img.set(1, 0, R);
        img.set(2, 1, [10, 20, 30, 128]);
        img.save(&path).unwrap();
        assert_eq!(PixelImage::load(&path).unwrap(), img);
    }
}
