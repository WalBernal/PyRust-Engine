//! Empaquetado de imágenes pequeñas dentro de una textura grande (atlas).
//!
//! Usamos el algoritmo de "estanterías": se colocan de izquierda a derecha en
//! una fila; cuando no caben, se abre una fila nueva debajo, tan alta como la
//! imagen más alta de la anterior. Es simple y funciona muy bien con glifos de
//! texto, que tienen alturas parecidas.

/// Posición y tamaño de una imagen dentro del atlas, en píxeles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AtlasRegion {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct ShelfPacker {
    width: u32,
    height: u32,
    padding: u32,
    cursor_x: u32,
    cursor_y: u32,
    shelf_height: u32,
}

impl ShelfPacker {
    /// `padding`: píxeles vacíos entre imágenes, para que el filtrado lineal
    /// no mezcle una con su vecina.
    pub fn new(width: u32, height: u32, padding: u32) -> Self {
        Self {
            width,
            height,
            padding,
            cursor_x: 0,
            cursor_y: 0,
            shelf_height: 0,
        }
    }

    /// Reserva un hueco de `w × h`. Devuelve `None` si el atlas está lleno.
    pub fn alloc(&mut self, w: u32, h: u32) -> Option<AtlasRegion> {
        let padded_w = w + self.padding;
        let padded_h = h + self.padding;
        if padded_w > self.width || padded_h > self.height {
            return None;
        }
        if self.cursor_x + padded_w > self.width {
            // Fila nueva.
            self.cursor_y += self.shelf_height;
            self.cursor_x = 0;
            self.shelf_height = 0;
        }
        if self.cursor_y + padded_h > self.height {
            return None;
        }
        let region = AtlasRegion {
            x: self.cursor_x,
            y: self.cursor_y,
            w,
            h,
        };
        self.cursor_x += padded_w;
        self.shelf_height = self.shelf_height.max(padded_h);
        Some(region)
    }

    /// Vacía el atlas.
    pub fn reset(&mut self) {
        self.cursor_x = 0;
        self.cursor_y = 0;
        self.shelf_height = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn se_solapan(a: AtlasRegion, b: AtlasRegion) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    #[test]
    fn llena_una_fila_y_pasa_a_la_siguiente() {
        let mut p = ShelfPacker::new(10, 10, 0);
        assert_eq!(
            p.alloc(4, 3),
            Some(AtlasRegion {
                x: 0,
                y: 0,
                w: 4,
                h: 3
            })
        );
        assert_eq!(
            p.alloc(4, 2),
            Some(AtlasRegion {
                x: 4,
                y: 0,
                w: 4,
                h: 2
            })
        );
        // No cabe en la fila (8 + 4 > 10): baja tanto como la más alta (3).
        assert_eq!(
            p.alloc(4, 4),
            Some(AtlasRegion {
                x: 0,
                y: 3,
                w: 4,
                h: 4
            })
        );
    }

    #[test]
    fn devuelve_none_cuando_esta_lleno() {
        let mut p = ShelfPacker::new(8, 8, 0);
        assert!(p.alloc(8, 8).is_some());
        assert!(p.alloc(1, 1).is_none());
        assert!(ShelfPacker::new(8, 8, 0).alloc(9, 1).is_none());
        p.reset();
        assert!(p.alloc(1, 1).is_some());
    }

    #[test]
    fn ninguna_region_se_solapa() {
        let mut p = ShelfPacker::new(256, 256, 1);
        let mut regiones = Vec::new();
        for i in 0..200u32 {
            if let Some(r) = p.alloc(5 + i % 13, 7 + i % 11) {
                regiones.push(r);
            }
        }
        assert!(regiones.len() > 100);
        for (i, a) in regiones.iter().enumerate() {
            assert!(a.x + a.w <= 256 && a.y + a.h <= 256);
            for b in &regiones[i + 1..] {
                assert!(!se_solapan(*a, *b), "{a:?} y {b:?} se solapan");
            }
        }
    }
}
