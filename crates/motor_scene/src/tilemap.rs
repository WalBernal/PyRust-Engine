//! Mapas de tiles: una cuadrícula de baldosas sacadas de una hoja de sprites.
//!
//! La fila 0 es la **de arriba** (como se lee en el archivo de texto) y la
//! esquina inferior izquierda del mapa está en la posición de la entidad.

use motor_core::math::{Rect, Vec2, vec2};
use motor_render::{Anchor, DrawList, Sprite, SpriteSheet};

/// Componente: un mapa de tiles.
#[derive(Debug, Clone, PartialEq)]
pub struct TileMap {
    /// Hoja de sprites con los tiles.
    pub tileset: SpriteSheet,
    /// Tamaño de cada tile en unidades del mundo.
    pub tile_size: f32,
    /// Columnas.
    pub cols: usize,
    /// Filas.
    pub rows: usize,
    /// Índice del tile en la hoja (o `None` = vacío), fila a fila desde arriba.
    pub tiles: Vec<Option<u32>>,
    /// ¿Es sólida cada celda? (Mismo orden que `tiles`.)
    pub solid: Vec<bool>,
    /// Capa de dibujo.
    pub layer: i32,
}

impl TileMap {
    /// Mapa vacío de `cols × rows`.
    pub fn new(tileset: SpriteSheet, tile_size: f32, cols: usize, rows: usize) -> Self {
        Self {
            tileset,
            tile_size,
            cols,
            rows,
            tiles: vec![None; cols * rows],
            solid: vec![false; cols * rows],
            layer: -10,
        }
    }

    fn index(&self, col: usize, row: usize) -> Option<usize> {
        (col < self.cols && row < self.rows).then(|| row * self.cols + col)
    }

    /// Tile en una celda.
    pub fn tile(&self, col: usize, row: usize) -> Option<u32> {
        self.index(col, row).and_then(|i| self.tiles[i])
    }

    /// ¿Es sólida la celda? (Fuera del mapa: no.)
    pub fn is_solid(&self, col: usize, row: usize) -> bool {
        self.index(col, row).is_some_and(|i| self.solid[i])
    }

    /// Cambia una celda.
    pub fn set(&mut self, col: usize, row: usize, tile: Option<u32>, solid: bool) {
        if let Some(i) = self.index(col, row) {
            self.tiles[i] = tile;
            self.solid[i] = solid;
        }
    }

    /// Centro de una celda, relativo a la esquina inferior izquierda del mapa.
    pub fn cell_center(&self, col: usize, row: usize) -> Vec2 {
        let flipped_row = self.rows - 1 - row;
        vec2(
            (col as f32 + 0.5) * self.tile_size,
            (flipped_row as f32 + 0.5) * self.tile_size,
        )
    }

    /// Celda que contiene el punto `local` (relativo a la esquina inferior izquierda).
    pub fn cell_at(&self, local: Vec2) -> Option<(usize, usize)> {
        if local.x < 0.0 || local.y < 0.0 {
            return None;
        }
        let col = (local.x / self.tile_size) as usize;
        let row_from_bottom = (local.y / self.tile_size) as usize;
        (col < self.cols && row_from_bottom < self.rows)
            .then(|| (col, self.rows - 1 - row_from_bottom))
    }

    /// Rectángulo que ocupa el mapa, relativo a su esquina inferior izquierda.
    pub fn local_bounds(&self) -> Rect {
        Rect::from_corners(
            Vec2::ZERO,
            vec2(self.cols as f32, self.rows as f32) * self.tile_size,
        )
    }

    /// Rectángulos sólidos fusionados (relativos a la esquina inferior izquierda).
    ///
    /// En lugar de un colisionador por tile se unen los tiles sólidos contiguos:
    /// primero en tramos horizontales y luego los tramos idénticos de filas
    /// seguidas. Menos colisionadores = física más rápida y sin "enganches" en
    /// las juntas entre tiles.
    pub fn solid_rects(&self) -> Vec<Rect> {
        // (columna inicial, columna final exclusiva, fila superior, fila inferior)
        let mut open: Vec<(usize, usize, usize, usize)> = Vec::new();
        let mut done: Vec<(usize, usize, usize, usize)> = Vec::new();

        for row in 0..self.rows {
            let mut runs = Vec::new();
            let mut col = 0;
            while col < self.cols {
                if self.is_solid(col, row) {
                    let start = col;
                    while col < self.cols && self.is_solid(col, row) {
                        col += 1;
                    }
                    runs.push((start, col));
                } else {
                    col += 1;
                }
            }

            let mut still_open = Vec::new();
            for rect in open.drain(..) {
                let (start, end, top, _) = rect;
                if let Some(pos) = runs.iter().position(|&r| r == (start, end)) {
                    runs.remove(pos);
                    still_open.push((start, end, top, row));
                } else {
                    done.push(rect);
                }
            }
            for (start, end) in runs {
                still_open.push((start, end, row, row));
            }
            open = still_open;
        }
        done.extend(open);

        done.into_iter()
            .map(|(start, end, top, bottom)| {
                let ts = self.tile_size;
                let min = vec2(start as f32 * ts, (self.rows - 1 - bottom) as f32 * ts);
                let max = vec2(end as f32 * ts, (self.rows - top) as f32 * ts);
                Rect::from_corners(min, max)
            })
            .collect()
    }

    /// Dibuja los tiles visibles. `origin` = esquina inferior izquierda en el mundo.
    pub fn draw(&self, draw: &mut DrawList, origin: Vec2, view: Rect) {
        let ts = self.tile_size;
        let local = view.translated(-origin);
        let col_min = (local.min.x / ts).floor().max(0.0) as usize;
        let col_max = ((local.max.x / ts).ceil().max(0.0) as usize).min(self.cols);
        let bottom_min = (local.min.y / ts).floor().max(0.0) as usize;
        let bottom_max = ((local.max.y / ts).ceil().max(0.0) as usize).min(self.rows);

        // Un pelín más grande que el tile para que no se vean rendijas al hacer zoom.
        let size = Vec2::splat(ts + 0.02);
        for row_from_bottom in bottom_min..bottom_max {
            let row = self.rows - 1 - row_from_bottom;
            for col in col_min..col_max {
                if let Some(tile) = self.tile(col, row) {
                    let pos = origin + vec2(col as f32 * ts, row_from_bottom as f32 * ts);
                    draw.sprite(
                        Sprite::new(self.tileset.texture)
                            .region(self.tileset.region(tile))
                            .at(pos)
                            .size(size)
                            .anchor(Anchor::BottomLeft)
                            .layer(self.layer),
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use motor_render::TextureId;

    /// Construye un mapa a partir de texto: '#' = sólido.
    fn mapa(filas: &[&str]) -> TileMap {
        let sheet = SpriteSheet::new(TextureId::from_raw(1), (16, 16), 16, 16);
        let mut map = TileMap::new(sheet, 10.0, filas[0].len(), filas.len());
        for (row, line) in filas.iter().enumerate() {
            for (col, c) in line.chars().enumerate() {
                if c == '#' {
                    map.set(col, row, Some(0), true);
                }
            }
        }
        map
    }

    #[test]
    fn un_suelo_es_un_solo_rectangulo() {
        let map = mapa(&["......", "......", "######"]);
        let rects = map.solid_rects();
        assert_eq!(
            rects,
            vec![Rect::from_corners(vec2(0.0, 0.0), vec2(60.0, 10.0))]
        );
    }

    #[test]
    fn bloques_iguales_en_filas_seguidas_se_unen() {
        let map = mapa(&["##....", "##....", "######"]);
        let mut rects = map.solid_rects();
        rects.sort_by(|a, b| a.min.y.total_cmp(&b.min.y));
        assert_eq!(rects.len(), 2);
        assert_eq!(
            rects[0],
            Rect::from_corners(vec2(0.0, 0.0), vec2(60.0, 10.0))
        );
        assert_eq!(
            rects[1],
            Rect::from_corners(vec2(0.0, 10.0), vec2(20.0, 30.0))
        );
    }

    #[test]
    fn el_area_solida_se_conserva() {
        let map = mapa(&["#..#.#", "####.#", ".##..#", "######"]);
        let solidos = map.solid.iter().filter(|s| **s).count() as f32;
        let area: f32 = map
            .solid_rects()
            .iter()
            .map(|r| r.size().x * r.size().y)
            .sum();
        assert_eq!(area, solidos * 100.0);
    }

    #[test]
    fn celdas_y_coordenadas() {
        let map = mapa(&["....", "...."]);
        assert_eq!(map.cell_center(0, 1), vec2(5.0, 5.0)); // fila de abajo
        assert_eq!(map.cell_center(3, 0), vec2(35.0, 15.0));
        assert_eq!(map.cell_at(vec2(35.0, 15.0)), Some((3, 0)));
        assert_eq!(map.cell_at(vec2(-1.0, 5.0)), None);
        assert_eq!(map.local_bounds().max, vec2(40.0, 20.0));
    }
}
