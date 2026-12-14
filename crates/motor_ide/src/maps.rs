//! Pestaña de mapas: pintar el tilemap de una escena con su leyenda.

use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

use eframe::egui::{
    self, Align2, Color32, ColorImage, FontId, Id, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    TextureHandle, TextureOptions, pos2, vec2,
};

use serde_json::{Value, json};

use crate::history::History;
use crate::icons::{self, Icon};
use crate::json_fmt;
use crate::pixels::PixelImage;
use crate::project::{self, PrefabLook, ProjectFiles, full, valid_name};
use crate::status::Status;
use crate::theme;
use crate::tilemap::{EMPTY, LegendEntry, SceneDoc};

/// Herramienta del editor de mapas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MapTool {
    Brush,
    Fill,
    Eraser,
    /// Seleccionar y mover las entidades sueltas.
    Select,
}

struct MapDoc {
    rel: String,
    doc: SceneDoc,
    saved: SceneDoc,
    history: History<SceneDoc>,
    stroke: Option<SceneDoc>,
    mtime: Option<SystemTime>,
    zoom: Option<f32>,
}

impl MapDoc {
    fn dirty(&self) -> bool {
        self.doc != self.saved
    }
}

struct NewScene {
    name: String,
    image: String,
    tile: [u32; 2],
    size: [usize; 2],
}

/// Textura cargada de una imagen del proyecto.
struct Tex {
    handle: TextureHandle,
    size: [u32; 2],
    mtime: Option<SystemTime>,
}

/// Estado de la pestaña de mapas.
pub struct MapTab {
    docs: Vec<MapDoc>,
    current: Option<String>,
    selected: char,
    tool: MapTool,
    show_grid: bool,
    textures: HashMap<String, Option<Tex>>,
    looks: HashMap<String, PrefabLook>,
    new_scene: Option<NewScene>,
    resize: Option<[usize; 2]>,
    /// Escena que el usuario quiere probar (la recoge la aplicación).
    pub run_request: Option<String>,
    /// Entidad suelta seleccionada (índice en entidades).
    entity: Option<usize>,
    /// Arrastrando una entidad: (índice, distancia del puntero a su centro).
    dragging: Option<(usize, egui::Vec2)>,
    /// Texto de los componentes de la entidad seleccionada.
    comp_text: String,
    /// Para qué entidad (escena, índice, huella) es comp_text.
    comp_for: Option<(String, usize, String)>,
    comp_error: Option<String>,
}

impl Default for MapTab {
    fn default() -> Self {
        Self {
            docs: Vec::new(),
            current: None,
            selected: '#',
            tool: MapTool::Brush,
            show_grid: true,
            textures: HashMap::new(),
            looks: HashMap::new(),
            new_scene: None,
            resize: None,
            run_request: None,
            entity: None,
            dragging: None,
            comp_text: String::new(),
            comp_for: None,
            comp_error: None,
        }
    }
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn read_scene(root: &Path, rel: &str) -> Result<SceneDoc, String> {
    let text = std::fs::read_to_string(full(root, rel))
        .map_err(|e| format!("no se pudo abrir {rel}: {e}"))?;
    let value = serde_json::from_str(&text).map_err(|e| format!("{rel} no es JSON válido: {e}"))?;
    SceneDoc::from_value(value).map_err(|e| format!("{rel}: {e}"))
}

impl MapTab {
    /// Abre (o pasa a) una escena.
    pub fn open(&mut self, root: &Path, rel: &str) -> Result<(), String> {
        if !self.docs.iter().any(|d| d.rel == rel) {
            let doc = read_scene(root, rel)?;
            if let Some(first) = doc.legend.first() {
                self.selected = first.key;
            }
            self.docs.push(MapDoc {
                rel: rel.to_owned(),
                saved: doc.clone(),
                doc,
                history: History::new(200),
                stroke: None,
                mtime: mtime(&full(root, rel)),
                zoom: None,
            });
        }
        self.current = Some(rel.to_owned());
        Ok(())
    }

    /// Escenas con cambios sin guardar.
    pub fn dirty_files(&self) -> Vec<String> {
        self.docs
            .iter()
            .filter(|d| d.dirty())
            .map(|d| d.rel.clone())
            .collect()
    }

    fn save(&mut self, root: &Path, rel: &str) -> Result<String, String> {
        let d = self
            .docs
            .iter_mut()
            .find(|d| d.rel == rel)
            .ok_or("escena no abierta")?;
        let unknown = d.doc.unknown_keys();
        let path = full(root, rel);
        std::fs::write(&path, json_fmt::to_pretty(&d.doc.to_value()))
            .map_err(|e| format!("no se pudo guardar {rel}: {e}"))?;
        d.doc.value = d.doc.to_value();
        d.saved = d.doc.clone();
        d.mtime = mtime(&path);
        if unknown.is_empty() {
            Ok(format!("Guardada {rel}"))
        } else {
            Err(format!(
                "Guardada {rel}, pero estos caracteres no están en la leyenda: {}",
                unknown
                    .iter()
                    .map(|c| format!("'{c}'"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
    }

    /// Guarda la escena actual.
    pub fn save_current(&mut self, root: &Path) -> Result<String, String> {
        let rel = self
            .current
            .clone()
            .ok_or("no hay ninguna escena abierta")?;
        self.save(root, &rel)
    }

    /// Guarda todas las escenas modificadas.
    pub fn save_all(&mut self, root: &Path) -> Result<usize, String> {
        let dirty = self.dirty_files();
        for rel in &dirty {
            self.save(root, rel)?;
        }
        Ok(dirty.len())
    }

    /// Recarga escenas e imágenes modificadas fuera de esta pestaña.
    pub fn reload_changed(&mut self, root: &Path) {
        for d in &mut self.docs {
            let now = mtime(&full(root, &d.rel));
            if now != d.mtime && !d.dirty() && d.stroke.is_none() {
                if let Ok(doc) = read_scene(root, &d.rel) {
                    d.saved = doc.clone();
                    d.doc = doc;
                }
                d.mtime = now;
            }
        }
        self.textures.retain(|rel, tex| match tex {
            Some(t) => mtime(&full(root, rel)) == t.mtime,
            None => false,
        });
        self.looks.clear();
    }

    fn texture(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        rel: &str,
    ) -> Option<(egui::TextureId, [u32; 2])> {
        let entry = self.textures.entry(rel.to_owned()).or_insert_with(|| {
            let path = full(root, rel);
            let img = PixelImage::load(&path).ok()?;
            let color = ColorImage::from_rgba_unmultiplied(
                [img.width as usize, img.height as usize],
                &img.as_bytes(),
            );
            Some(Tex {
                handle: ctx.load_texture(format!("mapa:{rel}"), color, TextureOptions::NEAREST),
                size: [img.width, img.height],
                mtime: mtime(&path),
            })
        });
        entry.as_ref().map(|t| (t.handle.id(), t.size))
    }

    fn look(&mut self, root: &Path, prefab: &str) -> PrefabLook {
        self.looks
            .entry(prefab.to_owned())
            .or_insert_with(|| project::prefab_look(root, prefab))
            .clone()
    }

    fn create_scene(&mut self, root: &Path, new: &NewScene) -> Result<String, String> {
        let name = new.name.trim();
        if !valid_name(name) {
            return Err("usa solo letras, números y _ para el nombre".to_owned());
        }
        let rel = format!("escenas/{name}.json");
        let path = full(root, &rel);
        if path.exists() {
            return Err(format!("{rel} ya existe"));
        }
        if new.image.is_empty() {
            return Err("elige una hoja de tiles (o crea una en la pestaña Sprites)".to_owned());
        }
        let doc = SceneDoc::new_scene(name, &new.image, new.tile, new.size[0], new.size[1]);
        std::fs::create_dir_all(path.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
        std::fs::write(&path, json_fmt::to_pretty(&doc.to_value())).map_err(|e| e.to_string())?;
        self.open(root, &rel)?;
        Ok(format!("Creada {rel}"))
    }

    /// Abre el diálogo "Nueva escena".
    pub fn ask_new_scene(&mut self, files: &ProjectFiles) {
        let image = files
            .images
            .iter()
            .find(|i| i.contains("tiles"))
            .or(files.images.first())
            .cloned()
            .unwrap_or_default();
        self.new_scene = Some(NewScene {
            name: String::new(),
            image,
            tile: [16, 16],
            size: [30, 17],
        });
    }

    /// Escena actual.
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Cierra una escena (si no tiene cambios o `force`). Devuelve si se cerró.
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
        }
        true
    }

    /// Archivos abiertos (para las pestañas) y si tienen cambios.
    pub fn open_files(&self) -> Vec<(String, bool)> {
        self.docs
            .iter()
            .map(|d| (d.rel.clone(), d.dirty()))
            .collect()
    }
    /// Cambia la ruta de una escena abierta (tras renombrarla).
    pub fn renamed(&mut self, from: &str, to: &str) {
        for doc in &mut self.docs {
            if doc.rel == from {
                doc.rel = to.to_owned();
            }
        }
        if self.current.as_deref() == Some(from) {
            self.current = Some(to.to_owned());
        }
    }

    /// Dibuja la pestaña.
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        let ctx = ui.ctx().clone();
        egui::Panel::left("map_files")
            .resizable(true)
            .default_size(230.0)
            .show(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.left_panel(ui, root, files, status));
            });

        let idx = self
            .current
            .as_ref()
            .and_then(|rel| self.docs.iter().position(|d| &d.rel == rel));

        if let Some(i) = idx {
            egui::Panel::right("map_legend")
                .resizable(false)
                .exact_size(280.0)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .show(ui, |ui| self.legend_panel(ui, i, root, files, status));
                });
        }

        egui::CentralPanel::default_margins().show(ui, |ui| {
            let Some(i) = idx else {
                ui.centered_and_justified(|ui| {
                    ui.label(
                        RichText::new("Elige una escena a la izquierda o crea una nueva.")
                            .color(theme::dim()),
                    );
                });
                return;
            };
            self.shortcuts(ui, i);
            let d = &self.docs[i];
            ui.horizontal(|ui| {
                ui.label(RichText::new(&d.rel).strong());
                ui.label(
                    RichText::new(format!("{}×{} celdas", d.doc.width(), d.doc.height()))
                        .color(theme::dim()),
                );
                if d.dirty() {
                    ui.label(RichText::new("● sin guardar").color(theme::warning()));
                }
                let unknown = d.doc.unknown_keys();
                if !unknown.is_empty() {
                    ui.label(
                        RichText::new(format!(
                            "⚠ sin leyenda: {}",
                            unknown.iter().collect::<String>()
                        ))
                        .color(theme::error()),
                    );
                }
            });
            self.canvas(ui, i, root);
        });

        self.dialogs(&ctx, root, files, status);
    }

    fn shortcuts(&mut self, ui: &mut egui::Ui, i: usize) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let d = &mut self.docs[i];
        ui.input_mut(|input| {
            use egui::{Key, Modifiers};
            if input.consume_key(Modifiers::COMMAND, Key::Z) {
                d.history.undo(&mut d.doc);
            }
            if input.consume_key(Modifiers::COMMAND, Key::Y)
                || input.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            {
                d.history.redo(&mut d.doc);
            }
            if input.consume_key(Modifiers::NONE, Key::B) {
                self.tool = MapTool::Brush;
            }
            if input.consume_key(Modifiers::NONE, Key::G) {
                self.tool = MapTool::Fill;
            }
            if input.consume_key(Modifiers::NONE, Key::E) {
                self.tool = MapTool::Eraser;
            }
            if input.consume_key(Modifiers::NONE, Key::V) {
                self.tool = MapTool::Select;
            }
            if self.tool == MapTool::Select
                && let Some(k) = self.entity
                && (input.consume_key(Modifiers::NONE, Key::Delete)
                    || input.consume_key(Modifiers::NONE, Key::Backspace))
            {
                let before = d.doc.clone();
                d.doc.remove_entity(k);
                d.history.record(before, &d.doc);
                self.entity = None;
            }
        });
    }

    fn left_panel(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        let Some(i) = self
            .current
            .as_ref()
            .and_then(|rel| self.docs.iter().position(|d| &d.rel == rel))
        else {
            ui.add_space(6.0);
            ui.label(
                RichText::new("Abre una escena desde el proyecto o crea una nueva.")
                    .color(theme::dim()),
            );
            if ui.button("+ Nueva escena").clicked() {
                self.ask_new_scene(files);
            }
            return;
        };
        ui.add_space(6.0);
        ui.heading("Escena");
        if self.docs[i].rel == files.start_scene {
            ui.label(
                RichText::new("⚑ escena inicial del juego")
                    .small()
                    .color(theme::accent()),
            );
        }
        let d = &mut self.docs[i];
        let before = d.doc.clone();

        ui.label("Nombre:");
        let mut name = d.doc.name();
        if ui
            .text_edit_singleline(&mut name)
            .accessible_name("Nombre de la escena")
            .changed()
        {
            d.doc.set_field("nombre", Some(name.into()));
        }

        let fondo = d
            .doc
            .value
            .get("fondo")
            .and_then(|v| v.as_str())
            .and_then(project::parse_hex);
        let mut has_bg = fondo.is_some();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut has_bg, "Color de fondo").changed() {
                d.doc.set_field("fondo", has_bg.then(|| "#1d2433".into()));
            }
            if let Some(c) = fondo {
                let mut c32 = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
                if ui.color_edit_button_srgba(&mut c32).changed() {
                    d.doc.set_field(
                        "fondo",
                        Some(project::to_hex(c32.to_srgba_unmultiplied()).into()),
                    );
                }
            }
        });

        ui.label("Hoja de tiles:");
        egui::ComboBox::from_id_salt("hoja_tiles")
            .selected_text(d.doc.image.trim_start_matches("imagenes/"))
            .width(200.0)
            .show_ui(ui, |ui| {
                for img in &files.images {
                    ui.selectable_value(
                        &mut d.doc.image,
                        img.clone(),
                        img.trim_start_matches("imagenes/"),
                    );
                }
            })
            .response
            .accessible_name("Hoja de tiles");
        ui.horizontal(|ui| {
            ui.label("Tile:");
            ui.add(egui::DragValue::new(&mut d.doc.tile[0]).range(1..=256))
                .accessible_name("Ancho del tile");
            ui.label("×");
            ui.add(egui::DragValue::new(&mut d.doc.tile[1]).range(1..=256))
                .accessible_name("Alto del tile");
            ui.label("px");
        });
        ui.horizontal(|ui| {
            ui.label(format!("Tamaño: {}×{}", d.doc.width(), d.doc.height()));
            if ui.button("Cambiar…").clicked() {
                self.resize = Some([d.doc.width(), d.doc.height()]);
            }
        });
        let others = d.doc.entity_count();
        if others > 0 {
            ui.label(
                RichText::new(format!(
                    "Además hay {others} entidad(es) fuera del mapa (en \"entidades\"); se conservan al guardar."
                ))
                .small()
                .color(theme::dim()),
            );
        }
        d.history.record(before, &d.doc);

        ui.separator();
        ui.checkbox(&mut self.show_grid, "Cuadrícula");
        let mut zoom = d.zoom.unwrap_or(2.0);
        if ui
            .add(
                egui::Slider::new(&mut zoom, 1.0..=6.0)
                    .step_by(0.5)
                    .text("zoom"),
            )
            .changed()
        {
            d.zoom = Some(zoom);
        }
        ui.add_space(6.0);
        let rel = d.rel.clone();
        let dirty = d.dirty();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(dirty, egui::Button::new("💾 Guardar"))
                .on_hover_text("Ctrl+S")
                .clicked()
            {
                status.report(self.save(root, &rel));
            }
            if ui
                .button("▶ Probar esta escena")
                .on_hover_text("Guarda todo y ejecuta el juego empezando en esta escena")
                .clicked()
            {
                self.run_request = Some(rel.clone());
            }
        });
    }

    fn legend_panel(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        let ctx = ui.ctx().clone();
        ui.add_space(6.0);
        ui.heading("Pincel");
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (tool, icon, tip) in [
                (MapTool::Brush, Icon::Pencil, "Pincel (B)"),
                (MapTool::Fill, Icon::Bucket, "Relleno (G)"),
                (MapTool::Eraser, Icon::Eraser, "Borrar (E · clic derecho)"),
                (MapTool::Select, Icon::Hand, "Mover entidades (V)"),
            ] {
                if icons::tool_button(ui, icon, self.tool == tool, tip).clicked() {
                    self.tool = tool;
                }
            }
            ui.label(
                RichText::new(match self.tool {
                    MapTool::Brush => "Pincel",
                    MapTool::Fill => "Relleno",
                    MapTool::Eraser => "Borrar",
                    MapTool::Select => "Mover",
                })
                .color(theme::accent()),
            );
        });
        if self.tool == MapTool::Select {
            self.entities_panel(ui, i, files);
            return;
        }

        ui.separator();
        ui.heading("Leyenda");
        ui.label(
            RichText::new("Cada letra del mapa es un tile, un prefab o ambos.")
                .small()
                .color(theme::dim()),
        );
        let legend = self.docs[i].doc.legend.clone();
        let sheet = self.docs[i].doc.image.clone();
        let tile = self.docs[i].doc.tile;
        for entry in &legend {
            ui.horizontal(|ui| {
                let (rect, response) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                ui.painter().rect_filled(rect, 3.0, theme::editor());
                self.paint_cell(
                    ui.painter(),
                    &ctx,
                    root,
                    &sheet,
                    tile,
                    rect,
                    Some(entry),
                    entry.key,
                );
                let label = format!("{}  {}", entry.key, entry.describe());
                let selected = self.selected == entry.key;
                if selected {
                    ui.painter().rect_stroke(
                        rect,
                        3.0,
                        Stroke::new(2.0, theme::accent()),
                        egui::StrokeKind::Outside,
                    );
                }
                if response.clicked() | ui.selectable_label(selected, label).clicked() {
                    self.selected = entry.key;
                    if self.tool == MapTool::Eraser {
                        self.tool = MapTool::Brush;
                    }
                }
            });
        }
        if ui.button("+ Nueva entrada").clicked() {
            let d = &mut self.docs[i];
            let before = d.doc.clone();
            let key = d.doc.free_key();
            let mut entry = LegendEntry::new(key);
            entry.tile = Some(0);
            d.doc.legend.push(entry);
            d.history.record(before, &d.doc);
            self.selected = key;
        }

        // Editar la entrada elegida.
        let Some(pos) = self.docs[i]
            .doc
            .legend
            .iter()
            .position(|e| e.key == self.selected)
        else {
            return;
        };
        ui.separator();
        ui.heading(format!("Entrada '{}'", self.selected));
        let d = &mut self.docs[i];
        let before = d.doc.clone();
        let mut key_text = self.selected.to_string();
        ui.horizontal(|ui| {
            ui.label("Letra:");
            if ui
                .add(egui::TextEdit::singleline(&mut key_text).desired_width(30.0))
                .changed()
                && let Some(new) = key_text.chars().last()
                && new != self.selected
            {
                match d.doc.rename_key(self.selected, new) {
                    Ok(()) => self.selected = new,
                    Err(e) => status.error(e),
                }
            }
        });
        let Some(pos) = d
            .doc
            .legend
            .iter()
            .position(|e| e.key == self.selected)
            .or(Some(pos))
        else {
            return;
        };
        let entry = &mut d.doc.legend[pos];
        ui.checkbox(&mut entry.solid, "Sólido (no se puede atravesar)");
        ui.horizontal(|ui| {
            ui.label("Prefab:");
            egui::ComboBox::from_id_salt("prefab_entrada")
                .selected_text(entry.prefab.as_deref().unwrap_or("(ninguno)"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut entry.prefab, None, "(ninguno)");
                    for p in &files.prefabs {
                        ui.selectable_value(&mut entry.prefab, Some(p.clone()), p);
                    }
                });
        });
        ui.horizontal(|ui| {
            ui.label(match entry.tile {
                Some(t) => format!("Tile: {t}"),
                None => "Tile: (ninguno)".to_owned(),
            });
            if entry.tile.is_some() && ui.small_button("quitar").clicked() {
                entry.tile = None;
            }
        });
        let mut remove = false;
        if ui.button("🗑 Quitar de la leyenda").clicked() {
            remove = true;
        }
        let picked = {
            let current = entry.tile;
            let sheet = d.doc.image.clone();
            let tile = d.doc.tile;
            self.tile_picker(ui, &ctx, root, &sheet, tile, current)
        };
        let d = &mut self.docs[i];
        if let Some(t) = picked {
            d.doc.legend[pos].tile = Some(t);
        }
        if remove {
            let key = d.doc.legend[pos].key;
            d.doc.remove_entry(key);
            self.selected = d.doc.legend.first().map_or('#', |e| e.key);
        }
        d.history.record(before, &d.doc);
    }

    /// Hoja de tiles para elegir uno. Devuelve el índice pulsado.
    fn tile_picker(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        root: &Path,
        sheet: &str,
        tile: [u32; 2],
        current: Option<u32>,
    ) -> Option<u32> {
        let (tex, size) = self.texture(ctx, root, sheet)?;
        let cols = (size[0] / tile[0].max(1)).max(1);
        let rows = (size[1] / tile[1].max(1)).max(1);
        ui.label(
            RichText::new("Haz clic en un tile de la hoja:")
                .small()
                .color(theme::dim()),
        );
        let scale = (250.0 / size[0] as f32).clamp(1.0, 4.0).floor();
        let (rect, response) =
            ui.allocate_exact_size(vec2(size[0] as f32, size[1] as f32) * scale, Sense::click());
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, theme::editor());
        painter.image(
            tex,
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        let (tw, th) = (tile[0] as f32 * scale, tile[1] as f32 * scale);
        let grid = Stroke::new(1.0, Color32::from_white_alpha(30));
        for c in 1..cols {
            painter.vline(rect.left() + c as f32 * tw, rect.y_range(), grid);
        }
        for r in 1..rows {
            painter.hline(rect.x_range(), rect.top() + r as f32 * th, grid);
        }
        let cell_rect = |t: u32| {
            Rect::from_min_size(
                pos2(
                    rect.left() + (t % cols) as f32 * tw,
                    rect.top() + (t / cols) as f32 * th,
                ),
                vec2(tw, th),
            )
        };
        if let Some(t) = current {
            painter.rect_stroke(
                cell_rect(t),
                0.0,
                Stroke::new(2.0, theme::accent()),
                egui::StrokeKind::Inside,
            );
        }
        if let Some(p) = response.hover_pos() {
            let (c, r) = (
                ((p.x - rect.left()) / tw) as u32,
                ((p.y - rect.top()) / th) as u32,
            );
            if c < cols && r < rows {
                painter.rect_stroke(
                    cell_rect(r * cols + c),
                    0.0,
                    Stroke::new(1.0, Color32::WHITE),
                    egui::StrokeKind::Inside,
                );
                if response.clicked() {
                    return Some(r * cols + c);
                }
            }
        }
        None
    }

    /// Dibuja el contenido de una celda: tile, prefab o la letra.
    #[allow(clippy::too_many_arguments)]
    fn paint_cell(
        &mut self,
        painter: &egui::Painter,
        ctx: &egui::Context,
        root: &Path,
        sheet: &str,
        tile: [u32; 2],
        rect: Rect,
        entry: Option<&LegendEntry>,
        key: char,
    ) {
        let Some(entry) = entry else {
            if key != EMPTY && key != ' ' {
                painter.rect_filled(rect, 0.0, theme::error().gamma_multiply(0.5));
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    key,
                    FontId::monospace(rect.height() * 0.6),
                    Color32::WHITE,
                );
            }
            return;
        };
        if let Some(t) = entry.tile
            && let Some((tex, size)) = self.texture(ctx, root, sheet)
        {
            let cols = (size[0] / tile[0].max(1)).max(1);
            let uv = Rect::from_min_size(
                pos2(
                    ((t % cols) * tile[0]) as f32 / size[0] as f32,
                    ((t / cols) * tile[1]) as f32 / size[1] as f32,
                ),
                vec2(
                    tile[0] as f32 / size[0] as f32,
                    tile[1] as f32 / size[1] as f32,
                ),
            );
            painter.image(tex, rect, uv, Color32::WHITE);
        }
        let Some(prefab) = &entry.prefab else {
            if entry.tile.is_none() {
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    key,
                    FontId::monospace(rect.height() * 0.6),
                    theme::dim(),
                );
            }
            return;
        };
        let look = self.look(root, prefab);
        self.paint_look(
            painter,
            ctx,
            root,
            rect,
            look,
            &key.to_string(),
            Color32::WHITE,
        );
    }

    /// Dibuja el aspecto de un prefab (o entidad) dentro de `rect`.
    #[allow(clippy::too_many_arguments)]
    fn paint_look(
        &mut self,
        painter: &egui::Painter,
        ctx: &egui::Context,
        root: &Path,
        rect: Rect,
        look: PrefabLook,
        mark: &str,
        tint: Color32,
    ) {
        match look {
            PrefabLook::Image { image, frame } => {
                if let Some((tex, size)) = self.texture(ctx, root, &image) {
                    let [fw, fh] = frame.unwrap_or(size);
                    let uv = Rect::from_min_size(
                        Pos2::ZERO,
                        vec2(fw as f32 / size[0] as f32, fh as f32 / size[1] as f32),
                    );
                    // Mantener la proporción del cuadro dentro de la celda.
                    let aspect = fw as f32 / fh.max(1) as f32;
                    let dst = if aspect >= 1.0 {
                        Rect::from_center_size(
                            rect.center(),
                            vec2(rect.width(), rect.width() / aspect),
                        )
                    } else {
                        Rect::from_center_size(
                            rect.center(),
                            vec2(rect.height() * aspect, rect.height()),
                        )
                    };
                    painter.image(tex, dst, uv, tint);
                }
            }
            PrefabLook::Color(c) => {
                let a = (c[3] as f32 * tint.a() as f32 / 255.0) as u8;
                painter.rect_filled(
                    rect.shrink(rect.width() * 0.15),
                    2.0,
                    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], a),
                );
            }
            PrefabLook::Nothing => {
                painter.circle_filled(
                    rect.center(),
                    rect.width() * 0.35,
                    theme::accent().gamma_multiply(0.8 * tint.a() as f32 / 255.0),
                );
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    mark,
                    FontId::monospace(rect.height() * 0.5),
                    Color32::BLACK,
                );
            }
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui, i: usize, root: &Path) {
        let ctx = ui.ctx().clone();
        let (cols, rows, tile, sheet, bg) = {
            let d = &self.docs[i].doc;
            let bg = d
                .value
                .get("fondo")
                .and_then(|v| v.as_str())
                .and_then(project::parse_hex)
                .map_or(theme::editor(), |c| Color32::from_rgb(c[0], c[1], c[2]));
            (d.width(), d.height(), d.tile, d.image.clone(), bg)
        };
        let avail = ui.available_size();
        let zoom = *self.docs[i].zoom.get_or_insert_with(|| {
            let fit = ((avail.x - 20.0) / (cols as f32 * tile[0] as f32))
                .min((avail.y - 20.0) / (rows as f32 * tile[1] as f32));
            (fit * 2.0).floor().clamp(2.0, 8.0) / 2.0
        });
        let cell = vec2(tile[0] as f32, tile[1] as f32) * zoom;
        let size = vec2(cols as f32 * cell.x, rows as f32 * cell.y);

        ScrollArea::both()
            .id_salt(("mapa", self.docs[i].rel.as_str()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let area = size.max(ui.available_size());
                let (outer, response) = ui.allocate_exact_size(area, Sense::click_and_drag());
                let rect = Rect::from_center_size(outer.center(), size);
                let painter = ui.painter_at(outer);
                painter.rect_filled(rect, 0.0, bg);

                let doc = self.docs[i].doc.clone();
                let clip = ui.clip_rect();
                for (r, row) in doc.rows.iter().enumerate() {
                    for (c, &key) in row.iter().enumerate() {
                        let cell_rect = Rect::from_min_size(
                            pos2(
                                rect.left() + c as f32 * cell.x,
                                rect.top() + r as f32 * cell.y,
                            ),
                            cell,
                        );
                        if !clip.intersects(cell_rect) {
                            continue;
                        }
                        self.paint_cell(
                            &painter,
                            &ctx,
                            root,
                            &sheet,
                            tile,
                            cell_rect,
                            doc.entry(key),
                            key,
                        );
                    }
                }
                if self.show_grid {
                    let grid = Stroke::new(1.0, Color32::from_white_alpha(18));
                    for c in 1..cols {
                        painter.vline(rect.left() + c as f32 * cell.x, rect.y_range(), grid);
                    }
                    for r in 1..rows {
                        painter.hline(rect.x_range(), rect.top() + r as f32 * cell.y, grid);
                    }
                }
                painter.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(1.0, Color32::from_gray(0x50)),
                    egui::StrokeKind::Outside,
                );

                let to_cell = |p: Pos2| -> Option<(usize, usize)> {
                    let x = ((p.x - rect.left()) / cell.x).floor();
                    let y = ((p.y - rect.top()) / cell.y).floor();
                    (x >= 0.0 && y >= 0.0 && (x as usize) < cols && (y as usize) < rows)
                        .then_some((x as usize, y as usize))
                };

                // Entidades sueltas (las que tienen posición).
                let wt = doc.world_tile();
                let to_screen = |p: [f32; 2]| {
                    pos2(
                        rect.left() + p[0] / wt * cell.x,
                        rect.top() + (rows as f32 - p[1] / wt) * cell.y,
                    )
                };
                let to_world = |p: Pos2| {
                    [
                        (p.x - rect.left()) / cell.x * wt,
                        (rows as f32 - (p.y - rect.top()) / cell.y) * wt,
                    ]
                };
                let selecting = self.tool == MapTool::Select;
                let tint = if selecting {
                    Color32::WHITE
                } else {
                    Color32::from_white_alpha(140)
                };
                let mut boxes = Vec::new();
                for (k, e) in doc.entities().iter().enumerate() {
                    let Some(p) = entity_pos(e) else {
                        continue;
                    };
                    let r = Rect::from_center_size(to_screen(p), cell);
                    let look = self.entity_look(root, e);
                    self.paint_look(&painter, &ctx, root, r, look, "E", tint);
                    if selecting && self.entity == Some(k) {
                        painter.rect_stroke(
                            r.expand(2.0),
                            2.0,
                            Stroke::new(2.0, theme::accent()),
                            egui::StrokeKind::Outside,
                        );
                    }
                    boxes.push((k, r));
                }
                if selecting {
                    self.select_interaction(ui, &response, i, &boxes, to_world, wt);
                    return;
                }
                if let Some(p) = response.hover_pos()
                    && let Some((c, r)) = to_cell(p)
                {
                    let cell_rect = Rect::from_min_size(
                        pos2(
                            rect.left() + c as f32 * cell.x,
                            rect.top() + r as f32 * cell.y,
                        ),
                        cell,
                    );
                    painter.rect_stroke(
                        cell_rect,
                        0.0,
                        Stroke::new(1.5, Color32::WHITE),
                        egui::StrokeKind::Inside,
                    );
                    let key = doc.get(c, r).unwrap_or(EMPTY);
                    let what = doc.entry(key).map_or_else(
                        || {
                            if key == EMPTY || key == ' ' {
                                "vacío".to_owned()
                            } else {
                                "¡no está en la leyenda!".to_owned()
                            }
                        },
                        LegendEntry::describe,
                    );
                    response.clone().on_hover_text_at_pointer(format!(
                        "columna {}, fila {}: '{key}' {what}",
                        c + 1,
                        r + 1
                    ));
                }

                let (primary, secondary) =
                    ui.input(|i| (i.pointer.primary_down(), i.pointer.secondary_down()));
                let down = response.is_pointer_button_down_on() && (primary || secondary);
                let target = response
                    .interact_pointer_pos()
                    .or(response.hover_pos())
                    .and_then(to_cell);
                let d = &mut self.docs[i];
                if (down || response.clicked() || response.secondary_clicked())
                    && let Some((c, r)) = target
                {
                    if d.stroke.is_none() {
                        d.stroke = Some(d.doc.clone());
                    }
                    let erase =
                        secondary || response.secondary_clicked() || self.tool == MapTool::Eraser;
                    if erase {
                        d.doc.set(c, r, EMPTY);
                    } else if self.tool == MapTool::Fill {
                        d.doc.fill(c, r, self.selected);
                    } else {
                        d.doc.set(c, r, self.selected);
                    }
                }
                if !down && let Some(before) = d.stroke.take() {
                    d.history.record(before, &d.doc);
                }
            });
    }

    /// Herramienta "Mover": seleccionar y arrastrar entidades.
    fn select_interaction(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        i: usize,
        boxes: &[(usize, Rect)],
        to_world: impl Fn(Pos2) -> [f32; 2],
        wt: f32,
    ) {
        let hit_at = |p: Pos2| boxes.iter().rev().find(|(_, r)| r.contains(p)).copied();
        if self.dragging.is_none()
            && let Some(p) = response.hover_pos()
            && let Some((k, _)) = hit_at(p)
        {
            let e = &self.docs[i].doc.entities()[k];
            let pos =
                entity_pos(e).map_or_else(String::new, |p| format!(" en ({}, {})", p[0], p[1]));
            response
                .clone()
                .on_hover_text_at_pointer(format!("{}{pos}", entity_label(e)));
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        if response.clicked() {
            self.entity = response
                .interact_pointer_pos()
                .and_then(hit_at)
                .map(|(k, _)| k);
        }
        if response.drag_started() {
            let origin = ui.input(|inp| inp.pointer.press_origin());
            let hit = origin.and_then(hit_at);
            self.entity = hit.map(|(k, _)| k);
            if let (Some((k, r)), Some(o)) = (hit, origin) {
                self.dragging = Some((k, o - r.center()));
                let d = &mut self.docs[i];
                d.stroke = Some(d.doc.clone());
            }
        }
        if let Some((k, offset)) = self.dragging
            && response.dragged()
            && let Some(p) = response.interact_pointer_pos()
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            let mut w = to_world(p - offset);
            if ui.input(|inp| inp.modifiers.command) {
                w = w.map(|v| (v / wt).floor() * wt + wt / 2.0);
            }
            self.docs[i].doc.set_entity_pos(k, w);
        }
        if self.dragging.is_some() && !response.dragged() {
            self.dragging = None;
            let d = &mut self.docs[i];
            if let Some(before) = d.stroke.take()
                && before != d.doc
            {
                d.history.record(before, &d.doc);
            }
        }
    }

    fn entity_look(&mut self, root: &Path, e: &Value) -> PrefabLook {
        if let Some(sprite) = e.pointer("/componentes/sprite") {
            if let Some(image) = sprite.get("imagen").and_then(Value::as_str) {
                let frame = sprite
                    .get("cuadro")
                    .and_then(Value::as_array)
                    .and_then(|a| Some([a.first()?.as_u64()? as u32, a.get(1)?.as_u64()? as u32]));
                return PrefabLook::Image {
                    image: image.to_owned(),
                    frame,
                };
            }
            if let Some(c) = sprite
                .get("color")
                .and_then(Value::as_str)
                .and_then(project::parse_hex)
            {
                return PrefabLook::Color(c);
            }
        }
        match e.get("prefab").and_then(Value::as_str) {
            Some(p) => self.look(root, p),
            None => PrefabLook::Nothing,
        }
    }

    /// Lista de entidades sueltas e inspector de la seleccionada.
    fn entities_panel(&mut self, ui: &mut egui::Ui, i: usize, files: &ProjectFiles) {
        ui.separator();
        ui.heading("Entidades");
        ui.label(
            RichText::new(
                "Objetos que no van en una celda del mapa. Arrástralos para moverlos \
                 (Ctrl: al centro de la celda) · Supr: quitar.",
            )
            .small()
            .color(theme::dim()),
        );
        let d = &mut self.docs[i];
        let before = d.doc.clone();
        let count = d.doc.entities().len();
        if self.entity.is_some_and(|k| k >= count) {
            self.entity = None;
        }
        for (k, e) in d.doc.entities().iter().enumerate() {
            let place = if entity_pos(e).is_some() {
                ""
            } else {
                "  (sin posición)"
            };
            if ui
                .selectable_label(
                    self.entity == Some(k),
                    format!("{}{place}", entity_label(e)),
                )
                .clicked()
            {
                self.entity = Some(k);
            }
        }
        let center = [
            (d.doc.width() as f32 * d.doc.world_tile() / 2.0).round(),
            (d.doc.height() as f32 * d.doc.world_tile() / 2.0).round(),
        ];
        ui.menu_button("+ Añadir entidad", |ui| {
            for p in &files.prefabs {
                if ui.button(format!("Prefab {p}")).clicked() {
                    self.entity =
                        Some(d.doc.add_entity(json!({ "prefab": p, "posicion": center })));
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Vacía (solo un script, sin posición)").clicked() {
                self.entity = Some(
                    d.doc
                        .add_entity(json!({ "nombre": "nueva", "componentes": {} })),
                );
                ui.close();
            }
        });

        if let Some(k) = self.entity {
            ui.separator();
            ui.heading("Inspector");
            let e = d.doc.entity_mut(k).expect("existe");
            entity_inspector(ui, e, files);
            // Componentes como JSON (con aviso si no se puede leer).
            let comps = e.get("componentes").cloned().unwrap_or_else(|| json!({}));
            let print = comps.to_string();
            let key = (d.rel.clone(), k, print.clone());
            if self.comp_for.as_ref() != Some(&key) {
                self.comp_text = json_fmt::to_pretty(&comps);
                self.comp_error = None;
                self.comp_for = Some(key);
            }
            ui.label("Componentes (JSON):");
            let r = ui.add(
                egui::TextEdit::multiline(&mut self.comp_text)
                    .code_editor()
                    .desired_rows(6)
                    .desired_width(f32::INFINITY),
            );
            if r.changed() {
                match serde_json::from_str::<Value>(&self.comp_text) {
                    Ok(Value::Object(map)) => {
                        self.comp_error = None;
                        let new = Value::Object(map);
                        if map_is_empty(&new) {
                            e.shift_remove("componentes");
                        } else {
                            e.insert("componentes".into(), new.clone());
                        }
                        self.comp_for = Some((d.rel.clone(), k, new.to_string()));
                    }
                    Ok(_) => self.comp_error = Some("debe ser un objeto { ... }".to_owned()),
                    Err(err) => self.comp_error = Some(crate::check::json_error_es(&err)),
                }
            }
            if let Some(err) = &self.comp_error {
                ui.label(RichText::new(err).small().color(theme::error()));
            }
            let copy = Value::Object(e.clone());
            let (mut duplicate, mut remove) = (false, false);
            ui.horizontal(|ui| {
                duplicate = ui.button("Duplicar").clicked();
                remove = icons::button(ui, Icon::Trash, "Quitar", icons::ButtonStyle::Normal)
                    .on_hover_text("Supr")
                    .clicked();
            });
            if duplicate {
                let mut copy = copy;
                if let Some(p) = entity_pos(&copy) {
                    copy["posicion"] = json!([p[0] + d.doc.world_tile(), p[1]]);
                }
                self.entity = Some(d.doc.add_entity(copy));
            } else if remove {
                d.doc.remove_entity(k);
                self.entity = None;
            }
        }

        if d.doc != before {
            if ui.ctx().dragged_id().is_some() {
                if d.stroke.is_none() {
                    d.stroke = Some(before);
                }
            } else {
                d.history.record(before, &d.doc);
            }
        } else if ui.ctx().dragged_id().is_none()
            && self.dragging.is_none()
            && let Some(before) = d.stroke.take()
            && before != d.doc
        {
            d.history.record(before, &d.doc);
        }
    }

    fn dialogs(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        if let Some(new) = &mut self.new_scene {
            let (mut create, mut close) = (false, false);
            let modal = egui::Modal::new(Id::unique("nueva_escena")).show(ctx, |ui| {
                ui.heading("Nueva escena");
                ui.horizontal(|ui| {
                    ui.label("Nombre:");
                    ui.text_edit_singleline(&mut new.name).request_focus();
                    ui.label(".json");
                });
                ui.horizontal(|ui| {
                    ui.label("Hoja de tiles:");
                    egui::ComboBox::from_id_salt("nueva_hoja")
                        .selected_text(new.image.trim_start_matches("imagenes/"))
                        .show_ui(ui, |ui| {
                            for img in &files.images {
                                ui.selectable_value(
                                    &mut new.image,
                                    img.clone(),
                                    img.trim_start_matches("imagenes/"),
                                );
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.label("Tile:");
                    ui.add(egui::DragValue::new(&mut new.tile[0]).range(1..=256));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut new.tile[1]).range(1..=256));
                    ui.label("px   Mapa:");
                    ui.add(egui::DragValue::new(&mut new.size[0]).range(3..=500));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut new.size[1]).range(3..=500));
                    ui.label("celdas");
                });
                ui.label(
                    RichText::new("Se crea con un muro alrededor ('#' = tile 0, sólido).")
                        .small()
                        .color(theme::dim()),
                );
                ui.horizontal(|ui| {
                    create = ui.button("Crear").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Enter));
                    close = ui.button("Cancelar").clicked();
                });
            });
            if create {
                let new = self.new_scene.take().expect("diálogo abierto");
                match self.create_scene(root, &new) {
                    Ok(msg) => status.ok(msg),
                    Err(e) => {
                        status.error(e);
                        self.new_scene = Some(new);
                    }
                }
            } else if close || modal.should_close() {
                self.new_scene = None;
            }
        }

        if let Some(size) = &mut self.resize {
            let (mut apply, mut close) = (false, false);
            let modal = egui::Modal::new(Id::unique("tamano_mapa")).show(ctx, |ui| {
                ui.heading("Tamaño del mapa");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut size[0]).range(1..=500));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut size[1]).range(1..=500));
                    ui.label("celdas");
                });
                ui.label(
                    RichText::new("Se añaden o quitan columnas a la derecha y filas abajo.")
                        .small()
                        .color(theme::dim()),
                );
                ui.horizontal(|ui| {
                    apply = ui.button("Aplicar").clicked();
                    close = ui.button("Cancelar").clicked();
                });
            });
            if apply {
                let [w, h] = *size;
                if let Some(d) = self
                    .current
                    .as_ref()
                    .and_then(|rel| self.docs.iter_mut().find(|d| &d.rel == rel))
                {
                    let before = d.doc.clone();
                    d.doc.resize(w, h);
                    d.history.record(before, &d.doc);
                }
                self.resize = None;
            } else if close || modal.should_close() {
                self.resize = None;
            }
        }
    }
}

fn map_is_empty(v: &Value) -> bool {
    v.as_object().is_some_and(serde_json::Map::is_empty)
}

/// Posición de una entidad ("posicion": [x, y]).
fn entity_pos(e: &Value) -> Option<[f32; 2]> {
    let a = e.get("posicion")?.as_array()?;
    Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32])
}

/// Cómo se llama una entidad en la lista.
fn entity_label(e: &Value) -> String {
    let name = e.get("nombre").and_then(Value::as_str);
    let prefab = e.get("prefab").and_then(Value::as_str);
    match (name, prefab) {
        (Some(n), Some(p)) => format!("{n} ({p})"),
        (Some(n), None) => n.to_owned(),
        (None, Some(p)) => format!("prefab {p}"),
        (None, None) => "(sin nombre)".to_owned(),
    }
}

/// Campos básicos de una entidad: nombre, prefab, posición, rotación y escala.
fn entity_inspector(
    ui: &mut egui::Ui,
    e: &mut serde_json::Map<String, Value>,
    files: &ProjectFiles,
) {
    egui::Grid::new("inspector")
        .num_columns(2)
        .spacing([8.0, 6.0])
        .show(ui, |ui| {
            ui.label("Nombre:");
            let mut name = e
                .get("nombre")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if ui
                .add(egui::TextEdit::singleline(&mut name).desired_width(150.0))
                .on_hover_text("Para encontrarla desde un script con Scene.find(\"nombre\")")
                .changed()
            {
                if name.is_empty() {
                    e.shift_remove("nombre");
                } else {
                    e.insert("nombre".into(), name.into());
                }
            }
            ui.end_row();

            ui.label("Prefab:");
            let current = e.get("prefab").and_then(Value::as_str).map(str::to_owned);
            let mut chosen = current.clone();
            egui::ComboBox::from_id_salt("inspector_prefab")
                .selected_text(current.as_deref().unwrap_or("(ninguno)"))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, None, "(ninguno)");
                    for p in &files.prefabs {
                        ui.selectable_value(&mut chosen, Some(p.clone()), p);
                    }
                });
            if chosen != current {
                match chosen {
                    Some(p) => {
                        e.insert("prefab".into(), p.into());
                    }
                    None => {
                        e.shift_remove("prefab");
                    }
                }
            }
            ui.end_row();

            ui.label("Posición:");
            ui.horizontal(|ui| {
                let mut has = entity_pos(&Value::Object(e.clone()));
                let mut on = has.is_some();
                if ui
                    .checkbox(&mut on, "")
                    .on_hover_text("¿Está en el mapa?")
                    .changed()
                {
                    has = on.then_some([0.0, 0.0]);
                    match has {
                        Some(p) => {
                            e.insert("posicion".into(), json!(p));
                        }
                        None => {
                            e.shift_remove("posicion");
                        }
                    }
                }
                if let Some(mut p) = has {
                    let a = ui.add(egui::DragValue::new(&mut p[0]).speed(0.5).prefix("x "));
                    let b = ui.add(egui::DragValue::new(&mut p[1]).speed(0.5).prefix("y "));
                    if a.changed() || b.changed() {
                        e.insert("posicion".into(), json!(p));
                    }
                }
            });
            ui.end_row();

            ui.label("Rotación:");
            let mut rot = e.get("rotacion").and_then(Value::as_f64).unwrap_or(0.0);
            if ui
                .add(egui::DragValue::new(&mut rot).speed(1.0).suffix("°"))
                .changed()
            {
                if rot == 0.0 {
                    e.shift_remove("rotacion");
                } else {
                    e.insert("rotacion".into(), json!(rot));
                }
            }
            ui.end_row();

            ui.label("Escala:");
            ui.horizontal(|ui| {
                let mut s = e
                    .get("escala")
                    .and_then(Value::as_array)
                    .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))
                    .unwrap_or([1.0, 1.0]);
                let a = ui.add(egui::DragValue::new(&mut s[0]).speed(0.05).prefix("x "));
                let b = ui.add(egui::DragValue::new(&mut s[1]).speed(0.05).prefix("y "));
                if a.changed() || b.changed() {
                    if s == [1.0, 1.0] {
                        e.shift_remove("escala");
                    } else {
                        e.insert("escala".into(), json!(s));
                    }
                }
            });
            ui.end_row();
        });
}
