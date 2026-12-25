//! Inspector en vivo: muestra en tiempo real las entidades del juego en marcha
//! y los valores actuales de sus variables Python (`self.vidas`, `self.estado`...).
//!
//! Cuando el panel está abierto, el IDE manda `inspeccionar` al juego y este
//! envía líneas `@motor-estado {json}` que no ensucian la consola.

use std::collections::HashMap;

use eframe::egui::{self, RichText, ScrollArea};
use serde_json::{Map, Value};

use crate::theme;

/// Prefijo de las líneas de inspección en vivo del juego.
pub const PREFIX: &str = "@motor-estado ";

/// Fotografía en vivo de una entidad.
#[derive(Debug, Clone, PartialEq)]
pub struct LiveEntity {
    /// Identificador único en la escena en marcha.
    pub id: u64,
    /// Nombre (`"jugador"`, `"juego"`...).
    pub name: Option<String>,
    /// Etiquetas.
    pub tags: Vec<String>,
    /// Posición en el mundo `[x, y]`.
    pub position: [f32; 2],
    /// Rotación en grados.
    pub rotation: f32,
    /// Clase del script (`heroe.Heroe`), si tiene.
    pub script: Option<String>,
    /// Campos públicos actuales del script.
    pub fields: Map<String, Value>,
}

/// Estado recibido del juego en marcha.
#[derive(Debug, Clone, Default)]
pub struct LiveState {
    /// Última lista de entidades.
    pub entities: Vec<LiveEntity>,
    /// Valores previos por `(id, campo)` para resaltar lo que acaba de cambiar.
    prev_fields: HashMap<(u64, String), String>,
    /// Campos que cambiaron en la última muestra.
    changed: HashMap<(u64, String), u8>,
}

impl LiveState {
    /// Interpreta una línea `@motor-estado {json}`.
    pub fn parse_and_update(&mut self, line: &str) -> bool {
        let Some(rest) = line.strip_prefix(PREFIX) else {
            return false;
        };
        let Ok(Value::Array(items)) = serde_json::from_str::<Value>(rest) else {
            return false;
        };
        // Envejecer los resaltados anteriores.
        self.changed.retain(|_, ttl| {
            *ttl = ttl.saturating_sub(1);
            *ttl > 0
        });
        let mut next = Vec::with_capacity(items.len());
        for v in items {
            let id = v.get("id").and_then(Value::as_u64).unwrap_or(0);
            let name = v.get("nombre").and_then(Value::as_str).map(str::to_owned);
            let tags = v
                .get("etiquetas")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let pos = v
                .get("posicion")
                .and_then(Value::as_array)
                .and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32]))
                .unwrap_or([0.0, 0.0]);
            let rotation = v.get("rotacion").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let script = v.get("script").and_then(Value::as_str).map(str::to_owned);
            let fields = v
                .get("campos")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            for (k, val) in &fields {
                let s = format_value(val);
                let key = (id, k.clone());
                if let Some(old) = self.prev_fields.get(&key)
                    && old != &s
                {
                    self.changed.insert(key.clone(), 4);
                }
                self.prev_fields.insert(key, s);
            }
            next.push(LiveEntity {
                id,
                name,
                tags,
                position: pos,
                rotation,
                script,
                fields,
            });
        }
        self.entities = next;
        true
    }

    /// Limpia el estado al iniciar o detener el juego.
    pub fn clear(&mut self) {
        self.entities.clear();
        self.prev_fields.clear();
        self.changed.clear();
    }

    fn is_changed(&self, id: u64, field: &str) -> bool {
        self.changed.contains_key(&(id, field.to_owned()))
    }
}

/// Dibuja el panel «Inspector en vivo». Devuelve un nombre de script si el
/// alumno hace clic en abrir su código.
pub fn show(
    ui: &mut egui::Ui,
    state: &LiveState,
    running: bool,
    filter: &mut String,
) -> Option<String> {
    let mut open_script = None;
    if !running {
        ui.add_space(8.0);
        ui.label(
            RichText::new(
                "Ejecuta el juego (F5) para observar entidades, posiciones y variables de tus scripts Python en tiempo real.\n\nTruco: pulsa Pausa (F6) y Paso (F10) para depurar cuadro a cuadro.",
            )
            .color(theme::dim()),
        );
        return None;
    }
    if state.entities.is_empty() {
        ui.add_space(8.0);
        ui.label(RichText::new("Esperando datos del juego en marcha…").color(theme::dim()));
        return None;
    }
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(filter)
                .hint_text("Filtrar por nombre, tag o script…")
                .desired_width(f32::INFINITY),
        );
    });
    ui.label(
        RichText::new(format!("{} entidad(es) activas", state.entities.len()))
            .small()
            .color(theme::dim()),
    );
    ui.add_space(4.0);
    let q = filter.trim().to_lowercase();

    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for e in &state.entities {
                let title = e
                    .name
                    .clone()
                    .or_else(|| {
                        e.script
                            .as_deref()
                            .map(|s| s.rsplit('.').next().unwrap_or(s).to_owned())
                    })
                    .unwrap_or_else(|| format!("Entidad #{}", e.id));
                if !q.is_empty() {
                    let hit = title.to_lowercase().contains(&q)
                        || e.tags.iter().any(|t| t.to_lowercase().contains(&q))
                        || e.script
                            .as_deref()
                            .is_some_and(|s| s.to_lowercase().contains(&q));
                    if !hit {
                        continue;
                    }
                }
                egui::Frame::new()
                    .fill(theme::editor())
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::same(8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&title).strong());
                            if let Some(script) = &e.script
                                && ui
                                    .link(
                                        RichText::new(script)
                                            .small()
                                            .monospace()
                                            .color(theme::accent()),
                                    )
                                    .on_hover_text("Abrir script en el editor")
                                    .clicked()
                            {
                                open_script = Some(script.clone());
                            }
                        });
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "pos ({:.1}, {:.1}) · rot {:.0}°",
                                    e.position[0], e.position[1], e.rotation
                                ))
                                .small()
                                .monospace()
                                .color(theme::dim()),
                            );
                            for tag in &e.tags {
                                egui::Frame::new()
                                    .fill(theme::accent().gamma_multiply(0.18))
                                    .corner_radius(4.0)
                                    .inner_margin(egui::Margin::symmetric(5, 1))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("#{tag}"))
                                                .small()
                                                .color(theme::accent()),
                                        );
                                    });
                            }
                        });
                        if !e.fields.is_empty() {
                            ui.add_space(4.0);
                            egui::Grid::new(("live_fields", e.id))
                                .num_columns(2)
                                .spacing([8.0, 2.0])
                                .show(ui, |ui| {
                                    for (k, v) in &e.fields {
                                        let hot = state.is_changed(e.id, k);
                                        ui.label(
                                            RichText::new(k)
                                                .small()
                                                .monospace()
                                                .color(if hot {
                                                    theme::accent()
                                                } else {
                                                    theme::dim()
                                                }),
                                        );
                                        ui.label(
                                            RichText::new(format_value(v))
                                                .small()
                                                .monospace()
                                                .color(if hot {
                                                    theme::ok()
                                                } else {
                                                    theme::text()
                                                }),
                                        );
                                        ui.end_row();
                                    }
                                });
                        }
                    });
                ui.add_space(4.0);
            }
        });
    open_script
}

fn format_value(v: &Value) -> String {
    match v {
        Value::Null => "None".to_owned(),
        Value::Bool(b) => if *b { "True" } else { "False" }.to_owned(),
        Value::Number(n) => {
            if let Some(f) = n.as_f64() {
                if (f.fract()).abs() < 1e-4 {
                    format!("{f:.0}")
                } else {
                    format!("{f:.2}")
                }
            } else {
                n.to_string()
            }
        }
        Value::String(s) => format!("\"{s}\""),
        other => other.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_estado_en_vivo_y_detecta_cambios() {
        let mut live = LiveState::default();
        let l1 = r#"@motor-estado [{"id":1,"nombre":"heroe","etiquetas":["jugador"],"posicion":[10.0,20.0],"rotacion":0.0,"script":"heroe.Heroe","campos":{"vidas":3,"monedas":0}}]"#;
        assert!(live.parse_and_update(l1));
        assert_eq!(live.entities.len(), 1);
        assert!(!live.is_changed(1, "monedas"));

        let l2 = r#"@motor-estado [{"id":1,"nombre":"heroe","etiquetas":["jugador"],"posicion":[12.0,20.0],"rotacion":0.0,"script":"heroe.Heroe","campos":{"vidas":3,"monedas":1}}]"#;
        assert!(live.parse_and_update(l2));
        assert!(live.is_changed(1, "monedas"));
        assert!(!live.is_changed(1, "vidas"));
    }
}
