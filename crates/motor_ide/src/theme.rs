//! Colores, tipografía y paleta del IDE.

use egui::{Color32, FontFamily, FontId, TextStyle};

use crate::highlight::Kind;

/// Fondo general.
pub const BG: Color32 = Color32::from_rgb(0x17, 0x19, 0x26);
/// Fondo de los paneles.
pub const PANEL: Color32 = Color32::from_rgb(0x1f, 0x22, 0x33);
/// Fondo del editor de código.
pub const EDITOR: Color32 = Color32::from_rgb(0x13, 0x15, 0x20);
/// Color de acento (pestaña activa, botón de ejecutar).
pub const ACCENT: Color32 = Color32::from_rgb(0xff, 0xb0, 0x2e);
/// Texto secundario.
pub const DIM: Color32 = Color32::from_rgb(0x7d, 0x83, 0xa3);
/// Texto normal.
pub const TEXT: Color32 = Color32::from_rgb(0xdc, 0xdf, 0xec);
/// Errores.
pub const ERROR: Color32 = Color32::from_rgb(0xff, 0x6b, 0x7a);
/// Avisos.
pub const WARNING: Color32 = Color32::from_rgb(0xff, 0xd1, 0x66);
/// Mensajes correctos.
pub const OK: Color32 = Color32::from_rgb(0x7d, 0xe0, 0x8e);

/// Tamaño de letra del código.
pub const CODE_SIZE: f32 = 15.0;

/// Fuente del código.
pub fn code_font() -> FontId {
    FontId::new(CODE_SIZE, FontFamily::Monospace)
}

/// Color de cada tipo de token del resaltado.
pub fn token_color(kind: Kind) -> Color32 {
    match kind {
        Kind::Plain => TEXT,
        Kind::Keyword => Color32::from_rgb(0xff, 0x7a, 0xb0),
        Kind::Constant => Color32::from_rgb(0xc7, 0x9b, 0xff),
        Kind::Builtin => Color32::from_rgb(0x7f, 0xd1, 0xff),
        Kind::Motor => Color32::from_rgb(0xff, 0xc8, 0x57),
        Kind::Definition => Color32::from_rgb(0x82, 0xe0, 0xaa),
        Kind::Number => Color32::from_rgb(0xff, 0x9e, 0x64),
        Kind::String => Color32::from_rgb(0xb5, 0xe8, 0x7a),
        Kind::Comment => Color32::from_rgb(0x6c, 0x73, 0x93),
        Kind::Decorator => Color32::from_rgb(0x7f, 0xd1, 0xff),
    }
}

/// Paleta por defecto del editor de sprites: 32 colores en grupos por tono.
pub const PALETTE: [[u8; 3]; 32] = [
    [0x0b, 0x0b, 0x12],
    [0x24, 0x24, 0x3a],
    [0x45, 0x45, 0x66],
    [0x7a, 0x7a, 0x9e],
    [0xb4, 0xb4, 0xcc],
    [0xf2, 0xf2, 0xf7],
    [0x5a, 0x1a, 0x2b],
    [0xa8, 0x28, 0x3f],
    [0xe8, 0x38, 0x4f],
    [0xff, 0x8a, 0x8a],
    [0x6b, 0x3a, 0x21],
    [0xb8, 0x64, 0x2b],
    [0xff, 0x9a, 0x3c],
    [0xff, 0xd0, 0x8a],
    [0xc9, 0xa2, 0x27],
    [0xff, 0xe1, 0x4d],
    [0x1f, 0x4d, 0x2b],
    [0x2e, 0x8a, 0x3e],
    [0x5c, 0xc1, 0x5a],
    [0xb6, 0xf0, 0x7a],
    [0x15, 0x52, 0x63],
    [0x1f, 0x8a, 0x9e],
    [0x3a, 0xd1, 0xe0],
    [0x1c, 0x2d, 0x6b],
    [0x2f, 0x5f, 0xd0],
    [0x6f, 0xa8, 0xff],
    [0xbf, 0xe3, 0xff],
    [0x3d, 0x1f, 0x5c],
    [0x7a, 0x3d, 0xb8],
    [0xc0, 0x7a, 0xff],
    [0xff, 0x6f, 0xb3],
    [0xff, 0xc1, 0xe0],
];

/// Aplica el estilo del IDE.
pub fn apply(ctx: &egui::Context) {
    // Los símbolos (◆ ● → ↶ ▧ ...) solo están en la fuente monoespaciada: se
    // usa como último recurso también para el texto normal.
    let mut fonts = egui::FontDefinitions::default();
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.push("Hack".to_owned());
    }
    ctx.set_fonts(fonts);
    ctx.set_visuals(egui::Visuals::dark());
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(20.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(15.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(12.5, FontFamily::Proportional),
            ),
            (TextStyle::Monospace, code_font()),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        let v = &mut style.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = EDITOR;
        v.faint_bg_color = Color32::from_rgb(0x26, 0x29, 0x3d);
        v.selection.bg_fill = Color32::from_rgb(0x3d, 0x4a, 0x80);
        v.hyperlink_color = ACCENT;
        v.widgets.noninteractive.bg_fill = PANEL;
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x2b, 0x2f, 0x45);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x38, 0x3d, 0x5a);
        v.widgets.active.weak_bg_fill = Color32::from_rgb(0x45, 0x4b, 0x70);
    });
}
