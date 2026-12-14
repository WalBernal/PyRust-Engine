//! Pestaña de código: lista de scripts y editor de Python.

use std::path::Path;
use std::time::SystemTime;

use eframe::egui::{
    self, Align, FontId, Id, Rect, RichText, ScrollArea, Sense, TextBuffer, TextEdit,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat},
    vec2,
};

use crate::highlight::{auto_indent, tokenize};
use crate::project::{ProjectFiles, class_name, full, valid_name};
use crate::status::Status;
use crate::theme;

/// Un script abierto.
struct CodeDoc {
    rel: String,
    text: String,
    saved: String,
    /// Línea (desde 1) con el último error del juego.
    error_line: Option<usize>,
    /// Al dibujar, llevar el cursor y la vista a esta línea.
    goto_line: Option<usize>,
    mtime: Option<SystemTime>,
}

impl CodeDoc {
    fn dirty(&self) -> bool {
        self.text != self.saved
    }
}

/// Estado de la pestaña de código.
#[derive(Default)]
pub struct CodeTab {
    docs: Vec<CodeDoc>,
    current: Option<String>,
    /// Diálogo "Nuevo script" abierto (con el nombre escrito).
    new_name: Option<String>,
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

impl CodeTab {
    /// Abre (o pasa a) un script.
    pub fn open(&mut self, root: &Path, rel: &str) -> Result<(), String> {
        if !self.docs.iter().any(|d| d.rel == rel) {
            let path = full(root, rel);
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("no se pudo abrir {rel}: {e}"))?
                .replace("\r\n", "\n");
            self.docs.push(CodeDoc {
                rel: rel.to_owned(),
                saved: text.clone(),
                text,
                error_line: None,
                goto_line: None,
                mtime: mtime(&path),
            });
        }
        self.current = Some(rel.to_owned());
        Ok(())
    }

    /// Abre un script y marca un error en `line`.
    pub fn show_error(&mut self, root: &Path, rel: &str, line: usize) -> Result<(), String> {
        self.open(root, rel)?;
        if let Some(doc) = self.docs.iter_mut().find(|d| d.rel == rel) {
            doc.error_line = Some(line);
            doc.goto_line = Some(line);
        }
        Ok(())
    }

    /// Marca el error sin cambiar de archivo (si el script está abierto).
    pub fn mark_error(&mut self, rel: &str, line: usize) {
        if let Some(doc) = self.docs.iter_mut().find(|d| d.rel == rel) {
            doc.error_line = Some(line);
        }
    }

    /// Scripts con cambios sin guardar.
    pub fn dirty_files(&self) -> Vec<String> {
        self.docs
            .iter()
            .filter(|d| d.dirty())
            .map(|d| d.rel.clone())
            .collect()
    }

    /// Guarda el script actual.
    pub fn save_current(&mut self, root: &Path) -> Result<String, String> {
        let Some(rel) = self.current.clone() else {
            return Err("no hay ningún script abierto".to_owned());
        };
        self.save(root, &rel)
    }

    fn save(&mut self, root: &Path, rel: &str) -> Result<String, String> {
        let doc = self
            .docs
            .iter_mut()
            .find(|d| d.rel == rel)
            .ok_or("script no abierto")?;
        let path = full(root, rel);
        std::fs::write(&path, &doc.text).map_err(|e| format!("no se pudo guardar {rel}: {e}"))?;
        doc.saved = doc.text.clone();
        doc.error_line = None;
        doc.mtime = mtime(&path);
        Ok(format!("Guardado {rel}"))
    }

    /// Guarda todos los scripts modificados. Devuelve cuántos.
    pub fn save_all(&mut self, root: &Path) -> Result<usize, String> {
        let dirty = self.dirty_files();
        for rel in &dirty {
            self.save(root, rel)?;
        }
        Ok(dirty.len())
    }

    /// Recarga los scripts sin cambios que se modificaron fuera del IDE.
    pub fn reload_changed(&mut self, root: &Path) {
        for doc in &mut self.docs {
            let path = full(root, &doc.rel);
            let now = mtime(&path);
            if now != doc.mtime && !doc.dirty() {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    let text = text.replace("\r\n", "\n");
                    doc.saved = text.clone();
                    doc.text = text;
                }
                doc.mtime = now;
            }
        }
    }

    /// Crea `scripts/<nombre>.py` con una clase vacía y lo abre.
    fn create_script(&mut self, root: &Path, name: &str) -> Result<String, String> {
        if !valid_name(name) {
            return Err("usa solo letras, números y _ (sin espacios ni acentos raros)".to_owned());
        }
        let rel = format!("scripts/{name}.py");
        let path = full(root, &rel);
        if path.exists() {
            return Err(format!("{rel} ya existe"));
        }
        let class = class_name(name);
        let text = format!(
            "from motor import Input, Scene, Script, Vec2\n\n\nclass {class}(Script):\n    \"\"\"Describe aquí qué hace este script.\"\"\"\n\n    velocidad = 100.0\n\n    def on_start(self):\n        pass\n\n    def on_update(self, dt):\n        pass\n"
        );
        std::fs::create_dir_all(path.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
        self.open(root, &rel)?;
        Ok(format!(
            "Creado {rel}. Úsalo en una escena con \"script\": \"{name}.{class}\""
        ))
    }

    /// Dibuja la pestaña.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        egui::Panel::left("code_files")
            .resizable(true)
            .default_size(210.0)
            .show(ui, |ui| {
                ui.add_space(6.0);
                ui.heading("Scripts");
                ui.add_space(4.0);
                ScrollArea::vertical().show(ui, |ui| {
                    for rel in &files.scripts {
                        let dirty = self.docs.iter().any(|d| &d.rel == rel && d.dirty());
                        let name = rel.trim_start_matches("scripts/");
                        let label = if dirty {
                            format!("● {name}")
                        } else {
                            name.to_owned()
                        };
                        let selected = self.current.as_deref() == Some(rel);
                        if ui.selectable_label(selected, label).clicked()
                            && let Err(e) = self.open(root, rel)
                        {
                            status.error(e);
                        }
                    }
                    ui.add_space(8.0);
                    if ui.button("+ Nuevo script").clicked() {
                        self.new_name = Some(String::new());
                    }
                });
            });

        egui::CentralPanel::default_margins().show(ui, |ui| {
            let Some(rel) = self.current.clone() else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("Elige un script a la izquierda o crea uno nuevo.")
                            .color(theme::DIM),
                    );
                });
                return;
            };
            let Some(doc) = self.docs.iter_mut().find(|d| d.rel == rel) else {
                return;
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(&doc.rel).strong());
                if doc.dirty() {
                    ui.label(RichText::new("● sin guardar").color(theme::WARNING));
                }
                if let Some(line) = doc.error_line {
                    ui.label(
                        RichText::new(format!("⚠ error en la línea {line}")).color(theme::ERROR),
                    );
                }
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new("Ctrl+S guarda · el juego en marcha se actualiza solo")
                            .small()
                            .color(theme::DIM),
                    );
                });
            });
            ui.add_space(2.0);
            code_editor(ui, doc);
        });

        self.new_script_dialog(ui.ctx(), root, status);
    }

    fn new_script_dialog(&mut self, ctx: &egui::Context, root: &Path, status: &mut Status) {
        let Some(name) = &mut self.new_name else {
            return;
        };
        let mut create = false;
        let mut close = false;
        let modal = egui::Modal::new(Id::unique("nuevo_script")).show(ctx, |ui| {
            ui.heading("Nuevo script");
            ui.label("Nombre del archivo (sin .py):");
            let r = ui.text_edit_singleline(name);
            r.request_focus();
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                create = true;
            }
            if !name.is_empty() {
                ui.label(
                    RichText::new(format!(
                        "Se creará scripts/{name}.py con la clase {}",
                        class_name(name)
                    ))
                    .color(theme::DIM),
                );
            }
            ui.horizontal(|ui| {
                create |= ui.button("Crear").clicked();
                close |= ui.button("Cancelar").clicked();
            });
        });
        if create {
            let name = name.trim().to_owned();
            match self.create_script(root, &name) {
                Ok(msg) => {
                    status.ok(msg);
                    self.new_name = None;
                }
                Err(e) => status.error(e),
            }
        } else if close || modal.should_close() {
            self.new_name = None;
        }
    }
}

/// Construye el texto coloreado del código.
fn layout_job(text: &str, font: &FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (range, kind) in tokenize(text) {
        job.append(
            &text[range],
            0.0,
            TextFormat::simple(font.clone(), theme::token_color(kind)),
        );
    }
    job.wrap.max_width = f32::INFINITY;
    job
}

/// Editor de código con números de línea, resaltado y sangría automática.
fn code_editor(ui: &mut egui::Ui, doc: &mut CodeDoc) {
    let font = theme::code_font();
    let (row_h, char_w) = ui
        .ctx()
        .fonts_mut(|f| (f.row_height(&font), f.glyph_width(&font, '0')));
    // Las filas reales son un poco más altas que la del tipo de letra.
    let row_h = row_h * 1.05;
    let lines = doc.text.split('\n').count();
    let gutter = (lines.to_string().len().max(2) as f32) * char_w + 22.0;
    let id = Id::unique(("codigo", doc.rel.as_str()));
    let before = doc.text.clone();
    let goto = doc.goto_line.take();

    let mut layouter = |ui: &egui::Ui, buf: &dyn TextBuffer, _wrap: f32| {
        let job = layout_job(buf.as_str(), &font);
        ui.ctx().fonts_mut(|f| f.layout_job(job))
    };

    // Llevar el cursor a la línea pedida (al saltar a un error).
    if let Some(line) = goto {
        let index: usize = doc
            .text
            .split('\n')
            .take(line.saturating_sub(1))
            .map(|l| l.chars().count() + 1)
            .sum();
        let mut state = egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(index))));
        state.store(ui.ctx(), id);
        ui.ctx().memory_mut(|m| m.request_focus(id));
    }

    let frame = egui::Frame::new()
        .fill(theme::EDITOR)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::same(4));
    frame.show(ui, |ui| {
        ScrollArea::both()
            .id_salt(("scroll", doc.rel.as_str()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let (gutter_rect, _) = ui.allocate_exact_size(
                        vec2(gutter, lines as f32 * row_h + 8.0),
                        Sense::hover(),
                    );
                    let output = TextEdit::multiline(&mut doc.text)
                        .id(id)
                        .font(font.clone())
                        .code_editor()
                        .lock_focus(true)
                        .frame(egui::Frame::NONE)
                        .desired_width(f32::INFINITY)
                        .desired_rows(lines.max(20))
                        .layouter(&mut layouter)
                        .show(ui);

                    // Números de línea y línea con error, en la posición real de
                    // cada fila del texto ya maquetado (solo las visibles).
                    let painter = ui.painter();
                    let clip = ui.clip_rect();
                    let origin = output.galley_pos.to_vec2();
                    let mut line = 1;
                    for placed in &output.galley.rows {
                        let row = placed.rect().translate(origin);
                        let y = row.top();
                        if row.bottom() >= clip.top() && y <= clip.bottom() {
                            let is_error = doc.error_line == Some(line);
                            if is_error {
                                let band = Rect::from_min_max(
                                    egui::pos2(gutter_rect.left(), y),
                                    egui::pos2(clip.right(), row.bottom()),
                                );
                                painter.rect_filled(band, 0.0, theme::ERROR.gamma_multiply(0.18));
                            }
                            painter.text(
                                egui::pos2(gutter_rect.right() - 12.0, y),
                                egui::Align2::RIGHT_TOP,
                                line.to_string(),
                                font.clone(),
                                if is_error {
                                    theme::ERROR
                                } else {
                                    theme::DIM.gamma_multiply(0.7)
                                },
                            );
                        }
                        if goto == Some(line) {
                            let target = Rect::from_min_max(
                                egui::pos2(gutter_rect.left(), y),
                                egui::pos2(gutter_rect.right(), row.bottom()),
                            );
                            ui.scroll_to_rect(target, Some(Align::Center));
                        }
                        if placed.ends_with_newline {
                            line += 1;
                        }
                    }

                    // Tabuladores y sangría automática.
                    if output.response.response.changed()
                        && let Some(range) = output.cursor_range
                        && let Some((text, cursor)) =
                            auto_indent(&before, &doc.text, range.primary.index.0)
                    {
                        doc.text = text;
                        let mut state = output.state;
                        state
                            .cursor
                            .set_char_range(Some(CCursorRange::one(CCursor::new(cursor))));
                        state.store(ui.ctx(), id);
                    }
                });
            });
    });
    // El error desaparece en cuanto se edita su línea.
    if doc.text != before
        && let Some(line) = doc.error_line
        && before.split('\n').nth(line - 1) != doc.text.split('\n').nth(line - 1)
    {
        doc.error_line = None;
    }
}
