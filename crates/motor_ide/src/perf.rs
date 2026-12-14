//! Panel «Rendimiento»: lo que el juego en marcha cuenta de sí mismo.
//!
//! Con el panel abierto, el IDE le pide al juego `perfil` y el juego escribe
//! cada medio segundo una línea `@motor-perfil {json}` con su FPS y el tiempo
//! de cada parte del cuadro. Esas líneas no van a la consola: se guardan aquí.

use std::collections::VecDeque;

use egui::{Align2, Color32, FontId, RichText, Sense, Stroke, Ui, vec2};
use serde_json::Value;

use crate::theme;

/// Prefijo de las líneas de rendimiento del juego (`motor_runtime::PROFILE_LINE_PREFIX`).
pub const PREFIX: &str = "@motor-perfil ";

/// Muestras que se guardan para la gráfica (un minuto, a dos por segundo).
const HISTORY: usize = 120;
/// Presupuesto de un cuadro a 60 FPS (ms).
const BUDGET_MS: f32 = 1000.0 / 60.0;

/// Una parte del cuadro.
#[derive(Debug, Clone, PartialEq)]
pub struct Zone {
    /// Nombre («física», o la clase de un script).
    pub name: String,
    /// Nivel de anidación (0 = parte principal).
    pub depth: usize,
    /// Milisegundos por cuadro, de media.
    pub avg_ms: f32,
    /// En el peor cuadro.
    pub max_ms: f32,
    /// Veces por cuadro.
    pub calls: f32,
}

/// Un informe del juego (medio segundo).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sample {
    /// Cuadros por segundo.
    pub fps: f32,
    /// Milisegundos por cuadro (media).
    pub frame_ms: f32,
    /// El peor cuadro.
    pub worst_ms: f32,
    /// Tiempo de trabajo del motor (lo demás es esperar a la pantalla).
    pub work_ms: f32,
    /// Partes del cuadro, en orden de árbol.
    pub zones: Vec<Zone>,
    /// Contadores («entidades», «cuadriláteros»...).
    pub counters: Vec<(String, u64)>,
}

impl Sample {
    /// Lee una línea `@motor-perfil {json}`. `None` si no lo es.
    pub fn parse(line: &str) -> Option<Self> {
        let json: Value = serde_json::from_str(line.strip_prefix(PREFIX)?).ok()?;
        let num = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0) as f32;
        let zones = json
            .get("zonas")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|z| Zone {
                name: z
                    .get("nombre")
                    .and_then(Value::as_str)
                    .unwrap_or("?")
                    .to_owned(),
                depth: z.get("nivel").and_then(Value::as_u64).unwrap_or(0) as usize,
                avg_ms: num(z, "media_ms"),
                max_ms: num(z, "peor_ms"),
                calls: num(z, "veces"),
            })
            .collect();
        let counters = json
            .get("contadores")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0)))
                    .collect()
            })
            .unwrap_or_default();
        Some(Self {
            fps: num(&json, "fps"),
            frame_ms: num(&json, "cuadro_ms"),
            worst_ms: num(&json, "peor_cuadro_ms"),
            work_ms: num(&json, "trabajo_ms"),
            zones,
            counters,
        })
    }
}

/// Lo recibido desde que empezó el juego.
#[derive(Debug, Clone, Default)]
pub struct Perf {
    /// El último informe.
    pub last: Option<Sample>,
    /// (ms por cuadro, ms de trabajo) de los últimos informes.
    pub history: VecDeque<(f32, f32)>,
}

impl Perf {
    /// Añade un informe.
    pub fn push(&mut self, sample: Sample) {
        if self.history.len() >= HISTORY {
            self.history.pop_front();
        }
        self.history.push_back((sample.frame_ms, sample.work_ms));
        self.last = Some(sample);
    }
}

/// Color según cuánto del presupuesto de 60 FPS se usa.
fn load_color(ms: f32) -> Color32 {
    if ms <= BUDGET_MS * 0.6 {
        theme::ok()
    } else if ms <= BUDGET_MS {
        theme::warning()
    } else {
        theme::error()
    }
}

/// Separa los miles: 50000 → «50 000».
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('\u{202f}');
        }
        out.push(c);
    }
    out
}

/// Dibuja el panel.
pub fn show(ui: &mut Ui, perf: &Perf, running: bool) {
    let Some(sample) = &perf.last else {
        ui.add_space(8.0);
        ui.label(
            RichText::new(if running {
                "Esperando el primer informe del juego…"
            } else {
                "Ejecuta el juego (F5) para ver cuánto tarda cada parte: lógica, física, cada script y el dibujo."
            })
            .color(theme::dim()),
        );
        return;
    };
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!("{:.0} FPS", sample.fps))
                .size(22.0)
                .strong()
                .color(load_color(sample.work_ms)),
        );
        ui.vertical(|ui| {
            ui.label(
                RichText::new(format!(
                    "{:.2} ms por cuadro · peor {:.2} ms",
                    sample.frame_ms, sample.worst_ms
                ))
                .small(),
            );
            ui.label(
                RichText::new(format!(
                    "trabajo {:.2} ms ({:.0} % de {BUDGET_MS:.1} ms)",
                    sample.work_ms,
                    sample.work_ms / BUDGET_MS * 100.0
                ))
                .small()
                .color(theme::dim()),
            );
        });
    });
    graph(ui, &perf.history);
    ui.add_space(6.0);

    // Partes del cuadro, con una barra proporcional al tiempo.
    let total = sample.work_ms.max(0.001);
    let row_h = 18.0;
    for zone in sample.zones.iter().filter(|z| z.depth <= 3) {
        let (rect, response) =
            ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
        let painter = ui.painter_at(rect);
        let indent = 12.0 * zone.depth as f32;
        let bar_w = (rect.width() - indent) * (zone.avg_ms / total).clamp(0.0, 1.0);
        painter.rect_filled(
            egui::Rect::from_min_size(rect.min + vec2(indent, 2.0), vec2(bar_w, row_h - 4.0)),
            2.0,
            theme::accent().gamma_multiply(0.35),
        );
        let font = FontId::proportional(12.5);
        let name = if zone.calls >= 1.5 {
            format!("{} ×{:.0}", zone.name, zone.calls)
        } else {
            zone.name.clone()
        };
        painter.text(
            rect.left_center() + vec2(indent + 4.0, 0.0),
            Align2::LEFT_CENTER,
            name,
            font.clone(),
            if zone.depth == 0 {
                theme::text()
            } else {
                theme::text().gamma_multiply(0.85)
            },
        );
        painter.text(
            rect.right_center() - vec2(4.0, 0.0),
            Align2::RIGHT_CENTER,
            format!("{:.3} ms", zone.avg_ms),
            FontId::monospace(12.0),
            theme::dim(),
        );
        response.on_hover_text(format!(
            "{}: {:.3} ms de media, {:.3} ms en el peor cuadro, {:.1} veces por cuadro",
            zone.name, zone.avg_ms, zone.max_ms, zone.calls
        ));
    }
    if !sample.counters.is_empty() {
        ui.add_space(6.0);
        for (name, value) in &sample.counters {
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).small().color(theme::dim()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(thousands(*value)).small().monospace());
                });
            });
        }
    }
    ui.add_space(6.0);
    ui.label(
        RichText::new(
            "En la ventana del juego, F3 muestra lo mismo encima. Para comparar con calma: motor run --perfil.",
        )
        .small()
        .color(theme::dim()),
    );
}

/// Gráfica de los últimos informes: ms por cuadro (línea) y de trabajo (relleno).
fn graph(ui: &mut Ui, history: &VecDeque<(f32, f32)>) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, theme::editor());
    let max = history
        .iter()
        .map(|&(f, w)| f.max(w))
        .fold(BUDGET_MS * 1.25, f32::max);
    let y = |ms: f32| rect.bottom() - (ms / max).clamp(0.0, 1.0) * (rect.height() - 4.0);
    let budget = y(BUDGET_MS);
    painter.hline(
        rect.x_range(),
        budget,
        Stroke::new(1.0, theme::dim().gamma_multiply(0.5)),
    );
    painter.text(
        egui::pos2(rect.left() + 4.0, budget - 1.0),
        Align2::LEFT_BOTTOM,
        "60 FPS",
        FontId::proportional(10.0),
        theme::dim(),
    );
    if history.len() < 2 {
        return;
    }
    let step = rect.width() / (HISTORY - 1) as f32;
    let x0 = rect.right() - step * (history.len() - 1) as f32;
    for (i, &(_, work)) in history.iter().enumerate() {
        let x = x0 + step * i as f32;
        painter.line_segment(
            [egui::pos2(x, rect.bottom()), egui::pos2(x, y(work))],
            Stroke::new(step.max(1.0), load_color(work).gamma_multiply(0.45)),
        );
    }
    let points: Vec<egui::Pos2> = history
        .iter()
        .enumerate()
        .map(|(i, &(frame, _))| egui::pos2(x0 + step * i as f32, y(frame)))
        .collect();
    painter.add(egui::Shape::line(points, Stroke::new(1.5, theme::accent())));
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = r#"@motor-perfil {"cuadros":30,"fps":60.0,"cuadro_ms":16.6,"peor_cuadro_ms":18.0,"trabajo_ms":1.5,"zonas":[{"nombre":"lógica","nivel":0,"media_ms":1.0,"peor_ms":2.0,"veces":1.0},{"nombre":"Jugador","nivel":2,"media_ms":0.25,"peor_ms":0.5,"veces":1.0}],"contadores":{"entidades":12}}"#;

    #[test]
    fn lee_el_informe_del_juego() {
        let s = Sample::parse(LINE).unwrap();
        assert_eq!(s.fps, 60.0);
        assert_eq!(s.work_ms, 1.5);
        assert_eq!(s.zones.len(), 2);
        assert_eq!(s.zones[1].name, "Jugador");
        assert_eq!(s.zones[1].depth, 2);
        assert_eq!(s.counters, vec![("entidades".to_owned(), 12)]);
        assert!(Sample::parse("hola").is_none());
        assert!(Sample::parse("@motor-perfil {roto").is_none());
    }

    #[test]
    fn la_historia_guarda_un_minuto() {
        let mut perf = Perf::default();
        let s = Sample::parse(LINE).unwrap();
        for _ in 0..HISTORY + 10 {
            perf.push(s.clone());
        }
        assert_eq!(perf.history.len(), HISTORY);
        assert_eq!(perf.last, Some(s));
        assert_eq!(thousands(50_000), "50\u{202f}000");
        assert_eq!(thousands(999), "999");
    }
}
