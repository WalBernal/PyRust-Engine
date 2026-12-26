//! Pestaña de mapas y escenas: pintar el tilemap, arrastrar y soltar prefabs
//! con vista previa fantasma, gizmos de colisión/cámara e inspector visual
//! conectado directamente al código Python.

use std::collections::HashMap;
use std::path::Path;
use std::time::{Instant, SystemTime};

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Id, Pos2, Rect, RichText, ScrollArea,
    Sense, Stroke, TextureHandle, TextureOptions, pos2, vec2,
};
use serde_json::{Map, Value, json};

use crate::dnd::DragPayload;
use crate::history::History;
use crate::icons::{self, ButtonStyle, Icon};
use crate::inspector::{self, InspectorAction, ScriptTemplateKind};
use crate::json_fmt;
use crate::pixels::PixelImage;
use crate::project::{self, PrefabLook, ProjectFiles, full, valid_name};
use crate::status::Status;
use crate::theme;
use crate::tilemap::{EMPTY, LegendEntry, SceneDoc};

/// Acción de código solicitada desde el editor de escenas (doble clic o inspector).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapScriptRequest {
    /// Abrir un archivo `.py` existente en la pestaña Código.
    Open(String),
    /// Crear un script nuevo y vincularlo a la entidad seleccionada (o a su prefab).
    CreateForEntity {
        /// Escena donde vive la entidad.
        scene_rel: String,
        /// Índice de la entidad en `entidades`.
        entity_index: usize,
        /// Nombre sugerido para el archivo `.py`.
        stem: String,
        /// Plantilla contextual.
        template_kind: ScriptTemplateKind,
    },
}

/// Herramienta del editor de mapas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MapTool {
    Brush,
    Rect,
    Fill,
    Eraser,
    Picker,
    /// Seleccionar, arrastrar y editar entidades/objetos.
    Select,
}

struct MapDoc {
    rel: String,
    doc: SceneDoc,
    saved: SceneDoc,
    history: History<SceneDoc>,
    stroke: Option<SceneDoc>,
    rect_start: Option<(usize, usize)>,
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

/// Destello breve en el lienzo al soltar un objeto por Drag & Drop.
struct DropPulse {
    world_pos: [f32; 2],
    at: Instant,
}

/// Celda de la leyenda que crea un prefab (seleccionada para inspección rápida).
#[derive(Debug, Clone)]
struct SelectedLegendCell {
    col: usize,
    row: usize,
    key: char,
    prefab: String,
}

/// Estado de la pestaña de mapas y escenas.
pub struct MapTab {
    docs: Vec<MapDoc>,
    current: Option<String>,
    selected: char,
    tool: MapTool,
    show_grid: bool,
    show_hitboxes: bool,
    show_camera: bool,
    show_labels: bool,
    show_layer_bg: bool,
    show_layer_terrain: bool,
    show_layer_objects: bool,
    show_layer_hud: bool,
    show_guide_tip: bool,
    textures: HashMap<String, Option<Tex>>,
    looks: HashMap<String, PrefabLook>,
    prefab_json_cache: HashMap<String, Option<Value>>,
    new_scene: Option<NewScene>,
    resize: Option<[usize; 2]>,
    /// Escena que el usuario quiere probar (la recoge la aplicación).
    pub run_request: Option<String>,
    /// Petición de abrir o crear un script Python desde un objeto del mapa.
    pub script_request: Option<MapScriptRequest>,
    /// Petición de abrir el diálogo «Nuevo prefab».
    pub new_prefab_request: bool,
    /// Pide refrescar los archivos del proyecto (ej. tras crear un prefab al soltar una imagen).
    pub refresh_needed: bool,
    /// Entidad suelta seleccionada (índice en `entidades`).
    entity: Option<usize>,
    /// Celda de leyenda con prefab seleccionada (cuando se hace clic sobre ella).
    legend_cell: Option<SelectedLegendCell>,
    /// Arrastrando una entidad: `(índice, distancia del puntero a su centro)`.
    dragging: Option<(usize, egui::Vec2)>,
    /// Texto de los componentes de la entidad seleccionada (sección JSON avanzado).
    comp_text: String,
    /// Para qué entidad `(escena, índice, huella)` es `comp_text`.
    comp_for: Option<(String, usize, String)>,
    comp_error: Option<String>,
    /// Buffer del campo «nueva etiqueta» en el inspector visual.
    new_tag_buf: String,
    /// Animación visual al soltar un prefab en el lienzo.
    drop_pulse: Option<DropPulse>,
    /// Última posición del ratón en el lienzo (para la píldora HUD de coordenadas).
    hover_coords: Option<(usize, usize, [f32; 2])>,
    /// Tamaño virtual de cámara leído de `proyecto.json` (para el gizmo de cámara).
    camera_preview_size: [f32; 2],
}

impl Default for MapTab {
    fn default() -> Self {
        Self {
            docs: Vec::new(),
            current: None,
            selected: '#',
            tool: MapTool::Brush,
            show_grid: true,
            show_hitboxes: false,
            show_camera: false,
            show_labels: true,
            show_layer_bg: true,
            show_layer_terrain: true,
            show_layer_objects: true,
            show_layer_hud: true,
            show_guide_tip: true,
            textures: HashMap::new(),
            looks: HashMap::new(),
            prefab_json_cache: HashMap::new(),
            new_scene: None,
            resize: None,
            run_request: None,
            script_request: None,
            new_prefab_request: false,
            refresh_needed: false,
            entity: None,
            legend_cell: None,
            dragging: None,
            comp_text: String::new(),
            comp_for: None,
            comp_error: None,
            new_tag_buf: String::new(),
            drop_pulse: None,
            hover_coords: None,
            camera_preview_size: [320.0, 180.0],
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

fn read_camera_preview_size(root: &Path) -> [f32; 2] {
    let Ok(text) = std::fs::read_to_string(root.join("proyecto.json")) else {
        return [320.0, 180.0];
    };
    let Ok(val) = serde_json::from_str::<Value>(&text) else {
        return [320.0, 180.0];
    };
    let win = val
        .get("ventana")
        .and_then(Value::as_array)
        .and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32]))
        .unwrap_or([1280.0, 720.0]);
    let aspect = (win[0] / win[1].max(1.0)).clamp(0.5, 3.0);
    if let Some(cam) = val.get("camara").and_then(Value::as_object) {
        if let Some(h) = cam.get("alto").and_then(Value::as_f64) {
            return [h as f32 * aspect, h as f32];
        }
        if let Some(fit) = cam.get("ajustar").and_then(Value::as_array)
            && let (Some(w), Some(h)) = (
                fit.first().and_then(Value::as_f64),
                fit.get(1).and_then(Value::as_f64),
            )
        {
            return [w as f32, h as f32];
        }
    }
    win
}

impl MapTab {
    /// Abre (o pasa a) una escena.
    pub fn open(&mut self, root: &Path, rel: &str) -> Result<(), String> {
        self.camera_preview_size = read_camera_preview_size(root);
        if !self.docs.iter().any(|d| d.rel == rel) {
            let doc = read_scene(root, rel)?;
            if !doc.has_tilemap {
                self.tool = MapTool::Select;
            } else if let Some(first) = doc.legend.first() {
                self.selected = first.key;
            }
            self.docs.push(MapDoc {
                rel: rel.to_owned(),
                saved: doc.clone(),
                doc,
                history: History::new(200),
                stroke: None,
                rect_start: None,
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

    /// Vincula un script recién creado a una entidad de `scene_rel`.
    pub fn attach_script_to_entity(&mut self, scene_rel: &str, entity_index: usize, spec: &str) {
        if let Some(d) = self.docs.iter_mut().find(|d| d.rel == scene_rel) {
            let before = d.doc.clone();
            if let Some(e) = d.doc.entity_mut(entity_index) {
                let comps = e
                    .entry("componentes")
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Some(map) = comps.as_object_mut() {
                    map.insert("script".into(), Value::String(spec.to_owned()));
                }
            }
            d.history.record(before, &d.doc);
        }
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
        self.camera_preview_size = read_camera_preview_size(root);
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
        self.prefab_json_cache.clear();
    }

    /// Coloca una instancia de `prefab_name` en el centro de la escena abierta y la selecciona.
    pub fn place_prefab_at_center(
        &mut self,
        root: &Path,
        prefab_name: &str,
        status: &mut Status,
    ) -> bool {
        let Some(cur) = self.current.clone() else {
            return false;
        };
        let Some(i) = self.docs.iter().position(|d| d.rel == cur) else {
            return false;
        };
        let center = {
            let d = &self.docs[i];
            [
                (d.doc.width() as f32 * d.doc.world_tile() / 2.0).round(),
                (d.doc.height() as f32 * d.doc.world_tile() / 2.0).round(),
            ]
        };
        let payload = DragPayload::Prefab(prefab_name.to_owned());
        self.handle_canvas_drop(i, root, &payload, center, status);
        true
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

    fn prefab_json(&mut self, root: &Path, prefab: &str) -> Option<Value> {
        self.prefab_json_cache
            .entry(prefab.to_owned())
            .or_insert_with(|| {
                std::fs::read_to_string(full(root, &format!("prefabs/{prefab}.json")))
                    .ok()
                    .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            })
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

    /// Abre el diálogo «Nueva escena».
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

    /// Dibuja la pestaña de escenas/mapas (sin panel izquierdo duplicado: más lienzo).
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        let ctx = ui.ctx().clone();
        let idx = self
            .current
            .as_ref()
            .and_then(|rel| self.docs.iter().position(|d| &d.rel == rel));

        if let Some(i) = idx {
            egui::Panel::right("map_legend")
                .resizable(true)
                .default_size(295.0)
                .size_range(250.0..=420.0)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .show(ui, |ui| self.right_panel(ui, i, root, files, status));
                });
        }

        egui::CentralPanel::default_margins().show(ui, |ui| {
            let Some(i) = idx else {
                ui.centered_and_justified(|ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("Elige una escena a la izquierda o crea una nueva.")
                                .color(theme::dim()),
                        );
                        ui.add_space(8.0);
                        if icons::button(
                            ui,
                            Icon::Plus,
                            "Nueva escena",
                            ButtonStyle::Primary(theme::accent()),
                        )
                        .clicked()
                        {
                            self.ask_new_scene(files);
                        }
                    });
                });
                return;
            };
            self.shortcuts(ui, i);
            self.top_hud_bar(ui, i, root, files, status);
            self.canvas(ui, i, root, status);
        });

        self.dialogs(&ctx, root, files, status);
    }

    /// Barra HUD seccionada encima del lienzo (`ESCENARIO`, `OBJETOS`, `VISOR`, `HISTORIAL`, `PROBAR`).
    fn top_hud_bar(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        let has_tilemap = self.docs[i].doc.has_tilemap;
        let rel = self.docs[i].rel.clone();
        let dirty = self.docs[i].dirty();
        let dims = (self.docs[i].doc.width(), self.docs[i].doc.height());
        let unknown = self.docs[i].doc.unknown_keys();
        let can_undo = self.docs[i].history.can_undo();
        let can_redo = self.docs[i].history.can_redo();
        let undo_count = self.docs[i].history.undo_len();

        egui::Frame::new()
            .fill(theme::surface())
            .stroke(Stroke::new(1.0, theme::border()))
            .corner_radius(7.0)
            .inner_margin(egui::Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    // Fila de contexto de escena + acciones de guardado/prueba.
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&rel).strong());
                        if has_tilemap {
                            ui.label(
                                RichText::new(format!("{}×{} celdas", dims.0, dims.1))
                                    .small()
                                    .color(theme::dim()),
                            );
                        } else {
                            ui.label(RichText::new("escena libre").small().color(theme::cyan()));
                        }
                        if dirty {
                            ui.label(RichText::new("● sin guardar").color(theme::warning()));
                        }
                        if !unknown.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "⚠ sin leyenda: {}",
                                    unknown.iter().collect::<String>()
                                ))
                                .color(theme::error()),
                            );
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icons::button(ui, Icon::Play, "Probar escena", ButtonStyle::Normal)
                                .on_hover_text("Guarda todo y lanza el juego empezando en esta escena")
                                .clicked()
                            {
                                self.run_request = Some(rel.clone());
                            }
                            if dirty
                                && icons::button(ui, Icon::Save, "Guardar", ButtonStyle::Normal)
                                    .on_hover_text("Ctrl+S")
                                    .clicked()
                            {
                                status.report(self.save(root, &rel));
                            }
                        });
                    });

                    // Fila de cápsulas seccionadas: ESCENARIO · OBJETOS · HISTORIAL · VISOR.
                    let wide = ui.available_width() >= 980.0;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 4.0);

                        toolbar_section(ui, "ESCENARIO", |ui| {
                            ui.menu_button("Fondos y Capas", |ui| {
                                self.bg_layers_popover(ui, i, files, status);
                            });
                            ui.menu_button("Escena…", |ui| {
                                self.scene_settings_popover(ui, i, files);
                            });
                        });

                        toolbar_section(ui, "OBJETOS", |ui| {
                            if icons::button(ui, Icon::Plus, "Objeto", ButtonStyle::Flat)
                                .on_hover_text("Coloca un objeto editable en el centro de la escena")
                                .clicked()
                            {
                                self.add_quick_object(i, status);
                            }
                            if ui
                                .small_button("+ Prefab")
                                .on_hover_text("Crea un nuevo prefab reutilizable")
                                .clicked()
                            {
                                self.new_prefab_request = true;
                            }
                        });

                        toolbar_section(ui, "HISTORIAL", |ui| {
                            if ui
                                .add_enabled(can_undo, egui::Button::new("↶").small())
                                .on_hover_text("Deshacer (Ctrl+Z)")
                                .clicked()
                            {
                                let d = &mut self.docs[i];
                                d.history.undo(&mut d.doc);
                            }
                            if ui
                                .add_enabled(can_redo, egui::Button::new("↷").small())
                                .on_hover_text("Rehacer (Ctrl+Y)")
                                .clicked()
                            {
                                let d = &mut self.docs[i];
                                d.history.redo(&mut d.doc);
                            }
                            ui.menu_button(format!("Historial ({undo_count})"), |ui| {
                                self.history_popover(ui, i);
                            });
                        });

                        if wide {
                            self.visor_toolbar_section(ui);
                        }
                    });
                    if !wide {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = vec2(6.0, 4.0);
                            self.visor_toolbar_section(ui);
                        });
                    }
                });
            });
        ui.add_space(4.0);
    }

    /// Sección `VISOR` de la barra de herramientas (Cuadrícula, Hitboxes, Cámara, Nombres).
    fn visor_toolbar_section(&mut self, ui: &mut egui::Ui) {
        toolbar_section(ui, "VISOR", |ui| {
            ui.toggle_value(&mut self.show_grid, "Cuadrícula")
                .on_hover_text("Mostrar u ocultar la cuadrícula");
            ui.toggle_value(&mut self.show_hitboxes, "Hitboxes")
                .on_hover_text(
                    "Muestra colisionadores (verde), sensores (ámbar) y muros sólidos (H)",
                );
            if icons::button(
                ui,
                Icon::Camera,
                "Cámara",
                if self.show_camera {
                    ButtonStyle::Selected
                } else {
                    ButtonStyle::Flat
                },
            )
            .on_hover_text("Muestra el encuadre visible de la cámara del juego (C)")
            .clicked()
            {
                self.show_camera = !self.show_camera;
            }
            ui.toggle_value(&mut self.show_labels, "Nombres")
                .on_hover_text("Muestra nombres y scripts sobre las entidades");
        });
    }

    /// Añade un objeto editable listo para mover y programar en el centro del lienzo.
    fn add_quick_object(&mut self, i: usize, status: &mut Status) {
        let d = &mut self.docs[i];
        let before = d.doc.clone();
        let center = [
            (d.doc.width() as f32 * d.doc.world_tile() / 2.0).round(),
            (d.doc.height() as f32 * d.doc.world_tile() / 2.0).round(),
        ];
        let n = d.doc.entities().len() + 1;
        let idx = d.doc.add_entity(json!({
            "nombre": format!("objeto_{n}"),
            "posicion": center,
            "componentes": {
                "sprite": { "color": "#38e6ff", "tamano": [16, 16] },
                "colisionador": { "forma": "caja", "tamano": [16, 16] }
            }
        }));
        d.history.record_labeled(before, &d.doc, "Colocar objeto");
        self.tool = MapTool::Select;
        self.entity = Some(idx);
        self.legend_cell = None;
        self.drop_pulse = Some(DropPulse {
            world_pos: center,
            at: Instant::now(),
        });
        status.live("Objeto colocado · haz doble clic para programarlo");
    }

    /// Panel emergente «Fondos y Capas» con presets de cielo, imagen de fondo nativa y visibilidad de capas.
    fn bg_layers_popover(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        ui.set_min_width(275.0);
        let d = &mut self.docs[i];
        let before = d.doc.clone();
        let mut history_label: Option<&'static str> = None;

        ui.horizontal(|ui| {
            icons::show(ui, Icon::Layers, theme::accent());
            ui.label(RichText::new("Fondos y Capas").strong());
        });
        ui.separator();

        // 1. Color de fondo + presets rápidos.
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
                history_label = Some("Cambiar fondo");
            }
            if let Some(c) = fondo {
                let mut c32 = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
                if ui.color_edit_button_srgba(&mut c32).changed() {
                    d.doc.set_field(
                        "fondo",
                        Some(project::to_hex(c32.to_srgba_unmultiplied()).into()),
                    );
                    history_label = Some("Cambiar fondo");
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for (name, hex) in [
                ("Noche", "#0d111a"),
                ("Cielo", "#58a6ff"),
                ("Atardecer", "#f08a5d"),
                ("Bosque", "#1b3b2b"),
                ("Espacio", "#070912"),
                ("Estudio", "#1d2433"),
            ] {
                let c = project::parse_hex(hex).unwrap_or([30, 36, 51, 255]);
                let fill = Color32::from_rgb(c[0], c[1], c[2]);
                let text_col = if (c[0] as u16 + c[1] as u16 + c[2] as u16) > 390 {
                    Color32::from_rgb(12, 16, 24)
                } else {
                    Color32::WHITE
                };
                if ui
                    .add(
                        egui::Button::new(RichText::new(name).small().color(text_col))
                            .fill(fill)
                            .corner_radius(4.0),
                    )
                    .clicked()
                {
                    d.doc.set_field("fondo", Some(hex.into()));
                    history_label = Some("Cambiar fondo");
                }
            }
        });

        // 2. Imagen de fondo nativa (entidad `fondo_escena` en capa -100).
        ui.add_space(4.0);
        ui.separator();
        ui.label(RichText::new("Imagen de fondo (capa -100):").small().strong());
        let bg_idx = d
            .doc
            .entities()
            .iter()
            .position(|e| e.get("nombre").and_then(Value::as_str) == Some("fondo_escena"));
        let current_img = bg_idx
            .and_then(|idx| d.doc.entities().get(idx))
            .and_then(|e| e.pointer("/componentes/sprite/imagen"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let mut chosen_img = current_img.clone();
        egui::ComboBox::from_id_salt("fondo_imagen_escena")
            .selected_text(if chosen_img.is_empty() {
                "(ninguna)"
            } else {
                chosen_img.trim_start_matches("imagenes/")
            })
            .width(240.0)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut chosen_img, String::new(), "(ninguna)");
                for img in &files.images {
                    ui.selectable_value(
                        &mut chosen_img,
                        img.clone(),
                        img.trim_start_matches("imagenes/"),
                    );
                }
            });
        if chosen_img != current_img {
            if chosen_img.is_empty() {
                if let Some(idx) = bg_idx {
                    d.doc.remove_entity(idx);
                    if self.entity == Some(idx) {
                        self.entity = None;
                    } else if let Some(sel) = self.entity
                        && sel > idx
                    {
                        self.entity = Some(sel - 1);
                    }
                    history_label = Some("Quitar imagen de fondo");
                    status.live("Imagen de fondo eliminada");
                }
            } else {
                let world_w = (d.doc.width() as f32 * d.doc.world_tile()).round();
                let world_h = (d.doc.height() as f32 * d.doc.world_tile()).round();
                let center = [(world_w * 0.5).round(), (world_h * 0.5).round()];
                let bg_entity = json!({
                    "nombre": "fondo_escena",
                    "posicion": center,
                    "componentes": {
                        "sprite": {
                            "imagen": chosen_img,
                            "tamano": [world_w, world_h],
                            "capa": -100
                        }
                    }
                });
                if let Some(idx) = bg_idx {
                    if let Some(e) = d.doc.entity_mut(idx)
                        && let Value::Object(map) = bg_entity
                    {
                        *e = map;
                    }
                } else {
                    d.doc.add_entity(bg_entity);
                }
                history_label = Some("Cambiar imagen de fondo");
                status.live("Imagen de fondo colocada en capa -100");
            }
        }

        // 3. Visibilidad de capas en el editor.
        ui.add_space(4.0);
        ui.separator();
        ui.label(RichText::new("Capas visibles en el visor:").small().strong());
        ui.checkbox(&mut self.show_layer_bg, "Fondo (capa < 0)");
        ui.checkbox(&mut self.show_layer_terrain, "Terreno (tilemap)");
        ui.checkbox(&mut self.show_layer_objects, "Objetos (capa 0..49)");
        ui.checkbox(&mut self.show_layer_hud, "HUD / Interfaz (capa 50+)");

        // 4. Ajuste rápido de capa para la entidad seleccionada.
        if let Some(k) = self.entity
            && let Some(e) = d.doc.entity_mut(k)
        {
            ui.add_space(4.0);
            ui.separator();
            let cur_layer = e
                .get("componentes")
                .and_then(|c| c.get("sprite"))
                .and_then(|s| s.get("capa"))
                .and_then(Value::as_i64)
                .unwrap_or(0);
            ui.label(
                RichText::new(format!("Entidad seleccionada · capa {cur_layer}"))
                    .small()
                    .color(theme::cyan()),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Bajar (−1)").clicked() {
                    set_entity_layer(e, cur_layer - 1);
                    history_label = Some("Cambiar capa");
                }
                if ui.small_button("Subir (+1)").clicked() {
                    set_entity_layer(e, cur_layer + 1);
                    history_label = Some("Cambiar capa");
                }
                if ui.small_button("Al fondo").clicked() {
                    set_entity_layer(e, -10);
                    history_label = Some("Cambiar capa");
                }
                if ui.small_button("Al frente").clicked() {
                    set_entity_layer(e, 50);
                    history_label = Some("Cambiar capa");
                }
            });
        }

        if let Some(lbl) = history_label {
            d.history.record_labeled(before, &d.doc, lbl);
        } else {
            d.history.record_labeled(before, &d.doc, "Cambiar fondo");
        }
    }

    /// Panel emergente de historial de cambios (Deshacer / Rehacer varios pasos de un clic).
    fn history_popover(&mut self, ui: &mut egui::Ui, i: usize) {
        ui.set_min_width(230.0);
        let d = &mut self.docs[i];
        let undo_labels: Vec<String> = d.history.undo_labels().iter().map(|s| (*s).to_owned()).collect();
        let redo_labels: Vec<String> = d.history.redo_labels().iter().map(|s| (*s).to_owned()).collect();

        ui.horizontal(|ui| {
            icons::show(ui, Icon::History, theme::accent());
            ui.label(RichText::new("Historial de cambios").strong());
        });
        ui.separator();

        if undo_labels.is_empty() && redo_labels.is_empty() {
            ui.label(
                RichText::new("Sin cambios recientes en esta escena.")
                    .small()
                    .color(theme::dim()),
            );
            return;
        }

        if !undo_labels.is_empty() {
            ui.label(
                RichText::new("Deshacer hasta (clic para revertir):")
                    .small()
                    .color(theme::dim()),
            );
            let mut undo_n = None;
            for (idx, lbl) in undo_labels.iter().take(12).enumerate() {
                if ui
                    .button(format!("↶ {}. {lbl}", idx + 1))
                    .clicked()
                {
                    undo_n = Some(idx + 1);
                }
            }
            if let Some(n) = undo_n {
                d.history.undo_steps(&mut d.doc, n);
                ui.close();
                return;
            }
        }

        if !redo_labels.is_empty() {
            ui.separator();
            ui.label(
                RichText::new("Rehacer cambios:")
                    .small()
                    .color(theme::dim()),
            );
            let mut redo_n = None;
            for (idx, lbl) in redo_labels.iter().take(10).enumerate() {
                if ui
                    .button(format!("↷ {}. {lbl}", idx + 1))
                    .clicked()
                {
                    redo_n = Some(idx + 1);
                }
            }
            if let Some(n) = redo_n {
                d.history.redo_steps(&mut d.doc, n);
                ui.close();
            }
        }
    }

    fn scene_settings_popover(&mut self, ui: &mut egui::Ui, i: usize, files: &ProjectFiles) {
        ui.set_min_width(240.0);
        let d = &mut self.docs[i];
        let before = d.doc.clone();
        if d.rel == files.start_scene {
            ui.horizontal(|ui| {
                icons::show(ui, Icon::Flag, theme::accent());
                ui.label(
                    RichText::new("Escena inicial del juego")
                        .small()
                        .color(theme::accent()),
                );
            });
        }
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

        if d.doc.has_tilemap {
            ui.separator();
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
                ui.add(egui::DragValue::new(&mut d.doc.tile[0]).range(1..=256));
                ui.label("×");
                ui.add(egui::DragValue::new(&mut d.doc.tile[1]).range(1..=256));
                ui.label("px");
            });
            ui.horizontal(|ui| {
                ui.label(format!("Tamaño: {}×{}", d.doc.width(), d.doc.height()));
                if ui.button("Cambiar…").clicked() {
                    self.resize = Some([d.doc.width(), d.doc.height()]);
                    ui.close();
                }
            });
        }
        d.history.record_labeled(before, &d.doc, "Ajustes de escena");
    }

    fn shortcuts(&mut self, ui: &mut egui::Ui, i: usize) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let d = &mut self.docs[i];
        let has_tilemap = d.doc.has_tilemap;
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
            if has_tilemap {
                if input.consume_key(Modifiers::NONE, Key::B) {
                    self.tool = MapTool::Brush;
                }
                if input.consume_key(Modifiers::NONE, Key::R) {
                    self.tool = MapTool::Rect;
                }
                if input.consume_key(Modifiers::NONE, Key::G) {
                    self.tool = MapTool::Fill;
                }
                if input.consume_key(Modifiers::NONE, Key::E) {
                    self.tool = MapTool::Eraser;
                }
                if input.consume_key(Modifiers::NONE, Key::I) {
                    self.tool = MapTool::Picker;
                }
            }
            if input.consume_key(Modifiers::NONE, Key::V) {
                self.tool = MapTool::Select;
            }
            if input.consume_key(Modifiers::NONE, Key::H) {
                self.show_hitboxes = !self.show_hitboxes;
            }
            if input.consume_key(Modifiers::NONE, Key::C) {
                self.show_camera = !self.show_camera;
            }
            if self.tool == MapTool::Select
                && let Some(k) = self.entity
            {
                if input.consume_key(Modifiers::NONE, Key::Delete)
                    || input.consume_key(Modifiers::NONE, Key::Backspace)
                {
                    let before = d.doc.clone();
                    d.doc.remove_entity(k);
                    d.history.record_labeled(before, &d.doc, "Quitar entidad");
                    self.entity = None;
                } else if input.consume_key(Modifiers::COMMAND, Key::D)
                    && let Some(orig) = d.doc.entities().get(k).cloned()
                {
                    let before = d.doc.clone();
                    let mut copy = orig;
                    if let Some(p) = entity_pos(&copy) {
                        copy["posicion"] = json!([p[0] + d.doc.world_tile(), p[1]]);
                    }
                    self.entity = Some(d.doc.add_entity(copy));
                    d.history.record_labeled(before, &d.doc, "Duplicar entidad");
                } else {
                    // Ajuste fino con flechas (1 px; con Shift: 1 celda).
                    let step = if input.modifiers.shift {
                        d.doc.world_tile()
                    } else {
                        1.0
                    };
                    let mut delta = [0.0_f32, 0.0];
                    if input.consume_key(Modifiers::NONE, Key::ArrowLeft)
                        || input.consume_key(Modifiers::SHIFT, Key::ArrowLeft)
                    {
                        delta[0] -= step;
                    }
                    if input.consume_key(Modifiers::NONE, Key::ArrowRight)
                        || input.consume_key(Modifiers::SHIFT, Key::ArrowRight)
                    {
                        delta[0] += step;
                    }
                    if input.consume_key(Modifiers::NONE, Key::ArrowUp)
                        || input.consume_key(Modifiers::SHIFT, Key::ArrowUp)
                    {
                        delta[1] += step;
                    }
                    if input.consume_key(Modifiers::NONE, Key::ArrowDown)
                        || input.consume_key(Modifiers::SHIFT, Key::ArrowDown)
                    {
                        delta[1] -= step;
                    }
                    if (delta[0] != 0.0 || delta[1] != 0.0)
                        && let Some(p) = d.doc.entities().get(k).and_then(entity_pos)
                    {
                        let before = d.doc.clone();
                        d.doc.set_entity_pos(k, [p[0] + delta[0], p[1] + delta[1]]);
                        d.history.record_labeled(before, &d.doc, "Mover entidad");
                    }
                }
            }
        });
    }

    fn right_panel(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        let ctx = ui.ctx().clone();
        let has_tilemap = self.docs[i].doc.has_tilemap;
        ui.add_space(6.0);

        // Selector claro de herramientas (Terreno vs Objetos).
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("HERRAMIENTAS")
                    .small()
                    .strong()
                    .color(theme::dim()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(match self.tool {
                        MapTool::Brush => "Pincel",
                        MapTool::Rect => "Rectángulo",
                        MapTool::Fill => "Relleno",
                        MapTool::Eraser => "Borrar",
                        MapTool::Picker => "Cuentagotas",
                        MapTool::Select => "Objetos / Mover",
                    })
                    .small()
                    .strong()
                    .color(theme::accent()),
                );
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            if has_tilemap {
                for (tool, icon, tip) in [
                    (MapTool::Brush, Icon::Pencil, "Pincel (B)"),
                    (MapTool::Rect, Icon::RectFilled, "Rectángulo de tiles (R)"),
                    (MapTool::Fill, Icon::Bucket, "Relleno (G)"),
                    (MapTool::Eraser, Icon::Eraser, "Borrar (E · clic derecho)"),
                    (MapTool::Picker, Icon::Picker, "Cuentagotas de tile (I)"),
                ] {
                    if icons::tool_button(ui, icon, self.tool == tool, tip).clicked() {
                        self.tool = tool;
                    }
                }
            }
            if icons::tool_button(
                ui,
                Icon::Hand,
                self.tool == MapTool::Select,
                "Mover entidades (V)",
            )
            .clicked()
            {
                self.tool = MapTool::Select;
            }
        });

        // Cuando hay una entidad seleccionada, mostrar primero Entidades + Inspector
        // para que el alumno vea sus componentes sin hacer scroll; luego la Paleta.
        if (self.tool == MapTool::Select || !has_tilemap) && self.entity.is_some() {
            self.entities_panel(ui, i, root, files);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("PALETA DE OBJETOS")
                        .small()
                        .strong()
                        .color(theme::dim()),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("+ Nuevo")
                        .on_hover_text("Crea un nuevo prefab reutilizable")
                        .clicked()
                    {
                        self.new_prefab_request = true;
                    }
                });
            });
            self.prefab_palette_grid(ui, &ctx, i, root, files, status);
            return;
        }

        // --- Paleta visual arrastrable de Prefabs y Sprites -----------------
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("PALETA DE OBJETOS")
                    .small()
                    .strong()
                    .color(theme::dim()),
            )
            .on_hover_text("Arrastra o haz clic en cualquier prefab o sprite para colocarlo");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("+ Nuevo")
                    .on_hover_text("Crea un nuevo prefab reutilizable")
                    .clicked()
                {
                    self.new_prefab_request = true;
                }
            });
        });
        self.prefab_palette_grid(ui, &ctx, i, root, files, status);

        if self.tool == MapTool::Select || !has_tilemap {
            self.entities_panel(ui, i, root, files);
            return;
        }

        // --- Panel de Terreno / Leyenda -------------------------------------
        ui.separator();
        ui.heading("Leyenda del terreno");
        let legend = self.docs[i].doc.legend.clone();
        let sheet = self.docs[i].doc.image.clone();
        let tile = self.docs[i].doc.tile;
        for entry in &legend {
            ui.horizontal(|ui| {
                let (rect, response) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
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
        if icons::button(ui, Icon::Trash, "Quitar de la leyenda", ButtonStyle::Normal).clicked() {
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

    /// Cuadrícula visual de Prefabs y Sprites arrastrables (o 1 clic para colocar) al lienzo.
    fn prefab_palette_grid(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        i: usize,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) {
        if files.prefabs.is_empty() && files.images.is_empty() {
            ui.label(
                RichText::new("Sin prefabs ni sprites todavía. Crea uno o dibuja en Sprites.")
                    .small()
                    .color(theme::dim()),
            );
            return;
        }
        let mut click_place: Option<DragPayload> = None;
        if !files.prefabs.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for prefab in &files.prefabs {
                    let look = self.look(root, prefab);
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(78.0, 64.0), Sense::click_and_drag());
                    let hov = ui.ctx().animate_bool_with_time(
                        response.id.with("pcard"),
                        response.hovered(),
                        0.12,
                    );
                    let painter = ui.painter();
                    painter.rect_filled(rect, CornerRadius::same(7), theme::editor());
                    let stroke_c = if hov > 0.05 {
                        theme::accent().gamma_multiply(0.4 + 0.6 * hov)
                    } else {
                        theme::border()
                    };
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(7),
                        Stroke::new(1.0 + hov * 0.5, stroke_c),
                        egui::StrokeKind::Inside,
                    );
                    let icon_box = Rect::from_center_size(
                        pos2(rect.center().x, rect.top() + 24.0),
                        vec2(34.0, 34.0),
                    );
                    self.paint_look(painter, ctx, root, icon_box, look, "P", Color32::WHITE);
                    let short = if prefab.chars().count() > 10 {
                        format!("{}…", prefab.chars().take(9).collect::<String>())
                    } else {
                        prefab.clone()
                    };
                    painter.text(
                        pos2(rect.center().x, rect.bottom() - 10.0),
                        Align2::CENTER_CENTER,
                        short,
                        FontId::proportional(11.5),
                        theme::text(),
                    );
                    let payload = DragPayload::Prefab(prefab.clone());
                    if response.drag_started() {
                        egui::DragAndDrop::set_payload(ctx, payload.clone());
                    }
                    if response.dragged() {
                        crate::dnd::paint_drag_pill(ctx, &payload);
                    }
                    if response.clicked() {
                        click_place = Some(payload);
                    }
                    response
                        .on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text(format!(
                            "Prefab «{prefab}»: arrastra al mapa o haz clic para colocar en el centro"
                        ));
                }
            });
        }

        // Sprites (.png) del proyecto listos para arrastrar o colocar con 1 clic.
        if !files.images.is_empty() {
            ui.add_space(4.0);
            ui.label(
                RichText::new("SPRITES (imágenes)")
                    .small()
                    .strong()
                    .color(theme::dim()),
            );
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for img in &files.images {
                    let look = PrefabLook::Image {
                        image: img.clone(),
                        frame: project::frame_size_for(root, img),
                    };
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(78.0, 64.0), Sense::click_and_drag());
                    let hov = ui.ctx().animate_bool_with_time(
                        response.id.with("icard"),
                        response.hovered(),
                        0.12,
                    );
                    let painter = ui.painter();
                    painter.rect_filled(rect, CornerRadius::same(7), theme::editor());
                    let stroke_c = if hov > 0.05 {
                        theme::violet().gamma_multiply(0.5 + 0.5 * hov)
                    } else {
                        theme::border()
                    };
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(7),
                        Stroke::new(1.0 + hov * 0.5, stroke_c),
                        egui::StrokeKind::Inside,
                    );
                    let icon_box = Rect::from_center_size(
                        pos2(rect.center().x, rect.top() + 24.0),
                        vec2(34.0, 34.0),
                    );
                    self.paint_look(painter, ctx, root, icon_box, look, "I", Color32::WHITE);
                    let stem = Path::new(img)
                        .file_stem()
                        .map_or_else(|| img.clone(), |s| s.to_string_lossy().into_owned());
                    let short = if stem.chars().count() > 10 {
                        format!("{}…", stem.chars().take(9).collect::<String>())
                    } else {
                        stem
                    };
                    painter.text(
                        pos2(rect.center().x, rect.bottom() - 10.0),
                        Align2::CENTER_CENTER,
                        short,
                        FontId::proportional(11.5),
                        theme::text(),
                    );
                    let payload = DragPayload::Image(img.clone());
                    if response.drag_started() {
                        egui::DragAndDrop::set_payload(ctx, payload.clone());
                    }
                    if response.dragged() {
                        crate::dnd::paint_drag_pill(ctx, &payload);
                    }
                    if response.clicked() {
                        click_place = Some(payload);
                    }
                    response
                        .on_hover_cursor(egui::CursorIcon::Grab)
                        .on_hover_text(format!(
                            "Sprite «{img}»: arrastra al mapa o haz clic para colocarlo en la escena"
                        ));
                }
            });
        }

        if let Some(payload) = click_place {
            let d = &self.docs[i];
            let center = [
                (d.doc.width() as f32 * d.doc.world_tile() / 2.0).round(),
                (d.doc.height() as f32 * d.doc.world_tile() / 2.0).round(),
            ];
            self.handle_canvas_drop(i, root, &payload, center, status);
        }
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
                let c = theme::dim().gamma_multiply(0.85 * tint.a() as f32 / 255.0);
                painter.circle_stroke(rect.center(), rect.width() * 0.34, Stroke::new(1.5, c));
                painter.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    mark,
                    FontId::monospace(rect.height() * 0.45),
                    c,
                );
            }
        }
    }

    /// Dibuja el gizmo de colisión de una entidad (verde sólido, ámbar sensor).
    fn paint_entity_hitbox(
        &mut self,
        painter: &egui::Painter,
        root: &Path,
        e: &Value,
        center: Pos2,
        px_per_unit: f32,
    ) {
        let col = e
            .pointer("/componentes/colisionador")
            .cloned()
            .or_else(|| {
                let p = e.get("prefab").and_then(Value::as_str)?;
                self.prefab_json(root, p)?
                    .pointer("/componentes/colisionador")
                    .cloned()
            });
        let Some(col) = col.and_then(|v| v.as_object().cloned()) else {
            return;
        };
        let sensor = col.get("sensor").and_then(Value::as_bool).unwrap_or(false);
        let color = if sensor {
            theme::amber()
        } else {
            theme::ok()
        };
        let offset = col
            .get("desplazamiento")
            .and_then(Value::as_array)
            .and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32]))
            .unwrap_or([0.0, 0.0]);
        let c = pos2(
            center.x + offset[0] * px_per_unit,
            center.y - offset[1] * px_per_unit,
        );
        let shape = col.get("forma").and_then(Value::as_str).unwrap_or("caja");
        if shape == "circulo" {
            let r = col.get("radio").and_then(Value::as_f64).unwrap_or(8.0) as f32 * px_per_unit;
            painter.circle_stroke(c, r, Stroke::new(1.5, color));
            painter.circle_filled(c, r, color.gamma_multiply(0.12));
        } else {
            let sz = col
                .get("tamano")
                .and_then(Value::as_array)
                .and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32]))
                .unwrap_or([16.0, 16.0]);
            let r = Rect::from_center_size(c, vec2(sz[0] * px_per_unit, sz[1] * px_per_unit));
            painter.rect_filled(r, 0.0, color.gamma_multiply(0.12));
            painter.rect_stroke(r, 0.0, Stroke::new(1.5, color), egui::StrokeKind::Inside);
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui, i: usize, root: &Path, status: &mut Status) {
        let ctx = ui.ctx().clone();
        let (has_tilemap, cols, rows, tile, sheet, bg) = {
            let d = &self.docs[i].doc;
            let bg = d
                .value
                .get("fondo")
                .and_then(|v| v.as_str())
                .and_then(project::parse_hex)
                .map_or(theme::editor(), |c| Color32::from_rgb(c[0], c[1], c[2]));
            (
                d.has_tilemap,
                d.width().max(1),
                d.height().max(1),
                d.tile,
                d.image.clone(),
                bg,
            )
        };
        let avail = ui.available_size();
        let default_zoom = *self.docs[i].zoom.get_or_insert_with(|| {
            let fit = ((avail.x - 32.0) / (cols as f32 * tile[0] as f32))
                .min((avail.y - 44.0) / (rows as f32 * tile[1] as f32));
            (fit * 2.0).floor().clamp(1.0, 8.0) / 2.0
        });
        // Ctrl + rueda: zoom suave sobre el mapa.
        let zoom_delta = ui.input(|inp| inp.zoom_delta());
        if zoom_delta != 1.0 && ui.rect_contains_pointer(ui.max_rect()) {
            let next = ((default_zoom * zoom_delta) * 4.0).round() / 4.0;
            self.docs[i].zoom = Some(next.clamp(0.5, 8.0));
        }
        let zoom = self.docs[i].zoom.unwrap_or(default_zoom);
        let cell = vec2(tile[0] as f32, tile[1] as f32) * zoom;
        let size = vec2(cols as f32 * cell.x, rows as f32 * cell.y);

        let canvas_avail = ui.available_rect_before_wrap();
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
                let mut legend_prefab_boxes: Vec<(usize, usize, char, String, Rect)> = Vec::new();
                if has_tilemap && self.show_layer_terrain {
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
                            let entry = doc.entry(key);
                            self.paint_cell(
                                &painter,
                                &ctx,
                                root,
                                &sheet,
                                tile,
                                cell_rect,
                                entry,
                                key,
                            );
                            if let Some(ent) = entry {
                                if self.show_hitboxes && ent.solid {
                                    painter.rect_stroke(
                                        cell_rect,
                                        0.0,
                                        Stroke::new(1.0, theme::error().gamma_multiply(0.55)),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if let Some(prefab) = &ent.prefab {
                                    legend_prefab_boxes.push((
                                        c,
                                        r,
                                        key,
                                        prefab.clone(),
                                        cell_rect,
                                    ));
                                }
                            }
                        }
                    }
                }
                if self.show_grid {
                    let grid = Stroke::new(1.0, Color32::from_white_alpha(20));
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
                    Stroke::new(1.5, theme::border()),
                    egui::StrokeKind::Outside,
                );

                // Gizmo del encuadre de cámara.
                if self.show_camera {
                    let wt = doc.world_tile();
                    let px_per_u = cell.x / wt;
                    let cam_px = vec2(
                        self.camera_preview_size[0] * px_per_u,
                        self.camera_preview_size[1] * px_per_u,
                    );
                    let cam_rect = Rect::from_center_size(rect.center(), cam_px);
                    painter.rect_stroke(
                        cam_rect,
                        2.0,
                        Stroke::new(1.5, theme::cyan().gamma_multiply(0.85)),
                        egui::StrokeKind::Inside,
                    );
                    painter.text(
                        cam_rect.left_top() + vec2(5.0, 4.0),
                        Align2::LEFT_TOP,
                        format!(
                            "Cámara {:.0}×{:.0}",
                            self.camera_preview_size[0], self.camera_preview_size[1]
                        ),
                        FontId::proportional(11.0),
                        theme::cyan(),
                    );
                }

                let to_cell = |p: Pos2| -> Option<(usize, usize)> {
                    let x = ((p.x - rect.left()) / cell.x).floor();
                    let y = ((p.y - rect.top()) / cell.y).floor();
                    (x >= 0.0 && y >= 0.0 && (x as usize) < cols && (y as usize) < rows)
                        .then_some((x as usize, y as usize))
                };

                let wt = doc.world_tile();
                let px_per_unit = cell.x / wt;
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

                if let Some(p) = response.hover_pos() {
                    let w = to_world(p);
                    if let Some((c, r)) = to_cell(p) {
                        self.hover_coords = Some((c + 1, r + 1, w));
                    }
                }

                // Dibujar entidades sueltas ordenadas por capa (fondo < 0, objetos 0..49, HUD 50+).
                let selecting = self.tool == MapTool::Select || !has_tilemap;
                let tint = if selecting {
                    Color32::WHITE
                } else {
                    Color32::from_white_alpha(200)
                };
                let mut ordered: Vec<(i64, usize)> = doc
                    .entities()
                    .iter()
                    .enumerate()
                    .map(|(k, e)| (self.entity_layer(root, e), k))
                    .collect();
                ordered.sort_by_key(|&(layer, k)| (layer, k));

                let mut boxes = Vec::new();
                for (layer, k) in ordered {
                    let visible = if layer < 0 {
                        self.show_layer_bg
                    } else if layer >= 50 {
                        self.show_layer_hud
                    } else {
                        self.show_layer_objects
                    };
                    if !visible {
                        continue;
                    }
                    let e = &doc.entities()[k];
                    let Some(p) = entity_pos(e) else {
                        continue;
                    };
                    let center = to_screen(p);
                    let is_bg_backdrop =
                        e.get("nombre").and_then(Value::as_str) == Some("fondo_escena");
                    let draw_size = if is_bg_backdrop {
                        e.pointer("/componentes/sprite/tamano")
                            .and_then(Value::as_array)
                            .and_then(|a| {
                                Some(vec2(
                                    a.first()?.as_f64()? as f32 * px_per_unit,
                                    a.get(1)?.as_f64()? as f32 * px_per_unit,
                                ))
                            })
                            .unwrap_or(size)
                    } else {
                        cell
                    };
                    let r = Rect::from_center_size(center, draw_size);
                    let look = self.entity_look(root, e);
                    self.paint_look(&painter, &ctx, root, r, look, "E", tint);
                    if self.show_hitboxes && !is_bg_backdrop {
                        self.paint_entity_hitbox(&painter, root, e, center, px_per_unit);
                    }
                    if selecting && self.entity == Some(k) {
                        painter.rect_stroke(
                            r.expand(2.5),
                            3.0,
                            Stroke::new(2.0, theme::accent()),
                            egui::StrokeKind::Outside,
                        );
                    }
                    if self.show_labels && zoom >= 1.25 && !is_bg_backdrop {
                        let lbl = entity_label(e);
                        painter.text(
                            pos2(r.center().x, r.top() - 3.0),
                            Align2::CENTER_BOTTOM,
                            lbl,
                            FontId::proportional(10.5),
                            theme::text().gamma_multiply(0.85),
                        );
                    }
                    // Evita arrastrar accidentalmente el fondo de escena al hacer clic en vacío.
                    if !is_bg_backdrop || self.entity == Some(k) {
                        boxes.push((k, r));
                    }
                }

                // Resaltar celda de leyenda seleccionada (si hay).
                if selecting && let Some(sel_cell) = &self.legend_cell {
                    let r = Rect::from_min_size(
                        pos2(
                            rect.left() + sel_cell.col as f32 * cell.x,
                            rect.top() + sel_cell.row as f32 * cell.y,
                        ),
                        cell,
                    );
                    painter.rect_stroke(
                        r.expand(2.0),
                        3.0,
                        Stroke::new(2.0, theme::cyan()),
                        egui::StrokeKind::Outside,
                    );
                }

                // Animación de onda al soltar un objeto por Drag & Drop.
                if let Some(pulse) = &self.drop_pulse {
                    let age = pulse.at.elapsed().as_secs_f32();
                    if age < 0.45 {
                        let t = age / 0.45;
                        let center = to_screen(pulse.world_pos);
                        let radius = cell.x * (0.4 + t * 0.9);
                        painter.circle_stroke(
                            center,
                            radius,
                            Stroke::new(2.5 * (1.0 - t), theme::cyan().gamma_multiply(1.0 - t)),
                        );
                        ctx.request_repaint();
                    } else {
                        self.drop_pulse = None;
                    }
                }

                // --- Zona de caída Drag & Drop (Prefabs e Imágenes) ---------
                if let Some(payload) = egui::DragAndDrop::payload::<DragPayload>(&ctx)
                    && matches!(
                        payload.as_ref(),
                        DragPayload::Prefab(_) | DragPayload::Image(_)
                    )
                    && let Some(pointer) = ctx
                        .pointer_latest_pos()
                        .or_else(|| ctx.pointer_interact_pos())
                    && outer.contains(pointer)
                {
                    let clamped_ptr = pos2(
                        pointer.x.clamp(rect.left() + cell.x * 0.5, (rect.right() - cell.x * 0.5).max(rect.left())),
                        pointer.y.clamp(rect.top() + cell.y * 0.5, (rect.bottom() - cell.y * 0.5).max(rect.top())),
                    );
                    let snap = !ui.input(|inp| inp.modifiers.alt);
                    let mut world = to_world(clamped_ptr);
                    if snap {
                        world = world.map(|v| (v / wt).floor() * wt + wt * 0.5);
                    }
                    let ghost_center = to_screen(world);
                    let ghost_rect = Rect::from_center_size(ghost_center, cell);
                    let ghost_look = match payload.as_ref() {
                        DragPayload::Prefab(p) => self.look(root, p),
                        DragPayload::Image(img) => PrefabLook::Image {
                            image: img.clone(),
                            frame: project::frame_size_for(root, img),
                        },
                        _ => PrefabLook::Nothing,
                    };
                    self.paint_look(
                        &painter,
                        &ctx,
                        root,
                        ghost_rect,
                        ghost_look,
                        "+",
                        Color32::from_white_alpha(185),
                    );
                    painter.rect_stroke(
                        ghost_rect.expand(1.5),
                        3.0,
                        Stroke::new(2.0, theme::cyan()),
                        egui::StrokeKind::Outside,
                    );

                    // Al soltar el ratón, colocamos el objeto en el mapa!
                    if ui.input(|inp| inp.pointer.any_released())
                        && let Some(dropped) =
                            egui::DragAndDrop::take_payload::<DragPayload>(&ctx)
                    {
                        self.handle_canvas_drop(i, root, dropped.as_ref(), world, status);
                    }
                    return;
                }

                if selecting {
                    self.select_interaction(
                        ui,
                        &response,
                        i,
                        root,
                        &boxes,
                        &legend_prefab_boxes,
                        to_world,
                        wt,
                    );
                    return;
                }

                // --- Interacción de herramientas de Terreno -----------------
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
                    // Vista previa de rectángulo mientras se arrastra.
                    if self.tool == MapTool::Rect
                        && let Some((sc, sr)) = self.docs[i].rect_start
                    {
                        let c0 = sc.min(c);
                        let c1 = sc.max(c);
                        let r0 = sr.min(r);
                        let r1 = sr.max(r);
                        let preview_rect = Rect::from_min_max(
                            pos2(
                                rect.left() + c0 as f32 * cell.x,
                                rect.top() + r0 as f32 * cell.y,
                            ),
                            pos2(
                                rect.left() + (c1 + 1) as f32 * cell.x,
                                rect.top() + (r1 + 1) as f32 * cell.y,
                            ),
                        );
                        painter.rect_filled(
                            preview_rect,
                            0.0,
                            theme::accent().gamma_multiply(0.22),
                        );
                        painter.rect_stroke(
                            preview_rect,
                            0.0,
                            Stroke::new(2.0, theme::accent()),
                            egui::StrokeKind::Inside,
                        );
                    }
                }

                let (primary, secondary, alt) = ui.input(|inp| {
                    (
                        inp.pointer.primary_down(),
                        inp.pointer.secondary_down(),
                        inp.modifiers.alt,
                    )
                });
                let down = response.is_pointer_button_down_on() && (primary || secondary);
                let target = response
                    .interact_pointer_pos()
                    .or(response.hover_pos())
                    .and_then(to_cell);

                // Cuentagotas (I o Alt+clic).
                if (self.tool == MapTool::Picker || alt)
                    && (response.clicked() || (down && primary))
                    && let Some((c, r)) = target
                    && let Some(key) = self.docs[i].doc.get(c, r)
                    && self.docs[i].doc.entry(key).is_some()
                {
                    self.selected = key;
                    if self.tool == MapTool::Picker {
                        self.tool = MapTool::Brush;
                    }
                    return;
                }

                // Herramienta Rectángulo (R).
                if self.tool == MapTool::Rect {
                    if response.drag_started() && primary {
                        self.docs[i].rect_start = target;
                    }
                    if !primary
                        && let Some((sc, sr)) = self.docs[i].rect_start.take()
                        && let Some((ec, er)) = target
                    {
                        let d = &mut self.docs[i];
                        let before = d.doc.clone();
                        for row in sr.min(er)..=sr.max(er) {
                            for col in sc.min(ec)..=sc.max(ec) {
                                d.doc.set(col, row, self.selected);
                            }
                        }
                        d.history.record_labeled(before, &d.doc, "Pintar terreno");
                    }
                    return;
                }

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
                    d.history.record_labeled(before, &d.doc, "Pintar terreno");
                }
            });

        // Escuadras HUD animadas en las 4 esquinas del visor de escena.
        let dragging_asset = egui::DragAndDrop::payload::<DragPayload>(&ctx).is_some();
        let bracket_color = if dragging_asset {
            theme::accent()
        } else {
            theme::accent().gamma_multiply(0.35)
        };
        icons::paint_hud_brackets(
            ui.painter(),
            canvas_avail.shrink(8.0),
            bracket_color,
            if dragging_asset { 22.0 } else { 15.0 },
            if dragging_asset { 2.4 } else { 1.5 },
        );

        // Si es una escena en blanco sin entidades ni tilemap, mostrar tarjetas de inicio rápido.
        if !has_tilemap && self.docs[i].doc.entities().is_empty() && !dragging_asset {
            self.paint_empty_stage_overlay(ui, i, canvas_avail, status);
        }

        // Chip de guía contextual no intrusivo abajo a la izquierda.
        self.paint_contextual_guide(ui, i, root, canvas_avail);

        // Píldora flotante HUD abajo a la derecha con coordenadas y zoom.
        self.paint_canvas_hud_pill(ui, i, canvas_avail, zoom);
    }

    fn paint_empty_stage_overlay(
        &mut self,
        ui: &mut egui::Ui,
        i: usize,
        area: Rect,
        status: &mut Status,
    ) {
        if area.width() < 340.0 || area.height() < 220.0 {
            return;
        }
        let card_w = area.width().min(430.0) - 32.0;
        let card_pos = pos2(
            area.center().x - card_w * 0.5,
            area.center().y - 105.0,
        );
        egui::Area::new(Id::unique(("escena_vacia_hud", self.docs[i].rel.as_str())))
            .order(egui::Order::Middle)
            .fixed_pos(card_pos)
            .show(ui.ctx(), |ui| {
                let frame = egui::Frame::new()
                    .fill(theme::panel().gamma_multiply(0.95))
                    .stroke(Stroke::new(1.2, theme::accent().gamma_multiply(0.55)))
                    .corner_radius(12.0)
                    .inner_margin(egui::Margin::same(18));
                let resp = frame.show(ui, |ui| {
                    ui.set_width(card_w);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("ESCENARIO LISTO")
                                .small()
                                .strong()
                                .color(theme::accent()),
                        );
                        ui.add_space(2.0);
                        ui.heading("Tu lienzo está en blanco");
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Arrastra prefabs o imágenes aquí desde el panel lateral, o empieza con 1 clic:",
                            )
                            .small()
                            .color(theme::dim()),
                        );
                        ui.add_space(12.0);
                        ui.horizontal_wrapped(|ui| {
                            let d = &mut self.docs[i];
                            let center = [
                                (d.doc.width() as f32 * d.doc.world_tile() / 2.0).round(),
                                (d.doc.height() as f32 * d.doc.world_tile() / 2.0).round(),
                            ];
                            if icons::button(
                                ui,
                                Icon::Plus,
                                "Añadir objeto",
                                ButtonStyle::Primary(theme::accent()),
                            )
                            .on_hover_text("Coloca un objeto editable en el centro del escenario")
                            .clicked()
                            {
                                let before = d.doc.clone();
                                let idx = d.doc.add_entity(json!({
                                    "nombre": "objeto_1",
                                    "posicion": center,
                                    "componentes": {
                                        "sprite": { "color": "#38e6ff", "tamano": [16, 16] },
                                        "colisionador": { "forma": "caja", "tamano": [16, 16] }
                                    }
                                }));
                                d.history.record_labeled(before, &d.doc, "Colocar objeto");
                                self.tool = MapTool::Select;
                                self.entity = Some(idx);
                                self.drop_pulse = Some(DropPulse {
                                    world_pos: center,
                                    at: Instant::now(),
                                });
                                status.live("Objeto colocado · haz doble clic para programarlo");
                            }
                            if icons::button(
                                ui,
                                Icon::Code,
                                "Crear jugador + Python",
                                ButtonStyle::Normal,
                            )
                            .on_hover_text("Crea un personaje jugable y abre su script Python")
                            .clicked()
                            {
                                let before = d.doc.clone();
                                let scene_rel = d.rel.clone();
                                let idx = d.doc.add_entity(json!({
                                    "nombre": "jugador",
                                    "posicion": center,
                                    "componentes": {
                                        "sprite": { "color": "#22e58b", "tamano": [16, 16] },
                                        "colisionador": { "forma": "caja", "tamano": [14, 14] },
                                        "personaje": {}
                                    }
                                }));
                                d.history.record_labeled(before, &d.doc, "Crear jugador");
                                self.tool = MapTool::Select;
                                self.entity = Some(idx);
                                self.script_request = Some(MapScriptRequest::CreateForEntity {
                                    scene_rel,
                                    entity_index: idx,
                                    stem: "jugador".to_owned(),
                                    template_kind: ScriptTemplateKind::Character,
                                });
                            }
                        });
                    });
                });
                icons::paint_hud_brackets(
                    ui.painter(),
                    resp.response.rect.shrink(4.0),
                    theme::accent().gamma_multiply(0.5),
                    10.0,
                    1.2,
                );
            });
    }

    /// Chip de guía contextual de 1 línea en la esquina inferior izquierda del lienzo.
    fn paint_contextual_guide(&mut self, ui: &mut egui::Ui, i: usize, root: &Path, area: Rect) {
        if !self.show_guide_tip || area.width() < 460.0 || area.height() < 120.0 {
            return;
        }
        let d = &self.docs[i];
        let tip = if !d.doc.has_tilemap && d.doc.entities().is_empty() {
            "Paso 1: Elige un fondo en «Fondos y Capas» o arrastra un objeto al escenario."
        } else if d.doc.has_tilemap && self.tool != MapTool::Select {
            "Terreno: clic izquierdo pinta · clic derecho borra · tecla V vuelve a Mover objetos."
        } else if let Some(k) = self.entity
            && let Some(e) = d.doc.entities().get(k)
        {
            if inspector::resolve_entity_script(root, e).is_none() {
                "Siguiente paso: doble clic en el objeto o «Crear y programar script» en el Inspector."
            } else {
                "Consejo: arrastra para mover (Ctrl ajusta a celda) · Ctrl+D duplica · F5 prueba."
            }
        } else {
            "Haz clic en un objeto para editar sus componentes o arrastra desde la Paleta."
        };

        let guide_pos = pos2(area.left() + 12.0, area.bottom() - 34.0);
        let max_w = (area.width() - 270.0).max(180.0);
        egui::Area::new(Id::unique(("guia_contextual", d.rel.as_str())))
            .order(egui::Order::Middle)
            .fixed_pos(guide_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(theme::surface().gamma_multiply(0.90))
                    .stroke(Stroke::new(1.0, theme::accent().gamma_multiply(0.45)))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.set_max_width(max_w);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new("●").small().color(theme::cyan()));
                            ui.label(RichText::new(tip).small().color(theme::text()));
                            if ui
                                .small_button("Ocultar")
                                .on_hover_text("Ocultar guía contextual")
                                .clicked()
                            {
                                self.show_guide_tip = false;
                            }
                        });
                    });
            });
    }

    fn paint_canvas_hud_pill(&mut self, ui: &mut egui::Ui, i: usize, area: Rect, zoom: f32) {
        let hud_pos = pos2(area.right() - 235.0, area.bottom() - 34.0);
        egui::Area::new(Id::unique(("mapa_hud", self.docs[i].rel.as_str())))
            .order(egui::Order::Middle)
            .fixed_pos(hud_pos)
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(theme::surface().gamma_multiply(0.92))
                    .stroke(Stroke::new(1.0, theme::border()))
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(8, 3))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if let Some((c, r, w)) = self.hover_coords {
                                ui.label(
                                    RichText::new(format!("({c},{r}) · {:.0},{:.0}", w[0], w[1]))
                                        .small()
                                        .monospace()
                                        .color(theme::dim()),
                                );
                            }
                            if ui.small_button("−").clicked() {
                                self.docs[i].zoom = Some((zoom - 0.5).clamp(0.5, 8.0));
                            }
                            ui.label(
                                RichText::new(format!("{:.0}%", zoom * 100.0))
                                    .small()
                                    .monospace(),
                            );
                            if ui.small_button("+").clicked() {
                                self.docs[i].zoom = Some((zoom + 0.5).clamp(0.5, 8.0));
                            }
                        });
                    });
            });
    }

    fn handle_canvas_drop(
        &mut self,
        i: usize,
        root: &Path,
        payload: &DragPayload,
        world: [f32; 2],
        status: &mut Status,
    ) {
        let prefab_name = match payload {
            DragPayload::Prefab(name) => name.clone(),
            DragPayload::Image(img_rel) => {
                // Crear prefab automático a partir de la imagen si aún no existe.
                let stem = Path::new(img_rel)
                    .file_stem()
                    .map_or_else(|| "objeto".to_owned(), |s| s.to_string_lossy().into_owned());
                let clean: String = stem
                    .chars()
                    .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' })
                    .collect();
                let name = if valid_name(&clean) {
                    clean
                } else {
                    "objeto".to_owned()
                };
                let prefab_path = full(root, &format!("prefabs/{name}.json"));
                if !prefab_path.exists() {
                    let frame = project::frame_size_for(root, img_rel);
                    let mut sprite = json!({ "imagen": img_rel });
                    if let Some(f) = frame {
                        sprite["cuadro"] = json!(f);
                    }
                    let size = frame.unwrap_or([16, 16]);
                    let val = json!({
                        "componentes": {
                            "sprite": sprite,
                            "colisionador": { "forma": "caja", "tamano": size },
                            "etiquetas": [name],
                        }
                    });
                    let _ = std::fs::create_dir_all(prefab_path.parent().unwrap_or(root));
                    let _ = std::fs::write(&prefab_path, json_fmt::to_pretty(&val));
                    self.looks.remove(&name);
                    self.prefab_json_cache.remove(&name);
                    self.refresh_needed = true;
                }
                name
            }
            _ => return,
        };
        let d = &mut self.docs[i];
        let before = d.doc.clone();
        let rounded = [(world[0] * 2.0).round() / 2.0, (world[1] * 2.0).round() / 2.0];
        let idx = d
            .doc
            .add_entity(json!({ "prefab": prefab_name, "posicion": rounded }));
        d.history
            .record_labeled(before, &d.doc, format!("Colocar «{prefab_name}»"));
        self.tool = MapTool::Select;
        self.entity = Some(idx);
        self.legend_cell = None;
        self.drop_pulse = Some(DropPulse {
            world_pos: rounded,
            at: Instant::now(),
        });
        status.live(format!(
            "Colocado «{prefab_name}» en ({:.0}, {:.0}) · doble clic para programar",
            rounded[0], rounded[1]
        ));
    }

    /// Herramienta «Mover»: seleccionar, arrastrar y doble clic para programar.
    #[allow(clippy::too_many_arguments)]
    fn select_interaction(
        &mut self,
        ui: &mut egui::Ui,
        response: &egui::Response,
        i: usize,
        root: &Path,
        boxes: &[(usize, Rect)],
        legend_boxes: &[(usize, usize, char, String, Rect)],
        to_world: impl Fn(Pos2) -> [f32; 2],
        wt: f32,
    ) {
        let hit_at = |p: Pos2| boxes.iter().rev().find(|(_, r)| r.contains(p)).copied();
        let legend_hit_at = |p: Pos2| legend_boxes.iter().rev().find(|(_, _, _, _, r)| r.contains(p));

        if self.dragging.is_none()
            && let Some(p) = response.hover_pos()
        {
            if let Some((k, _)) = hit_at(p) {
                let e = &self.docs[i].doc.entities()[k];
                let pos = entity_pos(e)
                    .map_or_else(String::new, |p| format!(" en ({}, {})", p[0], p[1]));
                response.clone().on_hover_text_at_pointer(format!(
                    "{}{pos}\nDoble clic: abrir o crear código Python",
                    entity_label(e)
                ));
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            } else if let Some((_, _, _, prefab, _)) = legend_hit_at(p) {
                response.clone().on_hover_text_at_pointer(format!(
                    "Prefab «{prefab}» (de la leyenda)\nClic: inspeccionar · Doble clic: abrir código"
                ));
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }

        // Doble clic: abrir o crear script Python directamente!
        if response.double_clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            if let Some((k, _)) = hit_at(pos) {
                self.entity = Some(k);
                self.legend_cell = None;
                let e = self.docs[i].doc.entities()[k].clone();
                if let Some(spec) = inspector::resolve_entity_script(root, &e)
                    && let Some(rel) = inspector::script_spec_to_rel(&spec)
                {
                    self.script_request = Some(MapScriptRequest::Open(rel));
                } else {
                    let stem = suggested_stem_for(&e);
                    self.script_request = Some(MapScriptRequest::CreateForEntity {
                        scene_rel: self.docs[i].rel.clone(),
                        entity_index: k,
                        stem,
                        template_kind: ScriptTemplateKind::Generic,
                    });
                }
                return;
            } else if let Some((_, _, _, prefab, _)) = legend_hit_at(pos) {
                if let Some(spec) = inspector::resolve_prefab_script(root, prefab)
                    && let Some(rel) = inspector::script_spec_to_rel(&spec)
                {
                    self.script_request = Some(MapScriptRequest::Open(rel));
                } else {
                    self.script_request =
                        Some(MapScriptRequest::Open(format!("prefabs/{prefab}.json")));
                }
                return;
            }
        }

        if response.clicked()
            && let Some(pos) = response.interact_pointer_pos()
        {
            if let Some((k, _)) = hit_at(pos) {
                self.entity = Some(k);
                self.legend_cell = None;
            } else if let Some((col, row, key, prefab, _)) = legend_hit_at(pos) {
                self.entity = None;
                self.legend_cell = Some(SelectedLegendCell {
                    col: *col,
                    row: *row,
                    key: *key,
                    prefab: prefab.clone(),
                });
            } else {
                self.entity = None;
                self.legend_cell = None;
            }
        }

        if response.drag_started() {
            let origin = ui.input(|inp| inp.pointer.press_origin());
            let hit = origin.and_then(hit_at);
            if let Some((k, _)) = hit {
                self.entity = Some(k);
                self.legend_cell = None;
            }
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
                d.history.record_labeled(before, &d.doc, "Mover entidad");
            }
        }
    }

    fn entity_layer(&mut self, root: &Path, e: &Value) -> i64 {
        if let Some(layer) = e
            .pointer("/componentes/sprite/capa")
            .and_then(Value::as_i64)
        {
            return layer;
        }
        if let Some(prefab) = e.get("prefab").and_then(Value::as_str)
            && let Some(pjson) = self.prefab_json(root, prefab)
            && let Some(layer) = pjson
                .pointer("/componentes/sprite/capa")
                .and_then(Value::as_i64)
        {
            return layer;
        }
        0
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

    /// Lista de entidades e Inspector Visual (sin JSON obligatorio).
    fn entities_panel(&mut self, ui: &mut egui::Ui, i: usize, root: &Path, files: &ProjectFiles) {
        ui.separator();
        let d = &mut self.docs[i];
        let before = d.doc.clone();
        let center = [
            (d.doc.width() as f32 * d.doc.world_tile() / 2.0).round(),
            (d.doc.height() as f32 * d.doc.world_tile() / 2.0).round(),
        ];
        ui.horizontal(|ui| {
            ui.label(RichText::new("ENTIDADES").small().strong().color(theme::dim()))
                .on_hover_text(
                    "Arrastra en el mapa para mover (Ctrl: ajustar a celda) · Doble clic: código · Ctrl+D: duplicar · Supr: quitar",
                );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.menu_button("+ Añadir entidad", |ui| {
                    for p in &files.prefabs {
                        if ui.button(format!("Prefab {p}")).clicked() {
                            self.entity =
                                Some(d.doc.add_entity(json!({ "prefab": p, "posicion": center })));
                            self.legend_cell = None;
                            ui.close();
                        }
                    }
                    ui.separator();
                    if ui.button("Vacía (solo un script, sin posición)").clicked() {
                        self.entity = Some(
                            d.doc
                                .add_entity(json!({ "nombre": "nueva", "componentes": {} })),
                        );
                        self.legend_cell = None;
                        ui.close();
                    }
                });
            });
        });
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
                self.legend_cell = None;
            }
        }

        // Inspección rápida de una entidad nacida de la leyenda del tilemap.
        if self.entity.is_none()
            && let Some(sel) = self.legend_cell.clone()
        {
            ui.separator();
            ui.heading(format!("Objeto de leyenda «{}»", sel.prefab));
            ui.label(
                RichText::new(format!(
                    "Celda ({}, {}) · letra '{}'",
                    sel.col + 1,
                    sel.row + 1,
                    sel.key
                ))
                .small()
                .color(theme::dim()),
            );
            if let Some(spec) = inspector::resolve_prefab_script(root, &sel.prefab)
                && let Some(rel) = inspector::script_spec_to_rel(&spec)
                && icons::button(
                    ui,
                    Icon::Code,
                    &format!("Editar código ({spec})"),
                    ButtonStyle::Primary(theme::accent()),
                )
                .clicked()
            {
                self.script_request = Some(MapScriptRequest::Open(rel));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button("Abrir prefab").clicked() {
                    self.script_request = Some(MapScriptRequest::Open(format!(
                        "prefabs/{}.json",
                        sel.prefab
                    )));
                }
                if ui
                    .button("Convertir a entidad libre")
                    .on_hover_text(
                        "La saca del tilemap para moverla libremente y personalizar sus variables",
                    )
                    .clicked()
                {
                    let wt = d.doc.world_tile();
                    let wx = (sel.col as f32 + 0.5) * wt;
                    let wy = ((d.doc.height() - 1 - sel.row) as f32 + 0.5) * wt;
                    // Sustituir la celda por suelo vacío '.' (si existe en leyenda) o EMPTY.
                    d.doc.set(sel.col, sel.row, EMPTY);
                    let idx = d.doc.add_entity(json!({
                        "prefab": sel.prefab,
                        "posicion": [wx, wy]
                    }));
                    self.entity = Some(idx);
                    self.legend_cell = None;
                }
            });
        }

        if let Some(k) = self.entity {
            ui.separator();
            let (mut duplicate, mut remove) = (false, false);
            ui.horizontal(|ui| {
                ui.heading("Inspector");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    remove = icons::button(ui, Icon::Trash, "Quitar", ButtonStyle::Normal)
                        .on_hover_text("Supr")
                        .clicked();
                    duplicate = ui.button("Duplicar").on_hover_text("Ctrl+D").clicked();
                });
            });
            let scene_rel = d.rel.clone();
            let e = d.doc.entity_mut(k).expect("existe");
            let copy = Value::Object(e.clone());
            entity_inspector(ui, e, files);
            ui.add_space(4.0);

            let inherited_prefab_name = e
                .get("prefab")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let inherited_comps = inherited_prefab_name
                .as_deref()
                .map(|p| inspector::resolve_prefab_components(root, p));
            let inherited = inherited_prefab_name
                .as_deref()
                .zip(inherited_comps.as_ref())
                .map(|(name, comps)| inspector::InheritedPrefab { name, comps });
            let suggested_stem = suggested_stem_for(&Value::Object(e.clone()));
            let mut comps = e
                .get("componentes")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();

            let (vis_changed, action) = inspector::visual_components_ui(
                ui,
                root,
                &mut comps,
                inherited,
                &suggested_stem,
                files,
                &mut self.new_tag_buf,
            );
            if vis_changed {
                if comps.is_empty() {
                    e.shift_remove("componentes");
                } else {
                    e.insert("componentes".into(), Value::Object(comps.clone()));
                }
            }
            if let Some(act) = action {
                match act {
                    InspectorAction::OpenScript(rel) => {
                        self.script_request = Some(MapScriptRequest::Open(rel));
                    }
                    InspectorAction::CreateScript {
                        stem,
                        template_kind,
                    } => {
                        self.script_request = Some(MapScriptRequest::CreateForEntity {
                            scene_rel,
                            entity_index: k,
                            stem,
                            template_kind,
                        });
                    }
                }
            }

            // Sección JSON avanzado (colapsada por defecto para mantener el HUD limpio).
            ui.add_space(4.0);
            egui::CollapsingHeader::new(RichText::new("JSON avanzado").small().color(theme::dim()))
                .id_salt(("json_avanzado", &d.rel, k))
                .default_open(false)
                .show(ui, |ui| {
                    let comps_val = e.get("componentes").cloned().unwrap_or_else(|| json!({}));
                    let print = comps_val.to_string();
                    let key = (d.rel.clone(), k, print);
                    if self.comp_for.as_ref() != Some(&key) {
                        self.comp_text = json_fmt::to_pretty(&comps_val);
                        self.comp_error = None;
                        self.comp_for = Some(key);
                    }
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
                d.history.record_labeled(before, &d.doc, "Editar entidad");
            }
        } else if ui.ctx().dragged_id().is_none()
            && self.dragging.is_none()
            && let Some(before) = d.stroke.take()
            && before != d.doc
        {
            d.history.record_labeled(before, &d.doc, "Editar entidad");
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
                    d.history.record_labeled(before, &d.doc, "Cambiar tamaño");
                }
                self.resize = None;
            } else if close || modal.should_close() {
                self.resize = None;
            }
        }
    }
}

/// Cápsula visual para una sección etiquetada de la barra de herramientas.
fn toolbar_section(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::editor())
        .stroke(Stroke::new(1.0, theme::border()))
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new(title)
                        .size(9.5)
                        .strong()
                        .color(theme::dim()),
                );
                body(ui);
            });
        });
}

/// Ajusta la capa de renderizado (`componentes.sprite.capa`) de una entidad.
fn set_entity_layer(e: &mut serde_json::Map<String, Value>, layer: i64) {
    let comps = e
        .entry("componentes")
        .or_insert_with(|| Value::Object(serde_json::Map::new()));
    if !comps.is_object() {
        *comps = Value::Object(serde_json::Map::new());
    }
    let comps_map = comps.as_object_mut().expect("es objeto");
    let sprite = comps_map
        .entry("sprite")
        .or_insert_with(|| inspector::default_component("sprite"));
    if let Some(s) = sprite.as_object_mut() {
        if layer == 0 {
            s.shift_remove("capa");
        } else {
            s.insert("capa".into(), json!(layer));
        }
    }
}

fn suggested_stem_for(e: &Value) -> String {
    let raw = e
        .get("nombre")
        .and_then(Value::as_str)
        .or_else(|| e.get("prefab").and_then(Value::as_str))
        .unwrap_or("objeto");
    let clean: String = raw
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if valid_name(&clean) {
        clean
    } else {
        "objeto".to_owned()
    }
}

fn map_is_empty(v: &Value) -> bool {
    v.as_object().is_some_and(serde_json::Map::is_empty)
}

/// Posición de una entidad (`"posicion": [x, y]`).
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
