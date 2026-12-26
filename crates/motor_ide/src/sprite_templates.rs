//! Galería de plantillas *pixel art* editables y paletas temáticas retro.
//!
//! Todas las siluetas se definen en 16×16 píxeles (y pueden escalarse a 32×32
//! *pixel-perfect*) para que los alumnos puedan abrirlas, recolorearlas y
//! modificarlas directamente en el editor de Sprites.

use crate::pixels::{PixelImage, Rgba, TRANSPARENT};
use crate::theme;

/// Paleta temática de colores para el editor de Sprites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteKind {
    /// Paleta clásica de Py-Rust Engine.
    Classic,
    /// Tonos verde oliva clásicos de Game Boy (8 tonos).
    GameBoy,
    /// Paleta retro de 16 colores estilo NES.
    Nes,
    /// Neones cian, magenta, obsidiana y ámbar estilo Cyberpunk.
    Cyberpunk,
    /// Tonos medievales, oro, esmeralda y piedra para RPG de Fantasía.
    Fantasy,
    /// Colores suaves estilo indie acogedor (Pastel).
    Pastel,
}

impl PaletteKind {
    /// Todas las paletas disponibles.
    pub const ALL: [Self; 6] = [
        Self::Classic,
        Self::GameBoy,
        Self::Nes,
        Self::Cyberpunk,
        Self::Fantasy,
        Self::Pastel,
    ];

    /// Nombre visible de la paleta.
    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Clásica",
            Self::GameBoy => "Game Boy",
            Self::Nes => "NES",
            Self::Cyberpunk => "Cyberpunk",
            Self::Fantasy => "Fantasía",
            Self::Pastel => "Pastel",
        }
    }

    /// Lista de colores RGBA (con transparente al principio).
    pub fn colors(self) -> Vec<Rgba> {
        let mut out = vec![TRANSPARENT];
        let rgb: &[[u8; 3]] = match self {
            Self::Classic => &theme::PALETTE,
            Self::GameBoy => &[
                [0x0f, 0x38, 0x0f],
                [0x1e, 0x52, 0x1e],
                [0x30, 0x62, 0x30],
                [0x4d, 0x7c, 0x30],
                [0x6b, 0x94, 0x26],
                [0x8b, 0xac, 0x0f],
                [0x9b, 0xbc, 0x0f],
                [0xc4, 0xd9, 0x57],
                [0x0b, 0x20, 0x16],
                [0x19, 0x3c, 0x2a],
                [0x32, 0x68, 0x4b],
                [0x5c, 0x9c, 0x6b],
                [0x88, 0xc0, 0x70],
                [0xb5, 0xdf, 0x8f],
                [0xe0, 0xf8, 0xd0],
                [0xff, 0xff, 0xff],
            ],
            Self::Nes => &[
                [0x00, 0x00, 0x00],
                [0xfc, 0xfc, 0xfc],
                [0x7c, 0x7c, 0x7c],
                [0xbc, 0xbc, 0xbc],
                [0xa8, 0x10, 0x00],
                [0xf8, 0x38, 0x00],
                [0xfc, 0xa0, 0x44],
                [0xf8, 0xd8, 0x78],
                [0x00, 0x68, 0x00],
                [0x00, 0xb8, 0x00],
                [0xb8, 0xf8, 0x18],
                [0x00, 0x58, 0xf8],
                [0x3c, 0xbc, 0xfc],
                [0x68, 0x44, 0xfc],
                [0xd8, 0x00, 0xcc],
                [0xf8, 0x78, 0xf8],
            ],
            Self::Cyberpunk => &[
                [0x09, 0x0b, 0x14],
                [0x16, 0x1b, 0x2e],
                [0x26, 0x32, 0x4f],
                [0x00, 0xe5, 0xff],
                [0x72, 0xf4, 0xff],
                [0xff, 0x2a, 0x85],
                [0xff, 0x7a, 0xb8],
                [0x9d, 0x4e, 0xdd],
                [0xc7, 0x7d, 0xff],
                [0x22, 0xe5, 0x8b],
                [0xa3, 0xff, 0x47],
                [0xff, 0xb7, 0x03],
                [0xff, 0x54, 0x00],
                [0xff, 0x1e, 0x42],
                [0xc8, 0xd6, 0xe5],
                [0xff, 0xff, 0xff],
            ],
            Self::Fantasy => &[
                [0x1c, 0x16, 0x24],
                [0x44, 0x38, 0x4d],
                [0x7b, 0x75, 0x85],
                [0xc4, 0xc2, 0xcf],
                [0x59, 0x31, 0x1f],
                [0x8c, 0x52, 0x30],
                [0xc9, 0x88, 0x4d],
                [0xf5, 0xd3, 0xa1],
                [0x20, 0x52, 0x38],
                [0x3b, 0x9c, 0x52],
                [0x94, 0xd6, 0x54],
                [0x24, 0x4c, 0x9c],
                [0x48, 0x90, 0xe8],
                [0x9e, 0x1c, 0x2b],
                [0xe6, 0x45, 0x39],
                [0xf5, 0xc5, 0x31],
            ],
            Self::Pastel => &[
                [0x2e, 0x29, 0x3a],
                [0x67, 0x5b, 0x75],
                [0xb8, 0xb0, 0xc4],
                [0xff, 0xf7, 0xf2],
                [0xff, 0x9e, 0xb5],
                [0xff, 0xc8, 0xd8],
                [0xff, 0xb8, 0x8c],
                [0xff, 0xe2, 0x9a],
                [0xa3, 0xe4, 0xb5],
                [0x7d, 0xc9, 0xb2],
                [0x8c, 0xd3, 0xff],
                [0xa8, 0xb5, 0xff],
                [0xcf, 0xa8, 0xff],
                [0xf0, 0xa8, 0xde],
                [0xc9, 0x97, 0x7e],
                [0x8f, 0x6b, 0x5d],
            ],
        };
        out.extend(rgb.iter().map(|&[r, g, b]| [r, g, b, 255]));
        out
    }
}

/// Categoría de una plantilla *pixel art*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemplateCategory {
    /// Personajes y enemigos.
    Characters,
    /// Objetos, armas y coleccionables.
    Items,
    /// Elementos del escenario y entorno.
    Environment,
    /// Elementos de interfaz / HUD.
    Ui,
}

impl TemplateCategory {
    /// Todas las categorías en orden de visualización.
    pub const ALL: [Self; 4] = [Self::Characters, Self::Items, Self::Environment, Self::Ui];

    /// Etiqueta visible.
    pub fn label(self) -> &'static str {
        match self {
            Self::Characters => "Personajes",
            Self::Items => "Objetos",
            Self::Environment => "Escenario",
            Self::Ui => "Interfaz UI",
        }
    }
}

/// Una plantilla *pixel art* editable incluida en el IDE.
pub struct SpriteTemplate {
    /// Identificador y nombre sugerido del archivo (`heroe`, `slime`...).
    pub id: &'static str,
    /// Nombre visible en la galería.
    pub label: &'static str,
    /// Categoría.
    pub category: TemplateCategory,
    /// 16 filas de 16 caracteres (`.` = transparente).
    rows: [&'static str; 16],
    /// Mapa de carácter a color RGB.
    legend: &'static [(char, [u8; 3])],
}

impl SpriteTemplate {
    /// Construye la imagen editable (16×16 si `scale == 1`, 32×32 si `scale == 2`).
    pub fn render(&self, scale: u32) -> PixelImage {
        let mut img = PixelImage::new(16, 16);
        for (y, row) in self.rows.iter().enumerate() {
            for (x, ch) in row.chars().take(16).enumerate() {
                if ch == '.' {
                    continue;
                }
                if let Some(&(_, [r, g, b])) = self.legend.iter().find(|&&(k, _)| k == ch) {
                    img.set(x as i32, y as i32, [r, g, b, 255]);
                }
            }
        }
        img.scale_nearest(scale.max(1))
    }
}

const OUT: [u8; 3] = [0x14, 0x10, 0x20];

/// Galería de 14 plantillas *pixel art* editables.
pub const SPRITE_TEMPLATES: &[SpriteTemplate] = &[
    // 1. Héroe
    SpriteTemplate {
        id: "heroe",
        label: "Héroe",
        category: TemplateCategory::Characters,
        rows: [
            ".....OOOOOO.....",
            "....OCCCCCCOO...",
            "...OCCCCCCCCO...",
            "...OSSSSSSSSO...",
            "...OSWOSOWOSO...",
            "...OSSSSSSSSO...",
            "....OOOOOOOO....",
            "...OOBBBBBBOO...",
            "..OSOBBYYBBOSO..",
            "..OSOBBBBBBOSO..",
            "...OOBBBBBBOO...",
            "....OOBBBBOO....",
            "....OOB..BOO....",
            "....OOB..BOO....",
            "...OODO..ODOO...",
            "...OOO....OOO...",
        ],
        legend: &[
            ('O', OUT),
            ('C', [0x38, 0xe6, 0xff]),
            ('S', [0xf5, 0xc7, 0x9b]),
            ('W', [0xff, 0xff, 0xff]),
            ('B', [0x2b, 0x62, 0xc9]),
            ('Y', [0xff, 0xd1, 0x3b]),
            ('D', [0x59, 0x31, 0x1f]),
        ],
    },
    // 2. Slime
    SpriteTemplate {
        id: "slime",
        label: "Slime",
        category: TemplateCategory::Characters,
        rows: [
            "................",
            "................",
            "................",
            ".....OOOOOO.....",
            "...OOGGGGGGOO...",
            "..OGGLLGGGGGG...",
            "..OGLLGGGGGGGO..",
            ".OGGGGGGGGGGGGO.",
            ".OGGOGGGGOGGGGO.",
            ".OGGOWGGOWGGGGO.",
            ".OGGGGGGGGGGGGO.",
            ".ODGGGGGGGGGGDO.",
            "..ODDDDDDDDDDO..",
            "...OOOOOOOOOO...",
            "................",
            "................",
        ],
        legend: &[
            ('O', OUT),
            ('G', [0x22, 0xe5, 0x8b]),
            ('L', [0x9e, 0xff, 0xc9]),
            ('D', [0x12, 0x94, 0x57]),
            ('W', [0xff, 0xff, 0xff]),
        ],
    },
    // 3. Guardia
    SpriteTemplate {
        id: "guardia",
        label: "Guardia",
        category: TemplateCategory::Characters,
        rows: [
            "......OOOO......",
            ".....ORRRRO.....",
            "....OMMMMMMO....",
            "...OMMMLLMMMO...",
            "...OMOOOOOOMO...",
            "...OMOSWOSOMO...",
            "....OMMMMMMO....",
            "...OORRRRRROO...",
            "..OMORRMMPROMO..",
            "..OMORRRRRROMO..",
            "...OOMMMMMMOO...",
            "....OOMMMMOO....",
            "....OOM..MOO....",
            "....OOM..MOO....",
            "...OODO..ODOO...",
            "...OOO....OOO...",
        ],
        legend: &[
            ('O', OUT),
            ('R', [0xd9, 0x32, 0x40]),
            ('M', [0x8b, 0x95, 0xa8]),
            ('L', [0xd8, 0xe0, 0xee]),
            ('S', [0xf2, 0xc1, 0x99]),
            ('W', [0xff, 0xff, 0xff]),
            ('P', [0xff, 0xc8, 0x3d]),
            ('D', [0x3d, 0x35, 0x45]),
        ],
    },
    // 4. Espada
    SpriteTemplate {
        id: "espada",
        label: "Espada",
        category: TemplateCategory::Items,
        rows: [
            "............OOO.",
            "...........OLLO.",
            "..........OLLMO.",
            ".........OLLMO..",
            "........OLLMO...",
            ".......OLLMO....",
            "......OLLMO.....",
            ".....OLLMO......",
            "..OO.OLMO.......",
            ".OYYOOLO........",
            "..OYYYO.........",
            "..ODYYYO........",
            ".ODDOOYYO.......",
            ".ODDO..OO.......",
            "OOYO............",
            "OOO.............",
        ],
        legend: &[
            ('O', OUT),
            ('L', [0xe2, 0xf3, 0xff]),
            ('M', [0x80, 0x9c, 0xb8]),
            ('Y', [0xff, 0xc8, 0x3d]),
            ('D', [0x7a, 0x44, 0x26]),
        ],
    },
    // 5. Moneda
    SpriteTemplate {
        id: "moneda",
        label: "Moneda",
        category: TemplateCategory::Items,
        rows: [
            "................",
            ".....OOOOOO.....",
            "...OOYYYYYYOO...",
            "..OYYLLLLYYYYO..",
            "..OYLYYYYYYDYO..",
            ".OYYLYYOOYYYDYO.",
            ".OYYYYOLLYDYYDO.",
            ".OYYYYOLLYDYYDO.",
            ".OYYYYOLLYDYYDO.",
            ".OYYYYOLLYDYYDO.",
            ".OYYYYYOOYYDDYO.",
            "..OYYYYYYYDDYO..",
            "..OYYDDDDDDYYO..",
            "...OOYYYYYYOO...",
            ".....OOOOOO.....",
            "................",
        ],
        legend: &[
            ('O', OUT),
            ('Y', [0xff, 0xc8, 0x3d]),
            ('L', [0xff, 0xf2, 0x9e]),
            ('D', [0xc9, 0x82, 0x16]),
        ],
    },
    // 6. Cofre
    SpriteTemplate {
        id: "cofre",
        label: "Cofre",
        category: TemplateCategory::Items,
        rows: [
            "................",
            "................",
            "..OOOOOOOOOOOO..",
            ".OYYBBBBBBBBYYO.",
            ".OYBLLLLLLLLBYO.",
            ".OYYBBBBBBBBYYO.",
            ".OOOOOOOOOOOOOO.",
            ".OYYYYYOOYYYYYO.",
            ".OYYBBBOOBBBYYO.",
            ".OYBBBBYYBBBBYO.",
            ".OYBBBBYYBBBBYO.",
            ".OYYBBBDDDBBYYO.",
            ".OYYDDDDDDDDYYO.",
            "..OOOOOOOOOOOO..",
            "................",
            "................",
        ],
        legend: &[
            ('O', OUT),
            ('Y', [0xff, 0xc8, 0x3d]),
            ('B', [0x9c, 0x5a, 0x2d]),
            ('L', [0xc9, 0x82, 0x4b]),
            ('D', [0x5e, 0x32, 0x19]),
        ],
    },
    // 7. Corazón
    SpriteTemplate {
        id: "corazon",
        label: "Corazón",
        category: TemplateCategory::Items,
        rows: [
            "................",
            "................",
            "..OOOO....OOOO..",
            ".ORRRRO..ORRRRO.",
            "ORLLRRROORRRRRRO",
            "ORLWRRRRRRRRRRRO",
            "ORRRRRRRRRRRRRDO",
            "ORRRRRRRRRRRRRDO",
            ".ORRRRRRRRRRRDO.",
            "..ORRRRRRRRRDO..",
            "...ORRRRRRRDO...",
            "....ORRRRRDO....",
            ".....ORRRDO.....",
            "......ORDO......",
            ".......OO.......",
            "................",
        ],
        legend: &[
            ('O', OUT),
            ('R', [0xff, 0x33, 0x55]),
            ('L', [0xff, 0x8a, 0xa0]),
            ('W', [0xff, 0xff, 0xff]),
            ('D', [0xb5, 0x18, 0x37]),
        ],
    },
    // 8. Estrella
    SpriteTemplate {
        id: "estrella",
        label: "Estrella",
        category: TemplateCategory::Items,
        rows: [
            ".......OO.......",
            "......OYYO......",
            "......OYYO......",
            ".....OYYLYO.....",
            ".OOOOOYLLYOYYYY.",
            "OYYYYYYLLYYYYYYO",
            ".OYYYYYYYYYYYDO.",
            "..OYYYYYYYYYDO..",
            "...OYYYYYYYDO...",
            "...OYYYYYYYDO...",
            "..OYYYYOOYYYDO..",
            "..OYYYOOOOYYDO..",
            ".OYYYOO..OOYYDO.",
            ".OYYOO....OOYDO.",
            "..OO........OO..",
            "................",
        ],
        legend: &[
            ('O', OUT),
            ('Y', [0xff, 0xd8, 0x3d]),
            ('L', [0xff, 0xf7, 0xb2]),
            ('D', [0xd4, 0x8c, 0x15]),
        ],
    },
    // 9. Llave
    SpriteTemplate {
        id: "llave",
        label: "Llave",
        category: TemplateCategory::Items,
        rows: [
            "................",
            "................",
            "................",
            "................",
            "..OOOOO.........",
            ".OYYYYYO........",
            "OYYOOYYYO.......",
            "OYO..OYYOOOOOOOO",
            "OYO..OYYYYLLLLYO",
            "OYYOOYYYYYDDDDYO",
            ".OYYYYYOOOOYOOYO",
            "..OOOOO....O..O.",
            "................",
            "................",
            "................",
            "................",
        ],
        legend: &[
            ('O', OUT),
            ('Y', [0xff, 0xc8, 0x3d]),
            ('L', [0xff, 0xf2, 0xa6]),
            ('D', [0xc4, 0x7d, 0x16]),
        ],
    },
    // 10. Puerta
    SpriteTemplate {
        id: "puerta",
        label: "Puerta",
        category: TemplateCategory::Environment,
        rows: [
            "...OOOOOOOOOO...",
            "..OSSSSSSSSSSO..",
            ".OSOOOOOOOOOOSO.",
            ".OSOBBBLBBBOBSO.",
            ".OSOBBBLBBBOBSO.",
            ".OSOBBBBBBBOBSO.",
            ".OSOOOOOOOOOOSO.",
            ".OSOBBBLBBBOBSO.",
            ".OSOBBBLBYYOBSO.",
            ".OSOBBBLBYYOBSO.",
            ".OSOBBBBBBBOBSO.",
            ".OSOBBBLBBBOBSO.",
            ".OSOBBBLBBBOBSO.",
            ".OSODDDDDDDOBSO.",
            ".OSOOOOOOOOOOSO.",
            ".OOOOOOOOOOOOOO.",
        ],
        legend: &[
            ('O', OUT),
            ('S', [0x78, 0x82, 0x96]),
            ('B', [0x8c, 0x52, 0x30]),
            ('L', [0xb5, 0x72, 0x45]),
            ('D', [0x59, 0x31, 0x1f]),
            ('Y', [0xff, 0xd1, 0x3b]),
        ],
    },
    // 11. Nube
    SpriteTemplate {
        id: "nube",
        label: "Nube",
        category: TemplateCategory::Environment,
        rows: [
            "................",
            "................",
            "................",
            ".....OOOOOO.....",
            "...OOWWWWWWOO...",
            "..OWWWWWWWWWWO..",
            ".OWWWWWWWWWWWOO.",
            "OWWWWWWWWWWWWWWO",
            "OWWWWWWWWWWWWWWO",
            "OWWWWWWWWWWWWWCO",
            "OCCCCCCCCCCCCCCO",
            ".OOOOOOOOOOOOOO.",
            "................",
            "................",
            "................",
            "................",
        ],
        legend: &[
            ('O', [0x4c, 0x67, 0x87]),
            ('W', [0xf5, 0xf9, 0xff]),
            ('C', [0xc2, 0xdc, 0xf5]),
        ],
    },
    // 12. Árbol
    SpriteTemplate {
        id: "arbol",
        label: "Árbol",
        category: TemplateCategory::Environment,
        rows: [
            ".....OOOOOO.....",
            "...OOGGLLGGOO...",
            "..OGGLLGGGGGG...",
            ".OGGGGGGGGGGGO..",
            ".OGGLLGGGGGGDO..",
            "OGGGGGGGGGGGGDO.",
            "OGGGGGGGGGGGGDO.",
            ".OGGGGGGGGGGDO..",
            "..ODDDDDDDDDDO..",
            "...OOOOOOBOOO...",
            "......OBBBO.....",
            "......OBBDO.....",
            "......OBBDO.....",
            ".....OOBBDOO....",
            "....OOBBBBDOO...",
            "....OOOOOOOOO...",
        ],
        legend: &[
            ('O', OUT),
            ('G', [0x2e, 0xa8, 0x52]),
            ('L', [0x7c, 0xe0, 0x6c]),
            ('D', [0x1c, 0x69, 0x38]),
            ('B', [0x8c, 0x52, 0x30]),
        ],
    },
    // 13. Ladrillo
    SpriteTemplate {
        id: "ladrillo",
        label: "Ladrillo",
        category: TemplateCategory::Environment,
        rows: [
            "MMMMMMMMMMMMMMMM",
            "LLLLLLLMLLLLLLLM",
            "RRRRRRRMRRRRRRRM",
            "RRRRRRDMRRRRRRDM",
            "MMMMMMMMMMMMMMMM",
            "LLLMLLLLLLLMLLLM",
            "RRRMRRRRRRRMRRRM",
            "RRDMRRRRRRDMRRDM",
            "MMMMMMMMMMMMMMMM",
            "LLLLLLLMLLLLLLLM",
            "RRRRRRRMRRRRRRRM",
            "RRRRRRDMRRRRRRDM",
            "MMMMMMMMMMMMMMMM",
            "LLLMLLLLLLLMLLLM",
            "RRRMRRRRRRRMRRRM",
            "MMMMMMMMMMMMMMMM",
        ],
        legend: &[
            ('M', [0x2c, 0x26, 0x33]),
            ('R', [0xc2, 0x4b, 0x38]),
            ('L', [0xe8, 0x7b, 0x5f]),
            ('D', [0x8c, 0x2e, 0x26]),
        ],
    },
    // 14. Botón UI
    SpriteTemplate {
        id: "boton_ui",
        label: "Botón UI",
        category: TemplateCategory::Ui,
        rows: [
            "................",
            "................",
            ".OOOOOOOOOOOOOO.",
            "OLLLLLLLLLLLLLLO",
            "OLCCCCCCCCCCCCLO",
            "OLCCCCCCCCCCCCCO",
            "OLCCCCWWWWCCCCCO",
            "OLCCCWWWWWWCCCCO",
            "OLCCCCWWWWCCCCCO",
            "OLCCCCCCCCCCCCCO",
            "OCCCCCCCCCCCCCCO",
            "ODDDDDDDDDDDDDDO",
            "ODDDDDDDDDDDDDDO",
            ".OOOOOOOOOOOOOO.",
            "................",
            "................",
        ],
        legend: &[
            ('O', OUT),
            ('L', [0x9e, 0xf7, 0xff]),
            ('C', [0x29, 0xb8, 0xdb]),
            ('D', [0x16, 0x68, 0x8c]),
            ('W', [0xff, 0xff, 0xff]),
        ],
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn todas_las_plantillas_y_paletas_son_validas() {
        assert_eq!(SPRITE_TEMPLATES.len(), 14);
        for tpl in SPRITE_TEMPLATES {
            let img16 = tpl.render(1);
            assert_eq!((img16.width, img16.height), (16, 16), "plantilla {}", tpl.id);
            assert!(
                !img16.used_colors(8).is_empty(),
                "plantilla {} debe tener píxeles visibles",
                tpl.id
            );
            let img32 = tpl.render(2);
            assert_eq!((img32.width, img32.height), (32, 32));
        }
        for pal in PaletteKind::ALL {
            let colors = pal.colors();
            assert!(colors.len() >= 16, "paleta {:?}", pal);
            assert_eq!(colors[0], TRANSPARENT);
        }
    }
}
