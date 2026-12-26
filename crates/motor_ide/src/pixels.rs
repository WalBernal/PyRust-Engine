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

    /// Elipse entre dos esquinas (rellena o solo el borde).
    pub fn ellipse(&mut self, a: (i32, i32), b: (i32, i32), color: Rgba, filled: bool) {
        let (x0, x1) = (a.0.min(b.0), a.0.max(b.0));
        let (y0, y1) = (a.1.min(b.1), a.1.max(b.1));
        let cx = (x0 + x1) as f32 * 0.5;
        let cy = (y0 + y1) as f32 * 0.5;
        let rx = ((x1 - x0) as f32 * 0.5).max(0.5);
        let ry = ((y1 - y0) as f32 * 0.5).max(0.5);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = (x as f32 - cx) / rx;
                let dy = (y as f32 - cy) / ry;
                let d = dx * dx + dy * dy;
                if filled {
                    if d <= 1.05 {
                        self.set(x, y, color);
                    }
                } else {
                    let inner_x = (x as f32 - cx) / (rx - 1.0).max(0.1);
                    let inner_y = (y as f32 - cy) / (ry - 1.0).max(0.1);
                    let di = inner_x * inner_x + inner_y * inner_y;
                    if d <= 1.08 && (rx <= 1.0 || ry <= 1.0 || di >= 0.85) {
                        self.set(x, y, color);
                    }
                }
            }
        }
    }

    /// Pinta un bloque cuadrado de tamaño `brush` centrado en `(x, y)`.
    pub fn stamp(&mut self, x: i32, y: i32, brush: i32, color: Rgba) {
        let b = brush.clamp(1, 8);
        let half = b / 2;
        for dy in 0..b {
            for dx in 0..b {
                self.set(x + dx - half, y + dy - half, color);
            }
        }
    }

    /// Voltea la imagen horizontalmente (o solo un cuadro si se indica).
    pub fn flip_h(&mut self, region: Option<(u32, u32, u32, u32)>) {
        let (rx, ry, rw, rh) = region.unwrap_or((0, 0, self.width, self.height));
        for y in ry..(ry + rh).min(self.height) {
            for x in 0..(rw / 2) {
                let x0 = rx + x;
                let x1 = rx + rw - 1 - x;
                if x1 < self.width {
                    let a = self.get(x0 as i32, y as i32).unwrap_or(TRANSPARENT);
                    let b = self.get(x1 as i32, y as i32).unwrap_or(TRANSPARENT);
                    self.set(x0 as i32, y as i32, b);
                    self.set(x1 as i32, y as i32, a);
                }
            }
        }
    }

    /// Voltea la imagen verticalmente (o solo un cuadro si se indica).
    pub fn flip_v(&mut self, region: Option<(u32, u32, u32, u32)>) {
        let (rx, ry, rw, rh) = region.unwrap_or((0, 0, self.width, self.height));
        for y in 0..(rh / 2) {
            let y0 = ry + y;
            let y1 = ry + rh - 1 - y;
            if y1 < self.height {
                for x in rx..(rx + rw).min(self.width) {
                    let a = self.get(x as i32, y0 as i32).unwrap_or(TRANSPARENT);
                    let b = self.get(x as i32, y1 as i32).unwrap_or(TRANSPARENT);
                    self.set(x as i32, y0 as i32, b);
                    self.set(x as i32, y1 as i32, a);
                }
            }
        }
    }

    /// Añade un fotograma nuevo (vacío o duplicando el fotograma `copy_from`) a
    /// la derecha de una tira horizontal de fotogramas de ancho `fw`.
    pub fn append_frame(&self, fw: u32, copy_from: Option<usize>) -> Self {
        let fw = fw.max(1);
        let old_frames = (self.width / fw).max(1);
        let mut out = self.resized(self.width + fw, self.height);
        if let Some(src_idx) = copy_from
            && src_idx < old_frames as usize
        {
            let sx0 = src_idx as u32 * fw;
            let dx0 = self.width;
            for y in 0..self.height as i32 {
                for x in 0..fw as i32 {
                    if let Some(c) = self.get(sx0 as i32 + x, y) {
                        out.set(dx0 as i32 + x, y, c);
                    }
                }
            }
        }
        out
    }

    /// Borra el fotograma `index` de una tira horizontal (si hay más de 1).
    pub fn remove_frame(&self, fw: u32, index: usize) -> Option<Self> {
        let fw = fw.max(1);
        let frames = (self.width / fw) as usize;
        if frames <= 1 || index >= frames {
            return None;
        }
        let mut out = Self::new(self.width - fw, self.height);
        let mut dst_f = 0usize;
        for f in 0..frames {
            if f == index {
                continue;
            }
            for y in 0..self.height as i32 {
                for x in 0..fw as i32 {
                    if let Some(c) = self.get(f as i32 * fw as i32 + x, y) {
                        out.set(dst_f as i32 * fw as i32 + x, y, c);
                    }
                }
            }
            dst_f += 1;
        }
        Some(out)
    }

    /// Pinta un bloque cuadrado con tramado 2×2 (tablero de ajedrez entre `color_a` y `color_b`).
    pub fn dither_stamp(&mut self, x: i32, y: i32, brush: i32, color_a: Rgba, color_b: Rgba) {
        let b = brush.clamp(1, 8);
        let half = b / 2;
        for dy in 0..b {
            for dx in 0..b {
                let px = x + dx - half;
                let py = y + dy - half;
                let c = if (px + py).rem_euclid(2) == 0 {
                    color_a
                } else {
                    color_b
                };
                self.set(px, py, c);
            }
        }
    }

    /// Bote de pintura con tramado 2×2 (dithering retro) entre `color_a` y `color_b`.
    pub fn dither_fill(&mut self, x: i32, y: i32, color_a: Rgba, color_b: Rgba) {
        let Some(target) = self.get(x, y) else {
            return;
        };
        let mut visited = vec![false; (self.width * self.height) as usize];
        let mut stack = vec![(x, y)];
        while let Some((px, py)) = stack.pop() {
            let Some(idx) = self.index(px, py) else {
                continue;
            };
            if visited[idx] || self.pixels[idx] != target {
                continue;
            }
            visited[idx] = true;
            let c = if (px + py).rem_euclid(2) == 0 {
                color_a
            } else {
                color_b
            };
            self.pixels[idx] = c;
            stack.extend([(px + 1, py), (px - 1, py), (px, py + 1), (px, py - 1)]);
        }
    }

    /// Añade un contorno automático de 1 px alrededor de todos los píxeles opacos.
    pub fn auto_outline(&mut self, outline_color: Rgba) {
        if outline_color[3] == 0 {
            return;
        }
        let (w, h) = (self.width, self.height);
        let snapshot = self.pixels.clone();
        let is_opaque = |x: i32, y: i32| -> bool {
            x >= 0
                && y >= 0
                && (x as u32) < w
                && (y as u32) < h
                && snapshot[(y as u32 * w + x as u32) as usize][3] > 0
        };
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                if is_opaque(x, y) {
                    continue;
                }
                if is_opaque(x - 1, y)
                    || is_opaque(x + 1, y)
                    || is_opaque(x, y - 1)
                    || is_opaque(x, y + 1)
                {
                    self.set(x, y, outline_color);
                }
            }
        }
    }

    /// Superpone otra capa (`top`) del mismo tamaño usando mezcla alfa estándar.
    pub fn composite_over(&mut self, top: &PixelImage) {
        let w = self.width.min(top.width) as i32;
        let h = self.height.min(top.height) as i32;
        for y in 0..h {
            for x in 0..w {
                let Some(src) = top.get(x, y) else {
                    continue;
                };
                if src[3] == 0 {
                    continue;
                }
                if src[3] == 255 {
                    self.set(x, y, src);
                    continue;
                }
                let dst = self.get(x, y).unwrap_or(TRANSPARENT);
                let sa = src[3] as f32 / 255.0;
                let da = dst[3] as f32 / 255.0;
                let out_a = sa + da * (1.0 - sa);
                if out_a <= 0.0 {
                    self.set(x, y, TRANSPARENT);
                } else {
                    let blend = |s: u8, d: u8| -> u8 {
                        ((s as f32 * sa + d as f32 * da * (1.0 - sa)) / out_a)
                            .round()
                            .clamp(0.0, 255.0) as u8
                    };
                    self.set(
                        x,
                        y,
                        [
                            blend(src[0], dst[0]),
                            blend(src[1], dst[1]),
                            blend(src[2], dst[2]),
                            (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
                        ],
                    );
                }
            }
        }
    }

    /// Escala entera *pixel-perfect* (vecino más cercano), ideal para pasar de 16×16 a 32×32.
    pub fn scale_nearest(&self, factor: u32) -> Self {
        let f = factor.max(1);
        if f == 1 {
            return self.clone();
        }
        let mut out = Self::new(self.width * f, self.height * f);
        for y in 0..self.height as i32 {
            for x in 0..self.width as i32 {
                let c = self.get(x, y).unwrap_or(TRANSPARENT);
                for dy in 0..f as i32 {
                    for dx in 0..f as i32 {
                        out.set(x * f as i32 + dx, y * f as i32 + dy, c);
                    }
                }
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
    const K: Rgba = [20, 16, 32, 255];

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

    #[test]
    fn elipse_espejo_y_cuadros() {
        let mut img = PixelImage::new(8, 8);
        img.ellipse((1, 1), (6, 6), R, true);
        assert!(count(&img, R) > 12);

        let mut f = PixelImage::new(4, 2);
        f.set(0, 0, R);
        f.flip_h(None);
        assert_eq!(f.get(3, 0), Some(R));
        f.flip_v(None);
        assert_eq!(f.get(3, 1), Some(R));

        let doubled = f.append_frame(4, Some(0));
        assert_eq!((doubled.width, doubled.height), (8, 2));
        assert_eq!(doubled.get(7, 1), Some(R));
        let back = doubled.remove_frame(4, 1).unwrap();
        assert_eq!(back, f);
    }

    #[test]
    fn tramado_contorno_capas_y_escala() {
        // Tramado 2×2 alterna exactamente color A y B en un cuadrado 4×4.
        let mut img = PixelImage::new(4, 4);
        img.dither_fill(0, 0, R, B);
        assert_eq!(count(&img, R), 8);
        assert_eq!(count(&img, B), 8);

        // Contorno automático rodea un bloque 2×2 en el centro con 8 píxeles vecinos en cruz.
        let mut box_img = PixelImage::new(6, 6);
        box_img.rect((2, 2), (3, 3), R, true);
        box_img.auto_outline(K);
        assert_eq!(count(&box_img, R), 4);
        assert_eq!(count(&box_img, K), 8);

        // Composición de capas respeta transparencia.
        let mut base = PixelImage::new(4, 4);
        base.set(0, 0, R);
        let mut top = PixelImage::new(4, 4);
        top.set(1, 1, B);
        base.composite_over(&top);
        assert_eq!(base.get(0, 0), Some(R));
        assert_eq!(base.get(1, 1), Some(B));

        // Escala 2× pixel-perfect.
        let scaled = base.scale_nearest(2);
        assert_eq!((scaled.width, scaled.height), (8, 8));
        assert_eq!(scaled.get(0, 0), Some(R));
        assert_eq!(scaled.get(1, 1), Some(R));
        assert_eq!(scaled.get(2, 2), Some(B));
    }
}
