//! Panel interactivo de Misiones y Guías (`GUIA.md` / `LEEME.md`).
//!
//! Renderiza el Markdown de la guía del proyecto en un panel lateral limpio,
//! con enlaces clicables a los archivos del proyecto, bloques de código con
//! botón «Copiar» y una lista de retos marcables con progreso persistente.

use std::collections::BTreeSet;
use std::path::Path;

use eframe::egui::{self, RichText, ScrollArea};
use serde_json::{Value, json};

use crate::icons::{self, Icon};
use crate::project::full;
use crate::status::Status;
use crate::theme;

const PROGRESS_FILE: &str = ".motor_progreso.json";

/// Un bloque estructurado extraído de un archivo Markdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdBlock {
    /// Encabezado (`#`, `##`, `###`).
    Heading(u8, String),
    /// Párrafo de texto.
    Paragraph(String),
    /// Viñeta (`- ` o `* `).
    Bullet(String),
    /// Paso numerado o reto (`1. ...`): `(índice_reto, texto, es_reto)`.
    Item(usize, String, bool),
    /// Bloque de código cercado (` ``` `).
    Code(String),
}

/// Parsea un archivo Markdown sencillo (como `GUIA.md`) en bloques visuales.
pub fn parse_markdown(text: &str) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let mut in_code = false;
    let mut code_buf = Vec::new();
    let mut in_challenges = false;
    let mut challenge_idx = 0usize;

    for raw in text.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("```") {
            if in_code {
                blocks.push(MdBlock::Code(code_buf.join("\n")));
                code_buf.clear();
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push(raw.to_owned());
            continue;
        }
        if trimmed.is_empty() {
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            in_challenges = rest.to_lowercase().contains("reto");
            blocks.push(MdBlock::Heading(3, rest.trim().to_owned()));
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            in_challenges = rest.to_lowercase().contains("reto");
            blocks.push(MdBlock::Heading(2, rest.trim().to_owned()));
        } else if let Some(rest) = trimmed.strip_prefix("# ") {
            in_challenges = false;
            blocks.push(MdBlock::Heading(1, rest.trim().to_owned()));
        } else if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
        {
            blocks.push(MdBlock::Bullet(rest.trim().to_owned()));
        } else if let Some((num, rest)) = trimmed.split_once(". ")
            && !num.is_empty()
            && num.chars().all(|c| c.is_ascii_digit())
        {
            let idx = if in_challenges {
                let c = challenge_idx;
                challenge_idx += 1;
                c
            } else {
                num.parse().unwrap_or(0)
            };
            blocks.push(MdBlock::Item(idx, rest.trim().to_owned(), in_challenges));
        } else {
            // Unir líneas envueltas al último párrafo/ítem si tiene sentido.
            match blocks.last_mut() {
                Some(MdBlock::Paragraph(p)) => {
                    p.push(' ');
                    p.push_str(trimmed);
                }
                Some(MdBlock::Bullet(b)) if raw.starts_with("  ") => {
                    b.push(' ');
                    b.push_str(trimmed);
                }
                Some(MdBlock::Item(_, t, _)) if raw.starts_with("  ") => {
                    t.push(' ');
                    t.push_str(trimmed);
                }
                _ => blocks.push(MdBlock::Paragraph(trimmed.to_owned())),
            }
        }
    }
    if in_code && !code_buf.is_empty() {
        blocks.push(MdBlock::Code(code_buf.join("\n")));
    }
    blocks
}

/// Busca rutas del proyecto mencionadas en un texto (`scripts/jugador.py`, `escenas/...`).
pub fn find_file_refs(text: &str) -> Vec<String> {
    let mut refs = Vec::new();
    for token in text.split(|c: char| {
        c.is_whitespace() || matches!(c, '`' | '(' | ')' | ',' | ';' | '"' | '\'' | ':' | '«' | '»')
    }) {
        let t = token.trim_end_matches('.');
        if (t.starts_with("scripts/")
            || t.starts_with("escenas/")
            || t.starts_with("prefabs/")
            || t.starts_with("imagenes/")
            || t == "proyecto.json")
            && !refs.iter().any(|r| r == t)
        {
            refs.push(t.to_owned());
        }
    }
    refs
}

/// Estado del panel de Misiones / Guía del proyecto.
#[derive(Default)]
pub struct MissionPanel {
    /// ¿Está visible el panel?
    pub open: bool,
    /// Archivo cargado (`GUIA.md` o `LEEME.md`).
    pub source_rel: Option<String>,
    blocks: Vec<MdBlock>,
    /// Índices de retos marcados como completados.
    done: BTreeSet<usize>,
    total_challenges: usize,
}

impl MissionPanel {
    /// Carga `GUIA.md` (o `LEEME.md` si no hay guía) y el progreso guardado.
    pub fn load(&mut self, root: &Path) {
        let rel = if full(root, "GUIA.md").is_file() {
            Some("GUIA.md")
        } else if full(root, "LEEME.md").is_file() {
            Some("LEEME.md")
        } else {
            None
        };
        let Some(rel) = rel else {
            self.source_rel = None;
            self.blocks.clear();
            self.total_challenges = 0;
            return;
        };
        let Ok(text) = std::fs::read_to_string(full(root, rel)) else {
            return;
        };
        self.source_rel = Some(rel.to_owned());
        self.blocks = parse_markdown(&text);
        self.total_challenges = self
            .blocks
            .iter()
            .filter(|b| matches!(b, MdBlock::Item(_, _, true)))
            .count();
        self.done = load_progress(root);
    }

    /// ¿El proyecto tiene una guía o `LEEME.md`?
    pub fn available(&self) -> bool {
        self.source_rel.is_some()
    }

    /// ¿El proyecto tiene una `GUIA.md` didáctica con retos?
    pub fn has_guide(&self) -> bool {
        self.source_rel.as_deref() == Some("GUIA.md")
    }

    /// Dibuja el panel. Devuelve una ruta de archivo si el alumno pulsa un enlace.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        status: &mut Status,
    ) -> Option<String> {
        let mut open_file = None;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            icons::show(ui, Icon::Book, theme::accent());
            ui.label(
                RichText::new(if self.has_guide() {
                    "GUÍA Y RETOS"
                } else {
                    "GUÍA DEL PROYECTO"
                })
                .small()
                .strong()
                .color(theme::dim()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Cerrar guía").clicked() {
                    self.open = false;
                }
            });
        });

        // Barra de progreso de retos.
        if self.total_challenges > 0 {
            let completed = self
                .done
                .iter()
                .filter(|&&i| i < self.total_challenges)
                .count();
            let pct = completed as f32 / self.total_challenges as f32;
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Retos: {completed}/{}", self.total_challenges))
                        .small()
                        .strong()
                        .color(if completed == self.total_challenges {
                            theme::ok()
                        } else {
                            theme::accent()
                        }),
                );
                if completed == self.total_challenges {
                    ui.label(RichText::new("¡Completados!").small().color(theme::ok()));
                }
            });
            ui.add(
                egui::ProgressBar::new(pct)
                    .desired_height(6.0)
                    .fill(if completed == self.total_challenges {
                        theme::ok()
                    } else {
                        theme::accent()
                    }),
            );
        }
        ui.separator();

        let mut progress_changed = false;
        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for block in &self.blocks {
                    match block {
                        MdBlock::Heading(1, t) => {
                            ui.label(
                                RichText::new(clean_inline(t))
                                    .size(18.0)
                                    .strong()
                                    .color(theme::accent()),
                            );
                            ui.add_space(4.0);
                        }
                        MdBlock::Heading(2, t) => {
                            ui.add_space(6.0);
                            ui.label(RichText::new(clean_inline(t)).size(15.5).strong());
                            ui.add_space(2.0);
                        }
                        MdBlock::Heading(_, t) => {
                            ui.add_space(4.0);
                            ui.label(RichText::new(clean_inline(t)).strong());
                        }
                        MdBlock::Paragraph(p) => {
                            ui.label(clean_inline(p));
                            file_chips(ui, root, p, &mut open_file);
                            ui.add_space(4.0);
                        }
                        MdBlock::Bullet(b) => {
                            ui.horizontal_top(|ui| {
                                ui.label(RichText::new("•").color(theme::accent()));
                                ui.vertical(|ui| {
                                    ui.label(clean_inline(b));
                                    file_chips(ui, root, b, &mut open_file);
                                });
                            });
                            ui.add_space(2.0);
                        }
                        MdBlock::Item(idx, text, is_challenge) => {
                            if *is_challenge {
                                let mut checked = self.done.contains(idx);
                                egui::Frame::new()
                                    .fill(if checked {
                                        theme::ok().gamma_multiply(0.10)
                                    } else {
                                        theme::editor()
                                    })
                                    .corner_radius(6.0)
                                    .inner_margin(egui::Margin::same(7))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal_top(|ui| {
                                            if ui.checkbox(&mut checked, "").changed() {
                                                if checked {
                                                    self.done.insert(*idx);
                                                    status.ok(format!(
                                                        "¡Reto {} completado!",
                                                        idx + 1
                                                    ));
                                                } else {
                                                    self.done.remove(idx);
                                                }
                                                progress_changed = true;
                                            }
                                            ui.vertical(|ui| {
                                                let mut rt = RichText::new(clean_inline(text));
                                                if checked {
                                                    rt = rt.color(theme::dim()).strikethrough();
                                                }
                                                ui.label(rt);
                                                file_chips(ui, root, text, &mut open_file);
                                            });
                                        });
                                    });
                                ui.add_space(4.0);
                            } else {
                                ui.horizontal_top(|ui| {
                                    ui.label(
                                        RichText::new(format!("{idx}."))
                                            .strong()
                                            .color(theme::accent()),
                                    );
                                    ui.vertical(|ui| {
                                        ui.label(clean_inline(text));
                                        file_chips(ui, root, text, &mut open_file);
                                    });
                                });
                                ui.add_space(3.0);
                            }
                        }
                        MdBlock::Code(code) => {
                            egui::Frame::new()
                                .fill(theme::editor())
                                .corner_radius(5.0)
                                .inner_margin(egui::Margin::same(7))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(RichText::new(code).monospace().size(12.5));
                                    if ui.small_button("Copiar").clicked() {
                                        ui.ctx().copy_text(code.clone());
                                        status.ok("Código copiado al portapapeles");
                                    }
                                });
                            ui.add_space(4.0);
                        }
                    }
                }
            });

        if progress_changed {
            save_progress(root, &self.done);
        }
        open_file
    }
}

fn file_chips(ui: &mut egui::Ui, root: &Path, text: &str, open_file: &mut Option<String>) {
    let refs: Vec<String> = find_file_refs(text)
        .into_iter()
        .filter(|r| full(root, r).is_file())
        .collect();
    if refs.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for r in refs {
            if ui
                .small_button(format!("Abrir {r}"))
                .on_hover_text("Ir directamente a este archivo")
                .clicked()
            {
                *open_file = Some(r);
            }
        }
    });
}

fn clean_inline(s: &str) -> String {
    s.replace("**", "").replace('`', "")
}

fn load_progress(root: &Path) -> BTreeSet<usize> {
    let Ok(text) = std::fs::read_to_string(root.join(PROGRESS_FILE)) else {
        return BTreeSet::new();
    };
    let Ok(val) = serde_json::from_str::<Value>(&text) else {
        return BTreeSet::new();
    };
    val.get("retos")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_u64)
                .map(|n| n as usize)
                .collect()
        })
        .unwrap_or_default()
}

fn save_progress(root: &Path, done: &BTreeSet<usize>) {
    let list: Vec<usize> = done.iter().copied().collect();
    let val = json!({ "retos": list });
    let _ = std::fs::write(
        root.join(PROGRESS_FILE),
        serde_json::to_string_pretty(&val).unwrap_or_default(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_guia_y_retos() {
        let md = "# Guía\n\nAbre `scripts/jugador.py`.\n\n## Retos\n\n1. Sube la velocidad.\n2. Añade sonido.\n";
        let blocks = parse_markdown(md);
        let challenges: Vec<_> = blocks
            .iter()
            .filter(|b| matches!(b, MdBlock::Item(_, _, true)))
            .collect();
        assert_eq!(challenges.len(), 2);
        assert_eq!(
            find_file_refs("Abre `scripts/jugador.py` y `escenas/nivel1.json`."),
            vec!["scripts/jugador.py", "escenas/nivel1.json"]
        );
    }
}
