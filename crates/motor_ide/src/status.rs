//! Mensaje de estado de la barra inferior y notificaciones flotantes (*toasts*)
//! con entrada y salida animadas estilo videojuego.

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Id, LayerId, Order, Rect, Stroke, pos2, vec2,
};

use crate::icons::{self, Icon};
use crate::theme;

/// Estilo visual de un toast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    /// Acción completada correctamente.
    Ok,
    /// Recarga en caliente o acción instantánea.
    Live,
    /// Error que requiere atención.
    Error,
}

#[derive(Debug, Clone)]
struct Toast {
    text: String,
    kind: ToastKind,
    at: Instant,
}

/// El último mensaje para el usuario y la cola de toasts animados.
#[derive(Debug, Default)]
pub struct Status {
    message: Option<(String, bool, Instant)>,
    toasts: Vec<Toast>,
}

impl Status {
    /// Mensaje normal.
    pub fn ok(&mut self, text: impl Into<String>) {
        let s = text.into();
        let now = Instant::now();
        self.message = Some((s.clone(), false, now));
        self.push_toast(s, ToastKind::Ok, now);
    }

    /// Mensaje de evento en vivo (ej. recarga en caliente o reto completado).
    pub fn live(&mut self, text: impl Into<String>) {
        let s = text.into();
        let now = Instant::now();
        self.message = Some((s.clone(), false, now));
        self.push_toast(s, ToastKind::Live, now);
    }

    /// Mensaje de error.
    pub fn error(&mut self, text: impl Into<String>) {
        let s = text.into();
        let now = Instant::now();
        self.message = Some((s.clone(), true, now));
        self.push_toast(s, ToastKind::Error, now);
    }

    /// Aplica un resultado: el texto de `Ok` o el error.
    pub fn report(&mut self, result: Result<String, String>) {
        match result {
            Ok(t) => self.ok(t),
            Err(e) => self.error(e),
        }
    }

    /// El mensaje si es reciente (8 s; los errores, 20 s): (texto, ¿es error?).
    pub fn current(&self) -> Option<(&str, bool)> {
        let (text, error, at) = self.message.as_ref()?;
        let ttl = Duration::from_secs(if *error { 20 } else { 8 });
        (at.elapsed() < ttl).then_some((text.as_str(), *error))
    }

    fn push_toast(&mut self, text: String, kind: ToastKind, at: Instant) {
        self.toasts.retain(|t| t.text != text);
        self.toasts.push(Toast { text, kind, at });
        if self.toasts.len() > 3 {
            self.toasts.remove(0);
        }
    }

    /// Dibuja las notificaciones flotantes animadas en la esquina inferior derecha.
    pub fn paint_toasts(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        self.toasts.retain(|t| {
            let ttl = match t.kind {
                ToastKind::Error => Duration::from_secs_f32(5.5),
                ToastKind::Ok | ToastKind::Live => Duration::from_secs_f32(3.4),
            };
            now.saturating_duration_since(t.at) < ttl
        });
        if self.toasts.is_empty() {
            return;
        }
        let screen = ctx.content_rect();
        let layer = LayerId::new(Order::Foreground, Id::unique("toasts_hud"));
        let painter = ctx.layer_painter(layer);
        let font = FontId::proportional(13.5);
        let mut y = screen.bottom() - 42.0;
        let mut animating = false;

        for toast in self.toasts.iter().rev() {
            let age = now.saturating_duration_since(toast.at).as_secs_f32();
            let ttl = match toast.kind {
                ToastKind::Error => 5.5_f32,
                ToastKind::Ok | ToastKind::Live => 3.4_f32,
            };
            let fade_in = (age / 0.18).clamp(0.0, 1.0);
            let fade_out = ((ttl - age) / 0.35).clamp(0.0, 1.0);
            let alpha = fade_in * fade_out;
            if fade_in < 1.0 || fade_out < 1.0 {
                animating = true;
            }
            // Deslizamiento suave al entrar (ease-out cúbico).
            let ease = 1.0 - (1.0 - fade_in).powi(3);
            let slide_x = (1.0 - ease) * 28.0;

            let (icon, accent) = match toast.kind {
                ToastKind::Ok => (Icon::Check, theme::ok()),
                ToastKind::Live => (Icon::Bolt, theme::cyan()),
                ToastKind::Error => (Icon::Error, theme::error()),
            };
            let max_w = (screen.width() * 0.42).clamp(240.0, 440.0);
            let galley =
                painter.layout(toast.text.clone(), font.clone(), theme::text(), max_w - 44.0);
            let size = vec2(galley.size().x + 44.0, (galley.size().y + 16.0).max(34.0));
            let rect = Rect::from_min_size(
                pos2(screen.right() - size.x - 16.0 + slide_x, y - size.y),
                size,
            );

            let bg = theme::surface().gamma_multiply(0.96 * alpha);
            let border = accent.gamma_multiply(0.75 * alpha);
            let fg = theme::text().gamma_multiply(alpha);
            let icon_color = accent.gamma_multiply(alpha);

            // Sombra sutil.
            painter.rect_filled(
                rect.translate(vec2(0.0, 3.0)),
                CornerRadius::same(8),
                Color32::from_black_alpha((90.0 * alpha) as u8),
            );
            painter.rect_filled(rect, CornerRadius::same(8), bg);
            // Barra de acento izquierda.
            let stripe = Rect::from_min_size(rect.min, vec2(4.0, rect.height()));
            painter.rect_filled(
                stripe,
                CornerRadius {
                    nw: 8,
                    sw: 8,
                    ne: 0,
                    se: 0,
                },
                icon_color,
            );
            painter.rect_stroke(
                rect,
                CornerRadius::same(8),
                Stroke::new(1.0, border),
                egui::StrokeKind::Inside,
            );
            let icon_rect = Rect::from_center_size(
                pos2(rect.left() + 20.0, rect.center().y),
                vec2(16.0, 16.0),
            );
            icons::paint(&painter, icon_rect, icon, icon_color);
            painter.galley(
                pos2(rect.left() + 34.0, rect.center().y - galley.size().y / 2.0),
                galley,
                fg,
            );
            // Barra de tiempo restante estilo HUD de videojuego.
            let rem = (1.0 - age / ttl).clamp(0.0, 1.0);
            if rem > 0.01 {
                let bar_l = rect.left() + 8.0;
                let bar_r = bar_l + (rect.width() - 16.0) * rem;
                painter.hline(
                    bar_l..=bar_r,
                    rect.bottom() - 2.5,
                    Stroke::new(2.0, accent.gamma_multiply(0.65 * alpha)),
                );
                animating = true;
            }
            y -= size.y + 8.0;
        }
        if animating {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }
}
