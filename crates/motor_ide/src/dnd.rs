//! Carga útil compartida para arrastrar y soltar (*Drag & Drop*) dentro del IDE.
//!
//! Permite arrastrar prefabs, imágenes, scripts y sonidos desde el árbol del
//! proyecto o la paleta de objetos directamente hacia el lienzo del mapa o al
//! editor de código.

use eframe::egui::{self, Color32, CornerRadius, FontId, Id, LayerId, Order, RichText, Stroke, vec2};

use crate::icons::{self, Icon};
use crate::theme;

/// Elemento arrastrado dentro del IDE.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DragPayload {
    /// Un prefab por nombre (`"moneda"`, `"heroe"`).
    Prefab(String),
    /// Una imagen por ruta relativa (`"imagenes/heroe.png"`).
    Image(String),
    /// Un script Python (`"scripts/jugador.py"`).
    Script(String),
    /// Un sonido (`"sonidos/moneda.wav"`).
    Sound(String),
}

impl DragPayload {
    /// Icono, color y texto corto para el fantasma que sigue al cursor.
    pub fn visual(&self) -> (Icon, Color32, String) {
        match self {
            Self::Prefab(p) => (
                Icon::Prefab,
                Color32::from_rgb(0xc0, 0x7a, 0xff),
                format!("Prefab: {p}"),
            ),
            Self::Image(rel) => (
                Icon::Image,
                Color32::from_rgb(0xff, 0x8a, 0xc8),
                rel.rsplit('/').next().unwrap_or(rel).to_owned(),
            ),
            Self::Script(rel) => (
                Icon::Script,
                Color32::from_rgb(0x6f, 0xa8, 0xff),
                rel.rsplit('/').next().unwrap_or(rel).to_owned(),
            ),
            Self::Sound(rel) => (
                Icon::Sound,
                Color32::from_rgb(0x3a, 0xd1, 0xe0),
                rel.rsplit('/').next().unwrap_or(rel).to_owned(),
            ),
        }
    }
}

/// Dibuja una píldora flotante siguiendo al ratón mientras se arrastra un elemento.
pub fn paint_drag_pill(ctx: &egui::Context, payload: &DragPayload) {
    let Some(pos) = ctx.pointer_interact_pos() else {
        return;
    };
    let (icon, color, label) = payload.visual();
    let layer = LayerId::new(Order::Tooltip, Id::unique("dnd_pill"));
    let painter = ctx.layer_painter(layer);
    let font = FontId::proportional(13.0);
    let galley = painter.layout_no_wrap(label, font, theme::text());
    let size = vec2(galley.size().x + 36.0, 28.0);
    let rect = egui::Rect::from_min_size(pos + vec2(14.0, 14.0), size);
    painter.rect_filled(rect, CornerRadius::same(7), theme::panel().gamma_multiply(0.95));
    painter.rect_stroke(
        rect,
        CornerRadius::same(7),
        Stroke::new(1.5, color),
        egui::StrokeKind::Inside,
    );
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 15.0, rect.center().y),
        vec2(15.0, 15.0),
    );
    icons::paint(&painter, icon_rect, icon, color);
    painter.galley(
        egui::pos2(rect.left() + 28.0, rect.center().y - galley.size().y / 2.0),
        galley,
        theme::text(),
    );
    let _ = RichText::new("");
}
