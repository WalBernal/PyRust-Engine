//! Panel de rendimiento (F3): FPS y cuánto tarda cada parte del cuadro.
//!
//! Lee el informe del profiler ([`motor_core::profile`]) y lo dibuja encima
//! del juego, en la esquina superior derecha.

use motor_core::math::{Vec2, vec2};
use motor_core::profile::Report;
use motor_core::{Color, profile};
use motor_render::{Anchor, DrawList, Space, Text};

/// Presupuesto de un cuadro a 60 FPS, en milisegundos.
const BUDGET_MS: f32 = 1000.0 / 60.0;
/// Profundidad máxima de las zonas que se muestran (0, 1 y 2).
const MAX_DEPTH: u8 = 2;
/// Filas de zonas como mucho (el resto se resume).
const MAX_ROWS: usize = 16;

/// Dibuja el panel con el último informe en una ventana de `window` píxeles.
pub(crate) fn draw_overlay(draw: &mut DrawList, window: (u32, u32)) {
    let report = profile::report();
    let (space, layer) = (draw.space(), draw.layer());
    draw.set_space(Space::Screen);
    draw.set_layer(i32::MAX - 20);
    draw_panel(draw, &report, window);
    draw.set_space(space);
    draw.set_layer(layer);
}

fn draw_panel(draw: &mut DrawList, report: &Report, window: (u32, u32)) {
    let scale = (window.1 as f32 / 720.0).clamp(0.8, 2.0);
    let line = 17.0 * scale;
    let size = 14.0 * scale;
    let width = 360.0 * scale;
    let margin = 10.0 * scale;
    let pad = 10.0 * scale;
    let bar_width = 90.0 * scale;

    let rows: Vec<_> = report
        .zones
        .iter()
        .filter(|z| z.depth <= MAX_DEPTH)
        .take(MAX_ROWS)
        .collect();
    let lines = if report.is_empty() {
        3
    } else {
        4 + rows.len() + usize::from(!report.counters.is_empty())
    };
    let height = pad * 2.0 + line * lines as f32 + 6.0 * scale;
    let left = window.0 as f32 - margin - width;
    let top = margin;
    draw.rect(
        vec2(left + width * 0.5, top + height * 0.5),
        vec2(width, height),
        Color::srgb_u8(12, 14, 22).with_alpha(0.86),
    );

    let white = Color::srgb_u8(236, 239, 244);
    let dim = Color::srgb_u8(150, 158, 176);
    let x = left + pad;
    let mut y = top + pad;
    let text = |draw: &mut DrawList, s: String, at: Vec2, size: f32, color: Color, anchor| {
        draw.text(Text::new(s).at(at).size(size).color(color).anchor(anchor));
    };

    if report.is_empty() {
        text(
            draw,
            "Rendimiento".into(),
            vec2(x, y),
            size * 1.15,
            white,
            Anchor::TopLeft,
        );
        y += line * 1.3;
        text(
            draw,
            "midiendo…".into(),
            vec2(x, y),
            size,
            dim,
            Anchor::TopLeft,
        );
        return;
    }

    // Cabecera: FPS y tiempo del cuadro.
    let fps_color = budget_color(report.frame_ms);
    text(
        draw,
        format!("{:.0} FPS", report.fps),
        vec2(x, y),
        size * 1.35,
        fps_color,
        Anchor::TopLeft,
    );
    text(
        draw,
        format!(
            "{:.2} ms/cuadro · peor {:.1}",
            report.frame_ms, report.frame_max_ms
        ),
        vec2(left + width - pad, y + 3.0 * scale),
        size,
        dim,
        Anchor::TopRight,
    );
    y += line * 1.4;
    let work = report.work_ms();
    let wait = (report.frame_ms - work).max(0.0);
    text(
        draw,
        format!("trabajo {work:.2} ms · espera (pantalla/GPU) {wait:.2} ms"),
        vec2(x, y),
        size,
        dim,
        Anchor::TopLeft,
    );
    y += line * 1.2;

    // Zonas: nombre, barra y milisegundos.
    let bar_left = left + width - pad - bar_width - 52.0 * scale;
    for zone in rows {
        let indent = f32::from(zone.depth) * 12.0 * scale;
        let color = if zone.depth == 0 { white } else { dim };
        let mut name = zone.name.clone();
        if zone.calls >= 1.5 {
            name = format!("{name} ×{:.0}", zone.calls);
        }
        text(
            draw,
            name,
            vec2(x + indent, y),
            size,
            color,
            Anchor::TopLeft,
        );
        let fraction = (zone.avg_ms / BUDGET_MS).clamp(0.0, 1.0);
        let bar_h = 8.0 * scale;
        let bar_y = y + line * 0.45;
        draw.rect(
            vec2(bar_left + bar_width * 0.5, bar_y),
            vec2(bar_width, bar_h),
            Color::srgb_u8(40, 44, 58),
        );
        if fraction > 0.0 {
            let w = (bar_width * fraction).max(1.0);
            draw.rect(
                vec2(bar_left + w * 0.5, bar_y),
                vec2(w, bar_h),
                zone_color(zone.avg_ms),
            );
        }
        text(
            draw,
            format!("{:.2}", zone.avg_ms),
            vec2(left + width - pad, y),
            size,
            color,
            Anchor::TopRight,
        );
        y += line;
    }

    if !report.counters.is_empty() {
        y += 4.0 * scale;
        let counters: Vec<String> = report
            .counters
            .iter()
            .map(|(n, v)| format!("{n} {}", thousands(*v)))
            .collect();
        text(
            draw,
            counters.join(" · "),
            vec2(x, y),
            size * 0.9,
            dim,
            Anchor::TopLeft,
        );
        y += line;
    }
    text(
        draw,
        "F3: ocultar".into(),
        vec2(left + width - pad, y + 2.0 * scale),
        size * 0.85,
        dim,
        Anchor::TopRight,
    );
}

/// Verde si cabe de sobra en el presupuesto, amarillo si va justo, rojo si no cabe.
fn budget_color(frame_ms: f32) -> Color {
    if frame_ms <= BUDGET_MS * 1.05 {
        Color::srgb_u8(110, 220, 130)
    } else if frame_ms <= BUDGET_MS * 2.0 {
        Color::srgb_u8(250, 200, 90)
    } else {
        Color::srgb_u8(255, 110, 110)
    }
}

fn zone_color(ms: f32) -> Color {
    if ms <= BUDGET_MS * 0.25 {
        Color::srgb_u8(110, 200, 255)
    } else if ms <= BUDGET_MS * 0.6 {
        Color::srgb_u8(250, 200, 90)
    } else {
        Color::srgb_u8(255, 110, 110)
    }
}

/// 12345 → "12 345".
fn thousands(v: u64) -> String {
    let digits = v.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{2009}');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use motor_core::profile::ZoneReport;

    #[test]
    fn separa_los_miles() {
        assert_eq!(thousands(7), "7");
        assert_eq!(thousands(12_345), "12\u{2009}345");
        assert_eq!(thousands(1_000_000), "1\u{2009}000\u{2009}000");
    }

    #[test]
    fn el_panel_dibuja_cada_zona() {
        let report = Report {
            frames: 30,
            fps: 60.0,
            frame_ms: 16.6,
            frame_max_ms: 18.0,
            zones: vec![
                ZoneReport {
                    name: "lógica".into(),
                    depth: 0,
                    avg_ms: 2.0,
                    max_ms: 3.0,
                    calls: 1.0,
                },
                ZoneReport {
                    name: "Enemigo".into(),
                    depth: 1,
                    avg_ms: 1.5,
                    max_ms: 2.0,
                    calls: 40.0,
                },
            ],
            counters: vec![("entidades".into(), 41)],
        };
        let mut draw = DrawList::default();
        draw_panel(&mut draw, &report, (1280, 720));
        let empty = {
            let mut d = DrawList::default();
            draw_panel(&mut d, &Report::default(), (1280, 720));
            d.len()
        };
        assert!(draw.len() > empty + 6, "{} órdenes", draw.len());
    }
}
