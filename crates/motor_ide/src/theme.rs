//! Colores, tipografía y paleta del IDE (tema oscuro y claro).

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use egui::{Color32, FontFamily, FontId, TextStyle};

use crate::highlight::Kind;

static LIGHT: AtomicBool = AtomicBool::new(false);
static CODE_SIZE_BITS: AtomicU32 = AtomicU32::new(CODE_SIZE.to_bits());

/// ¿Está activo el tema claro?
pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

/// Tamaño actual de la fuente del editor de código (ajustable con `Ctrl+` / `Ctrl-`).
pub fn code_size() -> f32 {
    f32::from_bits(CODE_SIZE_BITS.load(Ordering::Relaxed)).clamp(10.0, 28.0)
}

/// Cambia el tamaño de fuente del editor de código.
pub fn set_code_size(size: f32) -> f32 {
    let clamped = size.clamp(10.0, 28.0);
    CODE_SIZE_BITS.store(clamped.to_bits(), Ordering::Relaxed);
    clamped
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn pick(dark: Color32, light: Color32) -> Color32 {
    if is_light() { light } else { dark }
}

/// Fondo vacío exterior (separación entre decks modulares HUD).
pub fn bg() -> Color32 {
    pick(rgb(0x09, 0x0c, 0x14), rgb(0xdc, 0xe2, 0xef))
}
/// Fondo de los paneles / decks HUD flotantes.
pub fn panel() -> Color32 {
    pick(rgb(0x11, 0x16, 0x25), rgb(0xf6, 0xf8, 0xfd))
}
/// Superficie elevada (cápsulas, riel de modos, tarjetas activas).
pub fn surface() -> Color32 {
    pick(rgb(0x1a, 0x22, 0x36), rgb(0xe7, 0xec, 0xf7))
}
/// Borde nítido de tarjetas y cápsulas HUD.
pub fn border() -> Color32 {
    pick(rgb(0x28, 0x35, 0x54), rgb(0xc4, 0xce, 0xe2))
}
/// Fondo del editor de código y del lienzo interior.
pub fn editor() -> Color32 {
    pick(rgb(0x0c, 0x10, 0x1b), rgb(0xff, 0xff, 0xff))
}
/// Color de acento principal estilo HUD de estudio (cian luminoso).
pub fn accent() -> Color32 {
    pick(rgb(0x38, 0xe6, 0xff), rgb(0x00, 0x7a, 0xcc))
}
/// Acento secundario cian eléctrico (gizmos, datos en vivo y recarga).
pub fn cyan() -> Color32 {
    pick(rgb(0x38, 0xe6, 0xff), rgb(0x00, 0x86, 0x99))
}
/// Acento cálido ámbar (sensores, alertas y resaltados).
pub fn amber() -> Color32 {
    pick(rgb(0xff, 0xb8, 0x4d), rgb(0xc9, 0x72, 0x00))
}
/// Acento violeta (prefabs, objetos interactivos).
pub fn violet() -> Color32 {
    pick(rgb(0xa8, 0x75, 0xff), rgb(0x6e, 0x3a, 0xc9))
}
/// Texto secundario.
pub fn dim() -> Color32 {
    pick(rgb(0x7c, 0x8a, 0xb0), rgb(0x5c, 0x67, 0x84))
}
/// Texto normal.
pub fn text() -> Color32 {
    pick(rgb(0xe8, 0xee, 0xfc), rgb(0x16, 0x1b, 0x2b))
}
/// Errores y botón Detener.
pub fn error() -> Color32 {
    pick(rgb(0xff, 0x54, 0x78), rgb(0xd1, 0x24, 0x3c))
}
/// Avisos y archivos sin guardar.
pub fn warning() -> Color32 {
    pick(rgb(0xff, 0xc9, 0x52), rgb(0xa8, 0x6a, 0x00))
}
/// Mensajes correctos y botón Arcade de Ejecutar.
pub fn ok() -> Color32 {
    pick(rgb(0x22, 0xe5, 0x8b), rgb(0x1f, 0x9d, 0x55))
}
/// Color de fondo sobre el que se dibuja un icono de color `_c` (para huecos).
pub fn bg_for(_c: Color32) -> Color32 {
    panel()
}

/// Marco modular flotante estilo HUD para paneles laterales y centrales.
pub fn hud_deck_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(panel())
        .stroke(egui::Stroke::new(1.0, border()))
        .corner_radius(egui::CornerRadius::same(10))
        .outer_margin(egui::Margin::same(5))
        .inner_margin(egui::Margin::same(8))
}

/// Cápsula redondeada para agrupar herramientas o controles en el HUD.
pub fn pill_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(surface())
        .stroke(egui::Stroke::new(1.0, border()))
        .corner_radius(egui::CornerRadius::same(10))
        .inner_margin(egui::Margin::symmetric(6, 3))
}

/// Tamaño de letra del código por defecto.
pub const CODE_SIZE: f32 = 15.0;

/// Fuente del código.
pub fn code_font() -> FontId {
    FontId::new(code_size(), FontFamily::Monospace)
}

/// Color de cada tipo de token del resaltado.
pub fn token_color(kind: Kind) -> Color32 {
    let light = is_light();
    match (kind, light) {
        (Kind::Plain, _) => text(),
        (Kind::Keyword, false) => rgb(0xff, 0x75, 0xb5),
        (Kind::Keyword, true) => rgb(0xc2, 0x18, 0x5b),
        (Kind::Constant, false) => rgb(0xc4, 0x94, 0xff),
        (Kind::Constant, true) => rgb(0x7b, 0x3f, 0xd0),
        (Kind::Builtin | Kind::Decorator, false) => rgb(0x63, 0xd8, 0xff),
        (Kind::Builtin | Kind::Decorator, true) => rgb(0x02, 0x77, 0xbd),
        (Kind::Motor, false) => rgb(0xff, 0xc8, 0x57),
        (Kind::Motor, true) => rgb(0xb3, 0x5f, 0x00),
        (Kind::Definition, false) => rgb(0x52, 0xe8, 0xa2),
        (Kind::Definition, true) => rgb(0x1b, 0x7f, 0x4b),
        (Kind::Number, false) => rgb(0xff, 0x9e, 0x64),
        (Kind::Number, true) => rgb(0xc4, 0x4a, 0x00),
        (Kind::String, false) => rgb(0xb5, 0xe8, 0x7a),
        (Kind::String, true) => rgb(0x4a, 0x7f, 0x12),
        (Kind::Comment, false) => rgb(0x66, 0x73, 0x99),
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
            (TextStyle::Body, FontId::new(14.5, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
            (TextStyle::Monospace, code_font()),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.indent = 14.0;
        let v = &mut style.visuals;
        v.panel_fill = bg();
        v.window_fill = panel();
        v.window_stroke = egui::Stroke::new(1.0, border());
        v.extreme_bg_color = editor();
        v.hyperlink_color = accent();
        v.widgets.noninteractive.bg_fill = panel();
        v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, border());
        v.window_corner_radius = egui::CornerRadius::same(12);
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = egui::CornerRadius::same(7);
        }
        if light {
            v.faint_bg_color = rgb(0xe9, 0xee, 0xf8);
            v.selection.bg_fill = rgb(0xb8, 0xe4, 0xff);
            v.selection.stroke = egui::Stroke::new(1.0, accent());
            v.widgets.inactive.weak_bg_fill = rgb(0xe3, 0xe8, 0xf5);
            v.widgets.hovered.weak_bg_fill = rgb(0xd3, 0xdc, 0xee);
            v.widgets.active.weak_bg_fill = rgb(0xc2, 0xcf, 0xe8);
        } else {
            v.faint_bg_color = rgb(0x16, 0x1d, 0x30);
            v.selection.bg_fill = rgb(0x1e, 0x45, 0x6b);
            v.selection.stroke = egui::Stroke::new(1.0, accent());
            v.widgets.inactive.weak_bg_fill = rgb(0x1d, 0x26, 0x3d);
            v.widgets.hovered.weak_bg_fill = rgb(0x28, 0x35, 0x54);
            v.widgets.active.weak_bg_fill = rgb(0x32, 0x44, 0x6b);
        }
    });
}
