//! Colores, tipografía y paleta del IDE (tema oscuro y claro).

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Color32, FontFamily, FontId, TextStyle};

use crate::highlight::Kind;

static LIGHT: AtomicBool = AtomicBool::new(false);

/// ¿Está activo el tema claro?
pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn pick(dark: Color32, light: Color32) -> Color32 {
    if is_light() { light } else { dark }
}

/// Fondo general (barras de arriba y abajo).
pub fn bg() -> Color32 {
    pick(rgb(0x17, 0x19, 0x26), rgb(0xe4, 0xe7, 0xef))
}
/// Fondo de los paneles.
pub fn panel() -> Color32 {
    pick(rgb(0x1f, 0x22, 0x33), rgb(0xf3, 0xf4, 0xf8))
}
/// Fondo del editor de código y de los lienzos.
pub fn editor() -> Color32 {
    pick(rgb(0x13, 0x15, 0x20), rgb(0xff, 0xff, 0xff))
}
/// Color de acento (pestaña activa, selección).
pub fn accent() -> Color32 {
    pick(rgb(0xff, 0xb0, 0x2e), rgb(0xd9, 0x7a, 0x00))
}
/// Texto secundario.
pub fn dim() -> Color32 {
    pick(rgb(0x7d, 0x83, 0xa3), rgb(0x67, 0x6d, 0x8a))
}
/// Texto normal.
pub fn text() -> Color32 {
    pick(rgb(0xdc, 0xdf, 0xec), rgb(0x1d, 0x20, 0x30))
}
/// Errores.
pub fn error() -> Color32 {
    pick(rgb(0xff, 0x6b, 0x7a), rgb(0xd1, 0x24, 0x3c))
}
/// Avisos.
pub fn warning() -> Color32 {
    pick(rgb(0xff, 0xd1, 0x66), rgb(0xa8, 0x6a, 0x00))
}
/// Mensajes correctos y botón de ejecutar.
pub fn ok() -> Color32 {
    pick(rgb(0x7d, 0xe0, 0x8e), rgb(0x2b, 0xa0, 0x48))
}
/// Color de fondo sobre el que se dibuja un icono de color `_c` (para huecos).
pub fn bg_for(_c: Color32) -> Color32 {
    panel()
}

/// Tamaño de letra del código.
pub const CODE_SIZE: f32 = 15.0;

/// Fuente del código.
pub fn code_font() -> FontId {
    FontId::new(CODE_SIZE, FontFamily::Monospace)
}

/// Color de cada tipo de token del resaltado.
pub fn token_color(kind: Kind) -> Color32 {
    let light = is_light();
    match (kind, light) {
        (Kind::Plain, _) => text(),
        (Kind::Keyword, false) => rgb(0xff, 0x7a, 0xb0),
        (Kind::Keyword, true) => rgb(0xc2, 0x18, 0x5b),
        (Kind::Constant, false) => rgb(0xc7, 0x9b, 0xff),
        (Kind::Constant, true) => rgb(0x7b, 0x3f, 0xd0),
        (Kind::Builtin | Kind::Decorator, false) => rgb(0x7f, 0xd1, 0xff),
        (Kind::Builtin | Kind::Decorator, true) => rgb(0x02, 0x77, 0xbd),
        (Kind::Motor, false) => rgb(0xff, 0xc8, 0x57),
        (Kind::Motor, true) => rgb(0xb3, 0x5f, 0x00),
        (Kind::Definition, false) => rgb(0x82, 0xe0, 0xaa),
        (Kind::Definition, true) => rgb(0x1b, 0x7f, 0x4b),
        (Kind::Number, false) => rgb(0xff, 0x9e, 0x64),
        (Kind::Number, true) => rgb(0xc4, 0x4a, 0x00),
        (Kind::String, false) => rgb(0xb5, 0xe8, 0x7a),
        (Kind::String, true) => rgb(0x4a, 0x7f, 0x12),
        (Kind::Comment, false) => rgb(0x6c, 0x73, 0x93),
        (Kind::Comment, true) => rgb(0x8a, 0x8f, 0xa8),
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

/// Carga las fuentes (una vez).
pub fn install_fonts(ctx: &egui::Context) {
    // Los símbolos (● → ↶ ✔ ...) solo están en la fuente monoespaciada: se
    // usa como último recurso también para el texto normal.
    let mut fonts = egui::FontDefinitions::default();
    if let Some(family) = fonts.families.get_mut(&FontFamily::Proportional) {
        family.push("Hack".to_owned());
    }
    ctx.set_fonts(fonts);
}

/// Aplica el tema (oscuro o claro).
pub fn apply(ctx: &egui::Context, light: bool) {
    LIGHT.store(light, Ordering::Relaxed);
    ctx.set_visuals(if light {
        egui::Visuals::light()
    } else {
        egui::Visuals::dark()
    });
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(19.0, FontFamily::Proportional),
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
        style.spacing.indent = 14.0;
        let v = &mut style.visuals;
        v.panel_fill = panel();
        v.window_fill = panel();
        v.extreme_bg_color = editor();
        v.hyperlink_color = accent();
        v.widgets.noninteractive.bg_fill = panel();
        v.window_corner_radius = egui::CornerRadius::same(8);
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::same(5);
        }
        if light {
            v.faint_bg_color = rgb(0xea, 0xec, 0xf3);
            v.selection.bg_fill = rgb(0xff, 0xd9, 0x9e);
            v.widgets.inactive.weak_bg_fill = rgb(0xe2, 0xe5, 0xee);
            v.widgets.hovered.weak_bg_fill = rgb(0xd5, 0xd9, 0xe6);
            v.widgets.active.weak_bg_fill = rgb(0xc8, 0xcd, 0xdd);
        } else {
            v.faint_bg_color = rgb(0x26, 0x29, 0x3d);
            v.selection.bg_fill = rgb(0x3d, 0x4a, 0x80);
            v.widgets.inactive.weak_bg_fill = rgb(0x2b, 0x2f, 0x45);
            v.widgets.hovered.weak_bg_fill = rgb(0x38, 0x3d, 0x5a);
            v.widgets.active.weak_bg_fill = rgb(0x45, 0x4b, 0x70);
        }
    });
}
