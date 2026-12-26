//! Pestaña de código: editor de Python (y de JSON) con comprobación de
//! errores mientras se escribe, autocompletado de la API, buscar/reemplazar,
//! comentar líneas e ir a la definición.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, Align, Color32, FontId, Id, Key, Modifiers, Pos2, Rect, RichText, ScrollArea, Sense,
    Stroke, TextBuffer, TextEdit, TextureHandle,
    text::{CCursor, CCursorRange, LayoutJob, TextFormat},
    text_edit::TextEditState,
    vec2,
};

use crate::api::{Api, Member, MemberKind};
use crate::check::{Problem, Severity, SyntaxChecker, check_json, check_script};
use crate::dnd::DragPayload;
use crate::highlight::{
    BUILTINS, KEYWORDS, auto_indent, auto_indent_json, char_to_byte, tokenize, tokenize_json,
};
use crate::icons::{self, ButtonStyle, Icon};
use crate::inspector::{self, InspectorAction, ScriptTemplateKind};
use crate::project::{ProjectFiles, class_name, full, valid_name};
use crate::recipes::{self, CodeHelper, HelperAction};
use crate::status::Status;
use crate::theme;

/// Lenguaje del archivo (decide el resaltado y las comprobaciones).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lang {
    Python,
    Json,
    Text,
}

impl Lang {
    fn of(rel: &str) -> Self {
        if rel.ends_with(".py") {
            Self::Python
        } else if rel.ends_with(".json") {
            Self::Json
        } else {
            Self::Text
        }
    }
}

/// Un archivo abierto.
struct CodeDoc {
    rel: String,
    lang: Lang,
    text: String,
    saved: String,
    /// Línea (desde 1) con el último error del juego.
    error_line: Option<usize>,
    /// Problemas encontrados al revisar el texto (sin ejecutarlo).
    problems: Vec<Problem>,
    /// Huella del texto revisado (para no repetir).
    checked: Option<u64>,
    changed_at: Instant,
    /// Al dibujar: seleccionar este rango de caracteres y llevar la vista allí.
    reveal: Option<Range<usize>>,
    mtime: Option<SystemTime>,
}

impl CodeDoc {
    fn dirty(&self) -> bool {
        self.text != self.saved
    }
}

/// Barra de buscar y reemplazar.
#[derive(Default)]
struct FindBar {
    query: String,
    replace: String,
    show_replace: bool,
    focus: bool,
    /// Coincidencia actual.
    current: usize,
}

/// Lista de autocompletado abierta.
struct Completion {
    items: Vec<Member>,
    selected: usize,
    /// Dónde empieza lo que se está escribiendo (carácter).
    start: usize,
    /// Posición del cursor cuando se abrió (si se mueve, se cierra).
    cursor: usize,
    /// Esquina de la lista en pantalla.
    anchor: Pos2,
}

/// Estado de la pestaña de código.
pub struct CodeTab {
    docs: Vec<CodeDoc>,
    current: Option<String>,
    /// Diálogo "Nuevo script" abierto (con el nombre escrito).
    new_name: Option<String>,
    api: Arc<Api>,
    checker: Option<SyntaxChecker>,
    find: Option<FindBar>,
    completion: Option<Completion>,
    /// Imágenes para la vista previa de los prefabs.
    previews: HashMap<String, Option<(TextureHandle, Option<SystemTime>)>>,
    /// Panel lateral de Recetas Python y explorador de API `motor`.
    helper: CodeHelper,
    /// Buffer del campo de etiqueta en el inspector visual de prefabs.
    new_tag_buf: String,
    /// Solicitud de crear un script desde el panel visual de un prefab: `(prefab_rel, stem, kind)`.
    pub create_script_for_prefab: Option<(String, String, ScriptTemplateKind)>,
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn fingerprint(text: &str) -> u64 {
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// Carácter donde empieza la línea `line` (desde 1).
fn line_start_char(text: &str, line: usize) -> usize {
    text.split('\n')
        .take(line.saturating_sub(1))
        .map(|l| l.chars().count() + 1)
        .sum()
}

impl CodeTab {
    /// Pestaña con la API de `motor` (para completar) y el revisor de sintaxis.
    pub fn new(api: Arc<Api>, checker: Option<SyntaxChecker>) -> Self {
        Self {
            docs: Vec::new(),
            current: None,
            new_name: None,
            api,
            checker,
            find: None,
            completion: None,
            previews: HashMap::new(),
            helper: CodeHelper::default(),
            new_tag_buf: String::new(),
            create_script_for_prefab: None,
        }
    }

    /// Todos los problemas detectados en los archivos abiertos (para la pestaña Problemas).
    pub fn all_problems(&self) -> Vec<Problem> {
        self.docs
            .iter()
            .flat_map(|d| d.problems.iter().cloned())
            .collect()
    }

    /// Vincula un script recién creado a un archivo prefab abierto (`prefabs/x.json`).
    pub fn attach_script_to_prefab(&mut self, prefab_rel: &str, spec: &str) {
        if let Some(doc) = self.docs.iter_mut().find(|d| d.rel == prefab_rel)
            && let Ok(mut value) = serde_json::from_str::<serde_json::Value>(&doc.text)
            && let Some(map) = value.as_object_mut()
        {
            let comps = map
                .entry("componentes")
                .or_insert_with(|| serde_json::json!({}));
            if let Some(comps) = comps.as_object_mut() {
                comps.insert("script".to_owned(), serde_json::Value::String(spec.to_owned()));
            }
            doc.text = format!("{}\n", crate::json_fmt::to_pretty(&value));
            doc.changed_at = Instant::now();
        }
    }

    /// Abre (o pasa a) un archivo de texto.
    pub fn open(&mut self, root: &Path, rel: &str) -> Result<(), String> {
        if !self.docs.iter().any(|d| d.rel == rel) {
            let path = full(root, rel);
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("no se pudo abrir {rel}: {e}"))?
                .replace("\r\n", "\n");
            self.docs.push(CodeDoc {
                rel: rel.to_owned(),
                lang: Lang::of(rel),
                saved: text.clone(),
                text,
                error_line: None,
                problems: Vec::new(),
                checked: None,
                changed_at: Instant::now() - Duration::from_secs(10),
                reveal: None,
                mtime: mtime(&path),
            });
        }
        if self.current.as_deref() != Some(rel) {
            self.completion = None;
        }
        self.current = Some(rel.to_owned());
        Ok(())
    }

    /// Abre un archivo y lleva el cursor a `line`.
    pub fn goto(&mut self, root: &Path, rel: &str, line: usize) -> Result<(), String> {
        self.open(root, rel)?;
        if let Some(doc) = self.docs.iter_mut().find(|d| d.rel == rel) {
            let at = line_start_char(&doc.text, line);
            doc.reveal = Some(at..at);
        }
        Ok(())
    }

    /// Abre un script y marca un error del juego en `line`.
    pub fn show_error(&mut self, root: &Path, rel: &str, line: usize) -> Result<(), String> {
        self.goto(root, rel, line)?;
        if let Some(doc) = self.docs.iter_mut().find(|d| d.rel == rel) {
            doc.error_line = Some(line);
        }
        Ok(())
    }

    /// Marca el error sin cambiar de archivo (si el script está abierto).
    pub fn mark_error(&mut self, rel: &str, line: usize) {
        if let Some(doc) = self.docs.iter_mut().find(|d| d.rel == rel) {
            doc.error_line = Some(line);
        }
    }

    /// Archivos abiertos (para las pestañas).
    pub fn open_files(&self) -> Vec<(String, bool)> {
        self.docs
            .iter()
            .map(|d| (d.rel.clone(), d.dirty()))
            .collect()
    }

    /// Archivo actual.
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Cierra un archivo (si no tiene cambios o `force`). Devuelve si se cerró.
    pub fn close(&mut self, rel: &str, force: bool) -> bool {
        let Some(i) = self.docs.iter().position(|d| d.rel == rel) else {
            return true;
        };
        if self.docs[i].dirty() && !force {
            return false;
        }
        self.docs.remove(i);
        if self.current.as_deref() == Some(rel) {
            self.current = self.docs.last().map(|d| d.rel.clone());
            self.completion = None;
        }
        true
    }

    /// Cambia la ruta de un archivo abierto (tras renombrarlo).
    pub fn renamed(&mut self, from: &str, to: &str) {
        for doc in &mut self.docs {
            if doc.rel == from {
                doc.rel = to.to_owned();
                doc.lang = Lang::of(to);
            }
        }
        if self.current.as_deref() == Some(from) {
            self.current = Some(to.to_owned());
        }
    }

    /// Archivos con cambios sin guardar.
    pub fn dirty_files(&self) -> Vec<String> {
        self.docs
            .iter()
            .filter(|d| d.dirty())
            .map(|d| d.rel.clone())
            .collect()
    }

    /// Guarda el archivo actual.
    pub fn save_current(&mut self, root: &Path) -> Result<String, String> {
        let Some(rel) = self.current.clone() else {
            return Err("no hay ningún archivo abierto".to_owned());
        };
        self.save(root, &rel)
    }

    fn save(&mut self, root: &Path, rel: &str) -> Result<String, String> {
        let doc = self
            .docs
            .iter_mut()
            .find(|d| d.rel == rel)
            .ok_or("archivo no abierto")?;
        let path = full(root, rel);
        std::fs::write(&path, &doc.text).map_err(|e| format!("no se pudo guardar {rel}: {e}"))?;
        doc.saved = doc.text.clone();
        doc.error_line = None;
        doc.mtime = mtime(&path);
        let errors = doc
            .problems
            .iter()
            .filter(|p| p.severity == Severity::Error)
            .count();
        Ok(if errors > 0 {
            format!("Guardado {rel} (con {errors} error(es) por corregir)")
        } else {
            format!("Guardado {rel}")
        })
    }

    /// Guarda todos los archivos modificados. Devuelve cuántos.
    pub fn save_all(&mut self, root: &Path) -> Result<usize, String> {
        let dirty = self.dirty_files();
        for rel in &dirty {
            self.save(root, rel)?;
        }
        Ok(dirty.len())
    }

    /// Recarga los archivos sin cambios que se modificaron fuera del IDE.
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

    /// Abre el diálogo "Nuevo script".
    pub fn ask_new_script(&mut self) {
        self.new_name = Some(String::new());
    }

    /// Revisa el archivo actual si cambió (con una pequeña espera al escribir).
    fn check_current(&mut self, ctx: &egui::Context, root: &Path, files: &ProjectFiles) {
        let Some(rel) = &self.current else {
            return;
        };
        let Some(doc) = self.docs.iter_mut().find(|d| &d.rel == rel) else {
            return;
        };
        let print = fingerprint(&doc.text);
        if doc.checked == Some(print) {
            return;
        }
        const WAIT: Duration = Duration::from_millis(350);
        let since = doc.changed_at.elapsed();
        if since < WAIT {
            ctx.request_repaint_after(WAIT - since);
            return;
        }
        doc.problems = match doc.lang {
            Lang::Python => check_script(
                &doc.rel,
                &doc.text,
                self.checker.as_ref(),
                &self.api,
                root,
                files,
            ),
            Lang::Json => check_json(&doc.rel, &doc.text, root, files),
            Lang::Text => Vec::new(),
        };
        doc.checked = Some(print);
    }

    /// Dibuja la pestaña. `side` dibuja el panel de archivos (el árbol del proyecto).
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        self.check_current(ui.ctx(), root, files);
        self.find_shortcuts(ui);
        let cur_idx = self
            .current
            .as_ref()
            .and_then(|r| self.docs.iter().position(|d| &d.rel == r));
        let is_prefab = cur_idx.is_some_and(|i| {
            self.docs[i].rel.starts_with("prefabs/") && self.docs[i].lang == Lang::Json
        });
        let is_python = cur_idx.is_some_and(|i| self.docs[i].lang == Lang::Python);

        if is_prefab && let Some(i) = cur_idx {
            egui::Panel::right("prefab")
                .resizable(true)
                .default_size(290.0)
                .size_range(240.0..=400.0)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .show(ui, |ui| self.prefab_panel(ui, i, root, files, status));
                });
        } else if is_python && self.helper.open && let Some(i) = cur_idx {
            let api = self.api.clone();
            let mut helper_action = None;
            egui::Panel::right("code_helper")
                .resizable(true)
                .default_size(290.0)
                .size_range(230.0..=420.0)
                .show(ui, |ui| {
                    helper_action = self.helper.ui(ui, &api);
                });
            if let Some(act) = helper_action {
                match act {
                    HelperAction::InsertRecipe {
                        imports,
                        code,
                        title,
                    } => {
                        let doc = &mut self.docs[i];
                        doc.text = recipes::merge_recipe(&doc.text, imports, code);
                        doc.changed_at = Instant::now();
                        status.ok(format!("Insertada receta «{title}»"));
                    }
                    HelperAction::InsertSnippet(snip) => {
                        let doc = &mut self.docs[i];
                        let id = editor_id(&doc.rel);
                        let cursor = TextEditState::load(ui.ctx(), id)
                            .and_then(|s| s.cursor.char_range())
                            .map_or_else(|| doc.text.chars().count(), |r| r.primary.index.0);
                        let byte = char_to_byte(&doc.text, cursor);
                        doc.text.insert_str(byte, &snip);
                        doc.changed_at = Instant::now();
                        let next = cursor + snip.chars().count();
                        set_cursor(ui.ctx(), id, next..next);
                        status.ok(format!("Insertado {snip}"));
                    }
                }
            }
        }

        egui::CentralPanel::default_margins().show(ui, |ui| {
            let Some(rel) = self.current.clone() else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new(
                            "Abre un script desde el panel de la izquierda o crea uno nuevo.",
                        )
                        .color(theme::dim()),
                    );
                });
                return;
            };
            let Some(i) = self.docs.iter().position(|d| d.rel == rel) else {
                return;
            };
            self.header(ui, i);
            if self.find.is_some() {
                self.find_bar(ui, i);
            }
            let count = self.docs[i].problems.len();
            let problems = count > 0;
            let list_height = (count.min(4) as f32) * 24.0 + 20.0;
            let editor_height = ui.available_height() - if problems { list_height } else { 0.0 };
            ui.allocate_ui(vec2(ui.available_width(), editor_height.max(80.0)), |ui| {
                self.editor(ui, i, root, files, status);
            });
            if problems {
                self.problems_list(ui, i, status);
            }
        });

        self.new_script_dialog(ui.ctx(), root, status);
    }

    fn header(&mut self, ui: &mut egui::Ui, i: usize) {
        let doc = &self.docs[i];
        let mut toggle_comment = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(&doc.rel).strong());
            if doc.dirty() {
                ui.label(RichText::new("● sin guardar").color(theme::warning()));
            }
            if let Some(line) = doc.error_line {
                ui.label(
                    RichText::new(format!("⚠ error del juego en la línea {line}"))
                        .color(theme::error()),
                );
            }
            let errors = doc
                .problems
                .iter()
                .filter(|p| p.severity == Severity::Error)
                .count();
            let warnings = doc.problems.len() - errors;
            if errors > 0 {
                ui.label(RichText::new(format!("✖ {errors} error(es)")).color(theme::error()));
            }
            if warnings > 0 {
                ui.label(RichText::new(format!("⚠ {warnings} aviso(s)")).color(theme::warning()));
            }
            if doc.lang == Lang::Python && doc.problems.is_empty() && doc.checked.is_some() {
                ui.label(RichText::new("✔ sin errores").color(theme::ok()));
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if doc.lang == Lang::Python {
                    let style = if self.helper.open {
                        ButtonStyle::Selected
                    } else {
                        ButtonStyle::Flat
                    };
                    if icons::button(ui, Icon::Sparkle, "Recetas / API", style)
                        .on_hover_text(
                            "Fragmentos listos de Python (movimiento, saltos, IA, UI) y buscador de la API motor",
                        )
                        .clicked()
                    {
                        self.helper.open = !self.helper.open;
                    }
                }
                if icons::button(ui, Icon::Search, "Buscar", ButtonStyle::Flat)
                    .on_hover_text("Ctrl+F buscar · Ctrl+H reemplazar")
                    .clicked()
                {
                    self.find = Some(FindBar {
                        focus: true,
                        ..FindBar::default()
                    });
                }
                if doc.lang == Lang::Python
                    && ui
                        .small_button("# Comentar")
                        .on_hover_text("Ctrl+/ · comenta o descomenta las líneas seleccionadas")
                        .clicked()
                {
                    toggle_comment = true;
                }
                ui.label(
                    RichText::new("Ctrl+Espacio completa · F12: definición")
                        .small()
                        .color(theme::dim()),
                );
            });
        });
        if toggle_comment {
            let id = editor_id(&self.docs[i].rel);
            let ctx = ui.ctx().clone();
            comment_selection(&ctx, id, &mut self.docs[i]);
        }
        ui.add_space(2.0);
    }

    fn find_shortcuts(&mut self, ui: &mut egui::Ui) {
        let (find, replace, escape) = ui.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::F),
                i.consume_key(Modifiers::COMMAND, Key::H),
                self.find.is_some() && self.completion.is_none() && i.key_pressed(Key::Escape),
            )
        });
        if find || replace {
            let bar = self.find.get_or_insert_with(FindBar::default);
            bar.focus = true;
            bar.show_replace |= replace;
            // Buscar lo seleccionado.
            if let Some(doc) = self
                .current
                .as_ref()
                .and_then(|r| self.docs.iter().find(|d| &d.rel == r))
                && let Some(range) = TextEditState::load(ui.ctx(), editor_id(&doc.rel))
                    .and_then(|s| s.cursor.char_range())
                && !range.is_empty()
            {
                let r = range.as_sorted_char_range();
                let a = char_to_byte(&doc.text, r.start.0);
                let b = char_to_byte(&doc.text, r.end.0);
                if !doc.text[a..b].contains('\n') {
                    bar.query = doc.text[a..b].to_owned();
                }
            }
        }
        if escape {
            self.find = None;
        }
    }

    fn find_bar(&mut self, ui: &mut egui::Ui, i: usize) {
        let Some(bar) = &mut self.find else {
            return;
        };
        let doc = &mut self.docs[i];
        let matches = find_matches(&doc.text, &bar.query);
        let mut go = None;
        let mut replace_one = false;
        let mut replace_all = false;
        let mut close = false;
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut bar.query)
                    .hint_text("Buscar…")
                    .desired_width(220.0),
            );
            if bar.focus {
                r.request_focus();
                bar.focus = false;
            }
            if r.changed() {
                bar.current = 0;
                go = Some(0);
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                go = Some(if ui.input(|i| i.modifiers.shift) {
                    -1
                } else {
                    1
                });
                r.request_focus();
            }
            let label = if bar.query.is_empty() {
                String::new()
            } else if matches.is_empty() {
                "sin resultados".to_owned()
            } else {
                format!(
                    "{} de {}",
                    bar.current.min(matches.len() - 1) + 1,
                    matches.len()
                )
            };
            ui.label(RichText::new(label).color(theme::dim()));
            if ui
                .small_button("↑")
                .on_hover_text("Anterior (Mayús+Enter)")
                .clicked()
            {
                go = Some(-1);
            }
            if ui
                .small_button("↓")
                .on_hover_text("Siguiente (Enter)")
                .clicked()
            {
                go = Some(1);
            }
            ui.toggle_value(&mut bar.show_replace, "Reemplazar");
            if bar.show_replace {
                ui.add(
                    egui::TextEdit::singleline(&mut bar.replace)
                        .hint_text("Reemplazar por…")
                        .desired_width(180.0),
                );
                replace_one = ui.small_button("Reemplazar").clicked();
                replace_all = ui.small_button("Todos").clicked();
            }
            close = ui.small_button("✖").on_hover_text("Cerrar (Esc)").clicked();
        });
        if close {
            self.find = None;
            return;
        }
        if matches.is_empty() {
            return;
        }
        if replace_all {
            let n = matches.len();
            doc.text = replace_matches(&doc.text, &matches, &bar.replace);
            doc.changed_at = Instant::now();
            bar.current = 0;
            let _ = n;
            return;
        }
        if replace_one {
            let m = matches[bar.current.min(matches.len() - 1)].clone();
            doc.text.replace_range(m.clone(), &bar.replace);
            doc.changed_at = Instant::now();
            go = Some(0);
        }
        if let Some(step) = go {
            let matches = find_matches(&doc.text, &bar.query);
            if matches.is_empty() {
                return;
            }
            let n = matches.len() as isize;
            bar.current = ((bar.current as isize + step).rem_euclid(n)) as usize;
            let m = &matches[bar.current];
            let a = doc.text[..m.start].chars().count();
            let b = a + doc.text[m.clone()].chars().count();
            doc.reveal = Some(a..b);
        }
    }

    fn problems_list(&mut self, ui: &mut egui::Ui, i: usize, status: &mut Status) {
        let doc = &mut self.docs[i];
        let mut goto = None;
        let mut apply_fix: Option<(usize, String, String)> = None;
        egui::Frame::new()
            .fill(theme::editor())
            .corner_radius(4.0)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("problemas")
                    .max_height(88.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for p in &doc.problems {
                            let (icon, color) = match p.severity {
                                Severity::Error => (Icon::Error, theme::error()),
                                Severity::Warning => (Icon::Warning, theme::warning()),
                            };
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                icons::show(ui, icon, color);
                                let text =
                                    RichText::new(format!("línea {}: {}", p.line, p.message))
                                        .color(color);
                                if ui.link(text).on_hover_text("Ir a la línea").clicked() {
                                    goto = Some((p.line, p.column));
                                }
                                if let Some(qf) = &p.fix
                                    && icons::button(
                                        ui,
                                        Icon::Bolt,
                                        &qf.label,
                                        ButtonStyle::Normal,
                                    )
                                    .on_hover_text("Aplica la corrección automáticamente")
                                    .clicked()
                                {
                                    apply_fix = Some((
                                        p.line,
                                        qf.old_text.clone(),
                                        qf.new_text.clone(),
                                    ));
                                }
                            });
                        }
                    });
            });
        if let Some((line, old_text, new_text)) = apply_fix {
            let mut lines: Vec<String> = doc.text.split('\n').map(str::to_owned).collect();
            if let Some(target) = lines.get_mut(line.saturating_sub(1))
                && target.contains(&old_text)
            {
                *target = target.replacen(&old_text, &new_text, 1);
                doc.text = lines.join("\n");
                doc.changed_at = Instant::now() - Duration::from_secs(1);
                doc.checked = None;
                status.live(format!("Corregido «{old_text}» → «{new_text}»"));
            }
        }
        if let Some((line, column)) = goto {
            let at = line_start_char(&doc.text, line) + column.saturating_sub(1);
            doc.reveal = Some(at..at);
        }
    }

    /// El editor del archivo `i`.
    fn editor(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        let font = theme::code_font();
        let char_w = ui.ctx().fonts_mut(|f| f.glyph_width(&font, '0'));
        let ctx = ui.ctx().clone();
        let id = editor_id(&self.docs[i].rel);
        let focused = ctx.memory(|m| m.has_focus(id));
        let api = self.api.clone();

        // --- Teclas que el editor no debe recibir -------------------------------
        let mut accept = false;
        let mut force_complete = false;
        let mut comment = false;
        let mut definition = false;
        if focused {
            ui.input_mut(|inp| {
                if let Some(c) = &mut self.completion {
                    if inp.consume_key(Modifiers::NONE, Key::ArrowDown) {
                        c.selected = (c.selected + 1) % c.items.len();
                    }
                    if inp.consume_key(Modifiers::NONE, Key::ArrowUp) {
                        c.selected = (c.selected + c.items.len() - 1) % c.items.len();
                    }
                    accept = inp.consume_key(Modifiers::NONE, Key::Enter)
                        || inp.consume_key(Modifiers::NONE, Key::Tab);
                    if inp.consume_key(Modifiers::NONE, Key::Escape) {
                        self.completion = None;
                    }
                }
                force_complete = inp.consume_key(Modifiers::COMMAND, Key::Space);
                comment = inp.consume_key(Modifiers::COMMAND, Key::Slash);
                definition = inp.consume_key(Modifiers::NONE, Key::F12);
            });
        }
        let doc = &mut self.docs[i];
        if comment && doc.lang == Lang::Python {
            comment_selection(&ctx, id, doc);
        }
        let cursor_now = TextEditState::load(&ctx, id)
            .and_then(|s| s.cursor.char_range())
            .map(|r| r.primary.index.0);
        if definition && let Some(at) = cursor_now {
            goto_definition(
                &mut self.docs,
                i,
                at,
                root,
                files,
                &api,
                status,
                &mut self.current,
            );
        }
        let doc = &mut self.docs[i];
        if accept && let Some(c) = self.completion.take() {
            let item = &c.items[c.selected];
            if let Some(cursor) = cursor_now {
                let (text, new_cursor) = apply_completion(&doc.text, c.start, cursor, item);
                doc.text = text;
                doc.changed_at = Instant::now();
                set_cursor(&ctx, id, new_cursor..new_cursor);
            }
        }

        // --- Llevar la vista a un punto (error, búsqueda, definición) -----------
        let reveal = doc.reveal.take();
        if let Some(r) = &reveal {
            set_cursor(&ctx, id, r.clone());
            ctx.memory_mut(|m| m.request_focus(id));
        }

        let lines = doc.text.split('\n').count();
        let gutter = (lines.to_string().len().max(2) as f32) * char_w + 26.0;
        let before = doc.text.clone();
        let lang = doc.lang;
        let highlights = self
            .find
            .as_ref()
            .map(|f| find_matches(&doc.text, &f.query))
            .unwrap_or_default();
        let mut layouter = |ui: &egui::Ui, buf: &dyn TextBuffer, _wrap: f32| {
            let job = layout_job(buf.as_str(), &font, lang, &highlights);
            ui.ctx().fonts_mut(|f| f.layout_job(job))
        };

        let mut completion_update: Option<Option<Completion>> = None;
        let mut def_click = None;
        let frame = egui::Frame::new()
            .fill(theme::editor())
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(4));
        frame.show(ui, |ui| {
            ScrollArea::both()
                .id_salt(("scroll", doc.rel.as_str()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let row_h = ui.ctx().fonts_mut(|f| f.row_height(&font)) * 1.05;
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
                        output
                            .response
                            .response
                            .clone()
                            .accessible_name(format!("Código de {}", doc.rel));
                        let origin = output.galley_pos.to_vec2();

                        // Números de línea, línea activa, error del juego y problemas.
                        let active_line = output.cursor_range.map(|r| {
                            let b = char_to_byte(&doc.text, r.primary.index.0);
                            doc.text[..b].matches('\n').count() + 1
                        });
                        let painter = ui.painter().clone();
                        let clip = ui.clip_rect();
                        let mut line = 1;
                        for placed in &output.galley.rows {
                            let row = placed.rect().translate(origin);
                            let y = row.top();
                            if row.bottom() >= clip.top() && y <= clip.bottom() {
                                let runtime_error = doc.error_line == Some(line);
                                if runtime_error {
                                    let band = Rect::from_min_max(
                                        egui::pos2(gutter_rect.left(), y),
                                        egui::pos2(clip.right(), row.bottom()),
                                    );
                                    painter.rect_filled(
                                        band,
                                        0.0,
                                        theme::error().gamma_multiply(0.18),
                                    );
                                } else if active_line == Some(line) {
                                    let band = Rect::from_min_max(
                                        egui::pos2(gutter_rect.left(), y),
                                        egui::pos2(clip.right(), row.bottom()),
                                    );
                                    painter.rect_filled(
                                        band,
                                        0.0,
                                        theme::accent().gamma_multiply(0.055),
                                    );
                                }
                                let mut number_color = if active_line == Some(line) {
                                    theme::accent()
                                } else {
                                    theme::dim().gamma_multiply(0.7)
                                };
                                for p in doc.problems.iter().filter(|p| p.line == line) {
                                    let color = match p.severity {
                                        Severity::Error => theme::error(),
                                        Severity::Warning => theme::warning(),
                                    };
                                    number_color = color;
                                    let x0 = if p.column > 0 {
                                        row.left() + (p.column - 1) as f32 * char_w
                                    } else {
                                        row.left()
                                    };
                                    // Subrayar la palabra señalada (o el resto de la línea).
                                    let word = doc.text.split('\n').nth(line - 1).map_or(0, |l| {
                                        l.chars()
                                            .skip(p.column.saturating_sub(1))
                                            .take_while(|c| is_word_char(*c))
                                            .count()
                                    });
                                    let x1 = if p.column > 0 && word > 0 {
                                        x0 + word as f32 * char_w
                                    } else {
                                        row.right().max(x0 + 2.0 * char_w)
                                    };
                                    squiggle(&painter, x0, x1, row.bottom() - 1.0, color);
                                    painter.circle_filled(
                                        egui::pos2(gutter_rect.left() + 6.0, row.center().y),
                                        3.5,
                                        color,
                                    );
                                    let hover = Rect::from_min_max(
                                        egui::pos2(x0, y),
                                        egui::pos2(x1, row.bottom()),
                                    );
                                    ui.interact(
                                        hover,
                                        id.with(("problema", line, p.column)),
                                        Sense::hover(),
                                    )
                                    .on_hover_text(&p.message);
                                }
                                if runtime_error {
                                    number_color = theme::error();
                                }
                                painter.text(
                                    egui::pos2(gutter_rect.right() - 12.0, y),
                                    egui::Align2::RIGHT_TOP,
                                    line.to_string(),
                                    font.clone(),
                                    number_color,
                                );
                            }
                            if placed.ends_with_newline {
                                line += 1;
                            }
                        }

                        if let Some(r) = &reveal {
                            let a = output.galley.pos_from_cursor(CCursor::new(r.start));
                            let target = a.translate(origin).expand2(vec2(0.0, row_h * 2.0));
                            ui.scroll_to_rect(target, Some(Align::Center));
                        }

                        let response = &output.response.response;
                        let cursor = output.cursor_range.map(|r| r.primary.index.0);

                        // Tabuladores y sangría automática.
                        let mut cursor_after = cursor;
                        if response.changed()
                            && let Some(c) = cursor
                        {
                            let indented = match lang {
                                Lang::Python => auto_indent(&before, &doc.text, c),
                                Lang::Json => auto_indent_json(&before, &doc.text, c),
                                Lang::Text => None,
                            };
                            if let Some((text, new_cursor)) = indented {
                                doc.text = text;
                                set_cursor(ui.ctx(), id, new_cursor..new_cursor);
                                cursor_after = Some(new_cursor);
                            }
                        }

                        // Autocompletado.
                        if lang == Lang::Python
                            && let Some(c) = cursor_after
                        {
                            let typed =
                                response.changed() && typed_word_char(&before, &doc.text, c);
                            if typed || force_complete {
                                let items = completions(&api, &doc.text, c, force_complete);
                                let start = completion_context(&doc.text, c).2;
                                let at = output.galley.pos_from_cursor(CCursor::new(c));
                                completion_update = Some((!items.is_empty()).then(|| Completion {
                                    items,
                                    selected: 0,
                                    start,
                                    cursor: c,
                                    anchor: at.translate(origin).left_bottom() + vec2(0.0, 2.0),
                                }));
                            } else if response.changed()
                                || self.completion.as_ref().is_some_and(|k| k.cursor != c)
                            {
                                completion_update = Some(None);
                            }
                        }

                        // Ctrl+clic: ir a la definición.
                        if response.clicked() && ui.input(|i| i.modifiers.command) {
                            def_click = cursor;
                        }

                        // Ayuda de la API al pasar el ratón por encima.
                        if lang == Lang::Python
                            && response.hovered()
                            && let Some(pos) = ui.input(|i| i.pointer.hover_pos())
                        {
                            let at = output.galley.cursor_from_pos(pos - origin.to_pos2());
                            if let Some(help) = hover_help(&api, &doc.text, at.index.0) {
                                response.clone().on_hover_ui_at_pointer(|ui| {
                                    ui.label(
                                        RichText::new(help.0).monospace().color(theme::accent()),
                                    );
                                    if !help.1.is_empty() {
                                        ui.label(help.1);
                                    }
                                });
                            }
                        }
                    });
                });
        });

        // Soltar sonidos, prefabs o imágenes desde el árbol inserta código listo.
        if lang == Lang::Python
            && let Some(payload) = egui::DragAndDrop::payload::<DragPayload>(&ctx)
            && matches!(
                payload.as_ref(),
                DragPayload::Sound(_) | DragPayload::Prefab(_) | DragPayload::Image(_)
            )
            && let Some(pointer) = ctx.pointer_interact_pos()
            && ui.min_rect().contains(pointer)
        {
            ui.painter().rect_stroke(
                ui.min_rect(),
                6.0,
                Stroke::new(2.0, theme::cyan()),
                egui::StrokeKind::Inside,
            );
            if ui.input(|inp| inp.pointer.any_released())
                && let Some(dropped) = egui::DragAndDrop::take_payload::<DragPayload>(&ctx)
            {
                let (snippet, imp) = match dropped.as_ref() {
                    DragPayload::Sound(rel) => (format!("Audio.play(\"{rel}\")"), Some("Audio")),
                    DragPayload::Prefab(name) => (
                        format!("Scene.spawn(\"{name}\", self.position)"),
                        Some("Scene"),
                    ),
                    DragPayload::Image(rel) => (format!("\"{rel}\""), None),
                    DragPayload::Script(_) => (String::new(), None),
                };
                if !snippet.is_empty() {
                    let cursor = TextEditState::load(&ctx, id)
                        .and_then(|s| s.cursor.char_range())
                        .map_or_else(|| doc.text.chars().count(), |r| r.primary.index.0);
                    let byte = char_to_byte(&doc.text, cursor);
                    doc.text.insert_str(byte, &snippet);
                    if let Some(sym) = imp {
                        doc.text = recipes::ensure_motor_imports(&doc.text, &[sym]);
                    }
                    doc.changed_at = Instant::now();
                    status.live(format!("Insertado {snippet}"));
                }
            }
        }

        if doc.text != before {
            doc.changed_at = Instant::now();
            // El error del juego desaparece en cuanto se edita su línea.
            if let Some(line) = doc.error_line
                && before.split('\n').nth(line - 1) != doc.text.split('\n').nth(line - 1)
            {
                doc.error_line = None;
            }
        }
        if let Some(update) = completion_update {
            self.completion = update;
        }
        if !focused {
            self.completion = None;
        }
        if let Some(at) = def_click {
            goto_definition(
                &mut self.docs,
                i,
                at,
                root,
                files,
                &api,
                status,
                &mut self.current,
            );
        }
        self.completion_popup(&ctx, i, id);
    }

    fn completion_popup(&mut self, ctx: &egui::Context, i: usize, id: Id) {
        let Some(c) = &mut self.completion else {
            return;
        };
        let mut clicked = None;
        egui::Area::new(id.with("completar"))
            .order(egui::Order::Foreground)
            .fixed_pos(c.anchor)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_min_width(260.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let first = c.selected.saturating_sub(9);
                    for (n, item) in c.items.iter().enumerate().skip(first).take(10) {
                        let selected = n == c.selected;
                        let (icon, color) = match item.kind {
                            MemberKind::Method => ("ƒ", Color32::from_rgb(0xc7, 0x9b, 0xff)),
                            MemberKind::Field => ("●", Color32::from_rgb(0x7e, 0xc8, 0xff)),
                            MemberKind::Class => ("◆", theme::accent()),
                            MemberKind::Python => ("·", theme::dim()),
                            MemberKind::Local => ("○", theme::text()),
                        };
                        let r = ui
                            .horizontal(|ui| {
                                ui.label(RichText::new(icon).monospace().color(color));
                                let name = RichText::new(&item.name).monospace();
                                ui.label(if selected {
                                    name.strong().color(Color32::WHITE)
                                } else {
                                    name
                                });
                                ui.label(
                                    RichText::new(&item.signature)
                                        .monospace()
                                        .small()
                                        .color(theme::dim()),
                                );
                            })
                            .response;
                        if selected {
                            ui.painter().rect_filled(
                                r.rect.expand(1.0),
                                2.0,
                                theme::accent().gamma_multiply(0.15),
                            );
                        }
                        if ui
                            .interact(r.rect, id.with(("item", n)), Sense::click())
                            .clicked()
                        {
                            clicked = Some(n);
                        }
                    }
                    let item = &c.items[c.selected];
                    if !item.doc.is_empty() {
                        ui.separator();
                        ui.set_max_width(420.0);
                        ui.label(RichText::new(&item.doc).small());
                    }
                    ui.label(
                        RichText::new("Enter o Tab: completar · Esc: cerrar")
                            .small()
                            .color(theme::dim()),
                    );
                });
            });
        if let Some(n) = clicked {
            let c = self.completion.take().expect("abierta");
            let doc = &mut self.docs[i];
            let item = &c.items[n];
            let (text, cursor) = apply_completion(&doc.text, c.start, c.cursor, item);
            doc.text = text;
            doc.changed_at = Instant::now();
            set_cursor(ctx, id, cursor..cursor);
            ctx.memory_mut(|m| m.request_focus(id));
        }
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
                    .color(theme::dim()),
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

impl CodeTab {
    /// Panel de un prefab: vista previa y editor visual de componentes.
    fn prefab_panel(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        ui.add_space(6.0);
        ui.heading("Prefab (Visual)");
        let mut value: serde_json::Value = match serde_json::from_str(&self.docs[i].text) {
            Ok(v) => v,
            Err(_) => {
                ui.label(
                    RichText::new("Corrige el JSON para ver el prefab.").color(theme::warning()),
                );
                return;
            }
        };
        // Vista previa.
        let sprite = value.pointer("/componentes/sprite");
        let size = 96.0;
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), size + 8.0), Sense::hover());
        let frame_rect = Rect::from_center_size(rect.center(), vec2(size, size) + vec2(8.0, 8.0));
        ui.painter().rect_filled(frame_rect, 6.0, theme::editor());
        if let Some(image) = sprite
            .and_then(|s| s.get("imagen"))
            .and_then(|v| v.as_str())
        {
            if let Some((tex, [w, h])) = self.preview(ui.ctx(), root, image) {
                let frame = sprite
                    .and_then(|s| s.get("cuadro"))
                    .and_then(|v| v.as_array())
                    .and_then(|a| Some([a.first()?.as_u64()? as f32, a.get(1)?.as_u64()? as f32]))
                    .unwrap_or([w as f32, h as f32]);
                let uv =
                    Rect::from_min_size(Pos2::ZERO, vec2(frame[0] / w as f32, frame[1] / h as f32));
                let scale = (size / frame[0].max(frame[1])).floor().max(1.0);
                let dst =
                    Rect::from_center_size(frame_rect.center(), vec2(frame[0], frame[1]) * scale);
                ui.painter().image(tex, dst, uv, Color32::WHITE);
            } else {
                ui.painter().text(
                    frame_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "no existe la imagen",
                    FontId::proportional(12.0),
                    theme::error(),
                );
            }
        } else if let Some(sprite) = sprite {
            let color = sprite
                .get("color")
                .and_then(|v| v.as_str())
                .and_then(crate::project::parse_hex)
                .unwrap_or([255, 255, 255, 255]);
            let round = sprite.get("forma").and_then(|v| v.as_str()) == Some("circulo");
            let c = Color32::from_rgba_unmultiplied(color[0], color[1], color[2], color[3]);
            if round {
                ui.painter()
                    .circle_filled(frame_rect.center(), size * 0.3, c);
            } else {
                ui.painter().rect_filled(
                    Rect::from_center_size(frame_rect.center(), vec2(size, size) * 0.6),
                    2.0,
                    c,
                );
            }
        } else {
            ui.painter().text(
                frame_rect.center(),
                egui::Align2::CENTER_CENTER,
                "sin sprite\n(invisible)",
                FontId::proportional(12.0),
                theme::dim(),
            );
        }
        if let Some(base) = value.get("prefab").and_then(|v| v.as_str()) {
            ui.label(
                RichText::new(format!(
                    "Basado en el prefab «{base}»: hereda sus componentes."
                ))
                .small()
                .color(theme::dim()),
            );
        }

        ui.add_space(4.0);
        let prefab_rel = self.docs[i].rel.clone();
        let stem = prefab_rel
            .trim_start_matches("prefabs/")
            .trim_end_matches(".json")
            .to_owned();
        let mut comps = value
            .get("componentes")
            .and_then(|c| c.as_object())
            .cloned()
            .unwrap_or_default();
        let inherited_name = value.get("prefab").and_then(|v| v.as_str()).map(str::to_owned);
        let inherited_comps = inherited_name
            .as_deref()
            .map(|base| inspector::resolve_prefab_components(root, base));
        let inherited = inherited_name
            .as_deref()
            .zip(inherited_comps.as_ref())
            .map(|(name, comps)| inspector::InheritedPrefab { name, comps });

        let (changed, action) = inspector::visual_components_ui(
            ui,
            root,
            &mut comps,
            inherited,
            &stem,
            files,
            &mut self.new_tag_buf,
        );
        if changed {
            if let Some(map) = value.as_object_mut() {
                map.insert("componentes".to_owned(), serde_json::Value::Object(comps));
            }
            let doc = &mut self.docs[i];
            doc.text = format!("{}\n", crate::json_fmt::to_pretty(&value));
            doc.changed_at = Instant::now();
        }
        if let Some(act) = action {
            match act {
                InspectorAction::OpenScript(rel) => {
                    if let Err(e) = self.open(root, &rel) {
                        status.error(e);
                    }
                }
                InspectorAction::CreateScript {
                    stem,
                    template_kind,
                } => {
                    self.create_script_for_prefab = Some((prefab_rel, stem, template_kind));
                }
            }
        }
    }

    fn preview(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        rel: &str,
    ) -> Option<(egui::TextureId, [u32; 2])> {
        let path = full(root, rel);
        let now = mtime(&path);
        let stale = match self.previews.get(rel) {
            Some(Some((_, t))) => *t != now,
            Some(None) => false,
            None => true,
        };
        if stale {
            let loaded = crate::pixels::PixelImage::load(&path).ok().map(|img| {
                let color = egui::ColorImage::from_rgba_unmultiplied(
                    [img.width as usize, img.height as usize],
                    &img.as_bytes(),
                );
                (
                    ctx.load_texture(
                        format!("prefab:{rel}"),
                        color,
                        egui::TextureOptions::NEAREST,
                    ),
                    now,
                )
            });
            self.previews.insert(rel.to_owned(), loaded);
        }
        self.previews
            .get(rel)
            .and_then(Option::as_ref)
            .map(|(t, _)| (t.id(), [t.resolution()[0] as u32, t.resolution()[1] as u32]))
    }
}

fn editor_id(rel: &str) -> Id {
    Id::unique(("codigo", rel))
}

fn set_cursor(ctx: &egui::Context, id: Id, range: Range<usize>) {
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(range.start),
        CCursor::new(range.end),
    )));
    state.store(ctx, id);
}

/// Línea ondulada bajo un error.
fn squiggle(painter: &egui::Painter, x0: f32, x1: f32, y: f32, color: Color32) {
    let mut points = Vec::new();
    let mut x = x0;
    let mut up = true;
    while x < x1 {
        points.push(egui::pos2(x, if up { y - 1.5 } else { y + 1.0 }));
        x += 3.0;
        up = !up;
    }
    points.push(egui::pos2(x1, y));
    painter.add(egui::Shape::line(points, Stroke::new(1.2, color)));
}

/// Construye el texto coloreado (con las coincidencias de la búsqueda marcadas).
fn layout_job(text: &str, font: &FontId, lang: Lang, highlights: &[Range<usize>]) -> LayoutJob {
    let tokens = match lang {
        Lang::Python => tokenize(text),
        Lang::Json => tokenize_json(text),
        Lang::Text => vec![(0..text.len(), crate::highlight::Kind::Plain)],
    };
    let mut job = LayoutJob::default();
    let found = theme::accent().gamma_multiply(0.35);
    for (range, kind) in tokens {
        let color = theme::token_color(kind);
        // Partir el trozo donde empiezan o acaban las coincidencias.
        let mut cuts = vec![range.start, range.end];
        for h in highlights {
            for c in [h.start, h.end] {
                if c > range.start && c < range.end {
                    cuts.push(c);
                }
            }
        }
        cuts.sort_unstable();
        cuts.dedup();
        for w in cuts.windows(2) {
            let (a, b) = (w[0], w[1]);
            let mut format = TextFormat::simple(font.clone(), color);
            if highlights.iter().any(|h| h.start <= a && b <= h.end) {
                format.background = found;
            }
            job.append(&text[a..b], 0.0, format);
        }
    }
    job.wrap.max_width = f32::INFINITY;
    job
}

/// Rangos (en bytes) donde aparece `query` (sin distinguir mayúsculas).
fn find_matches(text: &str, query: &str) -> Vec<Range<usize>> {
    if query.is_empty() {
        return Vec::new();
    }
    let lower_text = text.to_lowercase();
    let lower_query = query.to_lowercase();
    // Si pasar a minúsculas cambia longitudes (raro), buscar tal cual.
    let (hay, needle) = if lower_text.len() == text.len() {
        (lower_text.as_str(), lower_query.as_str())
    } else {
        (text, query)
    };
    hay.match_indices(needle)
        .map(|(at, m)| at..at + m.len())
        .collect()
}

fn replace_matches(text: &str, matches: &[Range<usize>], with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for m in matches {
        out.push_str(&text[last..m.start]);
        out.push_str(with);
        last = m.end;
    }
    out.push_str(&text[last..]);
    out
}

/// Comenta o descomenta las líneas de la selección.
fn comment_selection(ctx: &egui::Context, id: Id, doc: &mut CodeDoc) {
    let Some(range) = TextEditState::load(ctx, id).and_then(|s| s.cursor.char_range()) else {
        return;
    };
    let r = range.as_sorted_char_range();
    let (text, sel) = toggle_comment(&doc.text, r.start.0, r.end.0);
    doc.text = text;
    doc.changed_at = Instant::now();
    set_cursor(ctx, id, sel);
}

/// Comenta (`# `) o descomenta las líneas entre los caracteres `a` y `b`.
/// Devuelve el texto nuevo y la selección que cubre esas líneas.
fn toggle_comment(text: &str, a: usize, b: usize) -> (String, Range<usize>) {
    let lines: Vec<&str> = text.split('\n').collect();
    let line_of = |c: usize| {
        let byte = char_to_byte(text, c);
        text[..byte].matches('\n').count()
    };
    let first = line_of(a);
    let mut last = line_of(b);
    // Una selección que acaba al principio de una línea no la incluye.
    if b > a && last > first && line_start_char(text, last + 1) == b {
        last -= 1;
    }
    let chosen = &lines[first..=last];
    let uncomment = chosen
        .iter()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.trim_start().starts_with('#'));
    let indent = chosen
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    let mut out: Vec<String> = lines.iter().map(|l| (*l).to_owned()).collect();
    for line in &mut out[first..=last] {
        if line.trim().is_empty() {
            continue;
        }
        if uncomment {
            let lead = line.len() - line.trim_start().len();
            let rest = &line[lead + 1..];
            let rest = rest.strip_prefix(' ').unwrap_or(rest);
            *line = format!("{}{}", &line[..lead], rest);
        } else {
            line.insert_str(indent, "# ");
        }
    }
    let text = out.join("\n");
    let start = line_start_char(&text, first + 1);
    let end = start
        + out[first..=last]
            .iter()
            .map(|l| l.chars().count() + 1)
            .sum::<usize>()
        - 1;
    (text, start..end)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// ¿Lo último que cambió fue escribir una letra o un punto?
fn typed_word_char(before: &str, after: &str, cursor: usize) -> bool {
    after.chars().count() == before.chars().count() + 1
        && cursor > 0
        && after
            .chars()
            .nth(cursor - 1)
            .is_some_and(|c| is_word_char(c) || c == '.')
}

/// Lo que se está escribiendo en `cursor`: `(objeto antes del punto, prefijo, inicio)`.
/// `self.entity.pos|` → `(Some("self.entity"), "pos", …)`.
fn completion_context(text: &str, cursor: usize) -> (Option<String>, String, usize) {
    let chars: Vec<char> = text.chars().take(cursor).collect();
    let mut start = chars.len();
    while start > 0 && is_word_char(chars[start - 1]) {
        start -= 1;
    }
    let prefix: String = chars[start..].iter().collect();
    if start == 0 || chars[start - 1] != '.' {
        return (None, prefix, start);
    }
    let mut obj_start = start - 1;
    while obj_start > 0 && (is_word_char(chars[obj_start - 1]) || chars[obj_start - 1] == '.') {
        obj_start -= 1;
    }
    let object: String = chars[obj_start..start - 1].iter().collect();
    (Some(object), prefix, start)
}

/// Sugerencias para lo que hay en `cursor`.
fn completions(api: &Api, text: &str, cursor: usize, forced: bool) -> Vec<Member> {
    let (object, prefix, _) = completion_context(text, cursor);
    // No completar dentro de comentarios ni textos.
    let byte = char_to_byte(text, cursor);
    let inside = tokenize(text).into_iter().any(|(r, k)| {
        let closed_string = k == crate::highlight::Kind::String
            && r.len() >= 2
            && text[r.clone()].ends_with(['"', '\'']);
        matches!(
            k,
            crate::highlight::Kind::Comment | crate::highlight::Kind::String
        ) && r.start < byte
            && (byte < r.end || (byte == r.end && !closed_string))
    });
    if inside {
        return Vec::new();
    }
    let mut pool: Vec<Member> = match &object {
        Some(obj) => {
            let key = if obj.ends_with(".entity") {
                "entity"
            } else {
                obj.as_str()
            };
            let mut members = api
                .members_of(key)
                .map(<[Member]>::to_vec)
                .unwrap_or_default();
            if obj == "self" {
                members.extend(self_attributes(text));
            }
            members
        }
        None => {
            if prefix.chars().count() < 2 && !forced {
                return Vec::new();
            }
            let mut all = api.top_level();
            all.extend(KEYWORDS.iter().chain(BUILTINS).map(|w| Member {
                name: (*w).to_owned(),
                kind: MemberKind::Python,
                signature: String::new(),
                doc: String::new(),
            }));
            all.extend(["self", "True", "False", "None"].iter().map(|w| Member {
                name: (*w).to_owned(),
                kind: MemberKind::Python,
                signature: String::new(),
                doc: String::new(),
            }));
            all.extend(local_words(text, &prefix));
            all
        }
    };
    let lower = prefix.to_lowercase();
    pool.retain(|m| m.name.to_lowercase().starts_with(&lower) && m.name != prefix);
    pool.sort_by(|a, b| {
        let ka = (
            !a.name.starts_with(&prefix),
            a.name.starts_with('_'),
            a.name.to_lowercase(),
        );
        let kb = (
            !b.name.starts_with(&prefix),
            b.name.starts_with('_'),
            b.name.to_lowercase(),
        );
        ka.cmp(&kb)
    });
    pool.dedup_by(|a, b| a.name == b.name);
    pool.truncate(40);
    pool
}

/// `self.algo = ...` y los campos de clase del archivo.
fn self_attributes(text: &str) -> Vec<Member> {
    let mut names: Vec<String> = Vec::new();
    for (at, _) in text.match_indices("self.") {
        let rest = &text[at + 5..];
        let name: String = rest.chars().take_while(|c| is_word_char(*c)).collect();
        let after = rest[name.len()..].trim_start();
        if !name.is_empty() && after.starts_with('=') && !after.starts_with("==") {
            names.push(name);
        }
    }
    for line in text.lines() {
        // Campos y métodos de la clase: sangría de 4 espacios.
        if let Some(rest) = line.strip_prefix("    ")
            && !rest.starts_with(' ')
        {
            let rest = rest.strip_prefix("def ").unwrap_or(rest);
            let name: String = rest.chars().take_while(|c| is_word_char(*c)).collect();
            if !name.is_empty() && !KEYWORDS.contains(&name.as_str()) {
                names.push(name);
            }
        }
    }
    names.sort();
    names.dedup();
    names
        .into_iter()
        .map(|name| Member {
            name,
            kind: MemberKind::Local,
            signature: String::new(),
            doc: String::new(),
        })
        .collect()
}

/// Palabras del archivo que empiezan igual (variables, funciones...).
fn local_words(text: &str, prefix: &str) -> Vec<Member> {
    let mut words: Vec<&str> = text
        .split(|c: char| !is_word_char(c))
        .filter(|w| {
            w.len() >= 3 && w.starts_with(prefix) && !w.starts_with(|c: char| c.is_ascii_digit())
        })
        .collect();
    words.sort_unstable();
    words.dedup();
    words
        .into_iter()
        .map(|w| Member {
            name: w.to_owned(),
            kind: MemberKind::Local,
            signature: String::new(),
            doc: String::new(),
        })
        .collect()
}

/// Escribe `item` en lugar de lo que había entre `start` y `cursor`.
/// Los métodos llevan `()`: el cursor queda dentro si tienen parámetros.
fn apply_completion(text: &str, start: usize, cursor: usize, item: &Member) -> (String, usize) {
    let a = char_to_byte(text, start);
    let b = char_to_byte(text, cursor.max(start));
    // Si justo después sigue una palabra (se completó a mitad), se sustituye entera.
    let tail_len = text[b..]
        .chars()
        .take_while(|c| is_word_char(*c))
        .map(char::len_utf8)
        .sum::<usize>();
    let mut insert = item.name.clone();
    let mut cursor_offset = insert.chars().count();
    let next = text[b + tail_len..].chars().next();
    if item.kind == MemberKind::Method && next != Some('(') {
        let no_args = item.signature.starts_with("()");
        insert.push_str("()");
        cursor_offset += if no_args { 2 } else { 1 };
    }
    let mut out = String::with_capacity(text.len() + insert.len());
    out.push_str(&text[..a]);
    out.push_str(&insert);
    out.push_str(&text[b + tail_len..]);
    (out, start + cursor_offset)
}

/// La palabra en el carácter `at` y lo que va antes del punto (si hay).
fn word_at(text: &str, at: usize) -> Option<(Option<String>, String)> {
    let chars: Vec<char> = text.chars().collect();
    let at = at.min(chars.len());
    let mut start = at;
    while start > 0 && is_word_char(chars[start - 1]) {
        start -= 1;
    }
    let mut end = at;
    while end < chars.len() && is_word_char(chars[end]) {
        end += 1;
    }
    if start == end {
        return None;
    }
    let word: String = chars[start..end].iter().collect();
    let before: String = chars[..start].iter().collect();
    let object = completion_context(&before, start).0;
    Some((object, word))
}

/// Ayuda para la palabra en `at`: `(firma, documentación)`.
fn hover_help(api: &Api, text: &str, at: usize) -> Option<(String, String)> {
    let (object, word) = word_at(text, at)?;
    if let Some(obj) = object {
        let key = if obj.ends_with(".entity") {
            "entity"
        } else {
            obj.as_str()
        };
        let m = api.members_of(key)?.iter().find(|m| m.name == word)?;
        return Some((format!("{obj}.{}{}", m.name, m.signature), m.doc.clone()));
    }
    if let Some(class) = api.globals.get(&word) {
        let n = api.classes.get(class).map_or(0, Vec::len);
        return Some((
            word.clone(),
            format!(
                "Objeto de motor con {n} funciones y propiedades. Escribe «{word}.» para verlas."
            ),
        ));
    }
    if api.classes.contains_key(&word) && !word.starts_with('_') {
        return Some((format!("class {word}"), String::new()));
    }
    None
}

/// Línea (desde 1) donde se define `name` en `text` (`def name`, `class name`).
fn find_definition(text: &str, name: &str) -> Option<usize> {
    text.lines()
        .position(|l| {
            let t = l.trim_start();
            ["def ", "class "].iter().any(|kw| {
                t.strip_prefix(kw).is_some_and(|rest| {
                    rest.starts_with(name) && !rest[name.len()..].starts_with(is_word_char)
                })
            })
        })
        .map(|i| i + 1)
}

/// F12 / Ctrl+clic: abre la definición de la palabra en `at`.
#[allow(clippy::too_many_arguments)]
fn goto_definition(
    docs: &mut Vec<CodeDoc>,
    i: usize,
    at: usize,
    root: &Path,
    files: &ProjectFiles,
    api: &Api,
    status: &mut Status,
    current: &mut Option<String>,
) {
    let Some((_, word)) = word_at(&docs[i].text, at) else {
        return;
    };
    if let Some(line) = find_definition(&docs[i].text, &word) {
        let s = line_start_char(&docs[i].text, line);
        docs[i].reveal = Some(s..s);
        return;
    }
    for rel in &files.scripts {
        let text = match docs.iter().find(|d| &d.rel == rel) {
            Some(d) => d.text.clone(),
            None => std::fs::read_to_string(full(root, rel)).unwrap_or_default(),
        };
        if let Some(line) = find_definition(&text, &word) {
            let s = line_start_char(&text, line);
            if !docs.iter().any(|d| &d.rel == rel) {
                docs.push(CodeDoc {
                    rel: rel.clone(),
                    lang: Lang::of(rel),
                    saved: text.clone(),
                    text,
                    error_line: None,
                    problems: Vec::new(),
                    checked: None,
                    changed_at: Instant::now() - Duration::from_secs(10),
                    reveal: None,
                    mtime: mtime(&full(root, rel)),
                });
            }
            if let Some(d) = docs.iter_mut().find(|d| &d.rel == rel) {
                d.reveal = Some(s..s);
            }
            *current = Some(rel.clone());
            status.ok(format!("{word}: {rel}, línea {line}"));
            return;
        }
    }
    if let Some((sig, doc)) = hover_help(api, &docs[i].text, at) {
        status.ok(format!("{sig} — {doc} (es parte de motor)"));
    } else {
        status.error(format!("no se encontró dónde se define «{word}»"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api() -> Api {
        Api::parse(
            "class Entity:\n    position: Vec2\n    def destroy(self) -> None: ...\n\nclass Script:\n    @property\n    def entity(self) -> Entity: ...\n    velocity: Vec2\n\nclass _Input:\n    def vector(self) -> Vec2:\n        \"\"\"Dirección.\"\"\"\n    def key_down(self, key: str) -> bool: ...\n\nInput: _Input\n",
        )
    }

    fn names(items: &[Member]) -> Vec<&str> {
        items.iter().map(|m| m.name.as_str()).collect()
    }

    #[test]
    fn contexto_y_sugerencias() {
        assert_eq!(
            completion_context("x = self.entity.pos", 19),
            (Some("self.entity".to_owned()), "pos".to_owned(), 16)
        );
        assert_eq!(completion_context("vel", 3), (None, "vel".to_owned(), 0));
        let api = api();
        let code = "class A(Script):\n    vida = 3\n    def on_start(self):\n        self.monedas = 0\n        Input.\n";
        let at = code.find("Input.").unwrap() + 6;
        assert_eq!(
            names(&completions(&api, code, at, false)),
            ["key_down", "vector"]
        );
        let at = code.find("self.monedas").unwrap() + 5;
        let items = completions(&api, code, at, false);
        assert!(names(&items).contains(&"monedas"), "{:?}", names(&items));
        assert!(names(&items).contains(&"vida"));
        assert!(names(&items).contains(&"velocity"));
        // Palabras sueltas: API, Python y el propio archivo.
        let items = completions(&api, "mon = 1\nIn", 10, false);
        assert_eq!(names(&items), ["Input", "in", "int"]);
        // Nada dentro de textos o comentarios.
        assert!(completions(&api, "# Input.", 8, false).is_empty());
        assert!(completions(&api, "x = \"Input.", 11, false).is_empty());
    }

    #[test]
    fn completar_metodos() {
        let api = api();
        let vector = &api.members_of("Input").unwrap()[0];
        let (text, cursor) = apply_completion("d = Input.ve\n", 10, 12, vector);
        assert_eq!(text, "d = Input.vector()\n");
        assert_eq!(cursor, 18, "sin parámetros: el cursor queda después de ()");
        let key_down = &api.members_of("Input").unwrap()[1];
        let (text, cursor) = apply_completion("Input.k", 6, 7, key_down);
        assert_eq!(text, "Input.key_down()");
        assert_eq!(cursor, 15, "con parámetros: dentro de los paréntesis");
    }

    #[test]
    fn comentar_y_descomentar() {
        let code = "def f():\n    x = 1\n\n    y = 2\nz = 3";
        let (text, sel) = toggle_comment(code, 10, 26);
        assert_eq!(text, "def f():\n    # x = 1\n\n    # y = 2\nz = 3");
        assert_eq!(
            &text.chars().collect::<Vec<_>>()[sel.clone()]
                .iter()
                .collect::<String>(),
            "    # x = 1\n\n    # y = 2"
        );
        let (back, _) = toggle_comment(&text, sel.start, sel.end);
        assert_eq!(back, code);
    }

    #[test]
    fn buscar_reemplazar_y_definiciones() {
        let text = "Vida = 1\nvida += 1\n";
        let m = find_matches(text, "vida");
        assert_eq!(m.len(), 2);
        assert_eq!(
            replace_matches(text, &m, "salud"),
            "salud = 1\nsalud += 1\n"
        );
        let code = "class Limo(Script):\n    def perseguir(self):\n        pass\n    def perseguir_mas(self):\n        pass\n";
        assert_eq!(find_definition(code, "perseguir"), Some(2));
        assert_eq!(find_definition(code, "Limo"), Some(1));
        assert_eq!(find_definition(code, "nada"), None);
        assert_eq!(
            word_at("x = Input.vector()", 12),
            Some((Some("Input".to_owned()), "vector".to_owned()))
        );
        let api = api();
        let help = hover_help(&api, "Input.vector()", 8).unwrap();
        assert_eq!(
            help,
            ("Input.vector() -> Vec2".to_owned(), "Dirección.".to_owned())
        );
    }
}
