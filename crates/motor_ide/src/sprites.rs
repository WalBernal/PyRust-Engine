//! Pestaña de sprites: editor de *pixel art* con hoja de cuadros y vista previa.

use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

use eframe::egui::{
    self, Color32, ColorImage, Id, Pos2, Rect, RichText, ScrollArea, Sense, Stroke, TextureHandle,
    TextureOptions, pos2, vec2,
};

use crate::history::History;
use crate::icons::{self, ButtonStyle, Icon};
use crate::pixels::{PixelImage, Rgba, TRANSPARENT};
use crate::project::{self, ProjectFiles, full, valid_name};
use crate::sprite_templates::{
    PaletteKind, SPRITE_TEMPLATES, SpriteTemplate, TemplateCategory,
};
use crate::status::Status;
use crate::theme;

/// Herramienta de dibujo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// Pinta píxel a píxel.
    Pencil,
    /// Borra (pinta transparente).
    Eraser,
    /// Bote de pintura sólido.
    Fill,
    /// Relleno con tramado 2×2 (dithering retro).
    DitherFill,
    /// Toma el color de un píxel.
    Picker,
    /// Línea recta.
    Line,
    /// Rectángulo (borde).
    Rect,
    /// Rectángulo relleno.
    FilledRect,
    /// Elipse / círculo.
    Ellipse,
}

impl Tool {
    const ALL: [Tool; 9] = [
        Tool::Pencil,
        Tool::Eraser,
        Tool::Fill,
        Tool::DitherFill,
        Tool::Picker,
        Tool::Line,
        Tool::Rect,
        Tool::FilledRect,
        Tool::Ellipse,
    ];

    fn label(self) -> &'static str {
        match self {
            Tool::Pencil => "Lápiz (B)",
            Tool::Eraser => "Goma (E)",
            Tool::Fill => "Relleno (G)",
            Tool::DitherFill => "Tramado 2×2 (D)",
            Tool::Picker => "Cuentagotas (I)",
            Tool::Line => "Línea (L)",
            Tool::Rect => "Rectángulo (R)",
            Tool::FilledRect => "Caja rellena (Mayús+R)",
            Tool::Ellipse => "Elipse / Círculo (O)",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Tool::Pencil => Icon::Pencil,
            Tool::Eraser => Icon::Eraser,
            Tool::Fill => Icon::Bucket,
            Tool::DitherFill => Icon::Layers,
            Tool::Picker => Icon::Picker,
            Tool::Line => Icon::Line,
            Tool::Rect => Icon::Rect,
            Tool::FilledRect => Icon::RectFilled,
            Tool::Ellipse => Icon::Circle,
        }
    }
}

/// Nombres de las 3 capas editables del editor de Sprites.
const LAYER_NAMES: [&str; 3] = ["Fondo", "Base", "Detalles"];

/// Pila simple de 3 capas (`Fondo`, `Base`, `Detalles`) que se aplanan al guardar PNG.
#[derive(Debug, Clone, PartialEq, Eq)]
struct SpriteLayers {
    layers: [PixelImage; 3],
    visible: [bool; 3],
    active: usize,
}

impl SpriteLayers {
    fn from_base(img: PixelImage) -> Self {
        let (w, h) = (img.width, img.height);
        Self {
            layers: [PixelImage::new(w, h), img, PixelImage::new(w, h)],
            visible: [true, true, true],
            active: 1,
        }
    }

    fn width(&self) -> u32 {
        self.layers[1].width
    }

    fn height(&self) -> u32 {
        self.layers[1].height
    }

    fn active_mut(&mut self) -> &mut PixelImage {
        let idx = self.active.min(2);
        &mut self.layers[idx]
    }

    /// Combina las capas visibles de abajo hacia arriba (`Fondo` -> `Base` -> `Detalles`).
    fn composite(&self) -> PixelImage {
        let mut out = PixelImage::new(self.width(), self.height());
        for (idx, layer) in self.layers.iter().enumerate() {
            if self.visible[idx] {
                out.composite_over(layer);
            }
        }
        out
    }

    fn resized(&self, w: u32, h: u32) -> Self {
        Self {
            layers: [
                self.layers[0].resized(w, h),
                self.layers[1].resized(w, h),
                self.layers[2].resized(w, h),
            ],
            visible: self.visible,
            active: self.active,
        }
    }

    fn flip_h(&mut self, region: Option<(u32, u32, u32, u32)>) {
        for l in &mut self.layers {
            l.flip_h(region);
        }
    }

    fn flip_v(&mut self, region: Option<(u32, u32, u32, u32)>) {
        for l in &mut self.layers {
            l.flip_v(region);
        }
    }

    fn append_frame(&self, fw: u32, copy_from: Option<usize>) -> Self {
        Self {
            layers: [
                self.layers[0].append_frame(fw, copy_from),
                self.layers[1].append_frame(fw, copy_from),
                self.layers[2].append_frame(fw, copy_from),
            ],
            visible: self.visible,
            active: self.active,
        }
    }

    fn remove_frame(&self, fw: u32, index: usize) -> Option<Self> {
        Some(Self {
            layers: [
                self.layers[0].remove_frame(fw, index)?,
                self.layers[1].remove_frame(fw, index)?,
                self.layers[2].remove_frame(fw, index)?,
            ],
            visible: self.visible,
            active: self.active,
        })
    }

    fn flatten(&mut self) {
        let merged = self.composite();
        let (w, h) = (merged.width, merged.height);
        self.layers = [PixelImage::new(w, h), merged, PixelImage::new(w, h)];
        self.visible = [true, true, true];
        self.active = 1;
    }
}

struct Stroke2 {
    before: SpriteLayers,
    start: (i32, i32),
    last: (i32, i32),
}

struct SpriteDoc {
    rel: String,
    layers: SpriteLayers,
    saved: PixelImage,
    history: History<SpriteLayers>,
    texture: Option<TextureHandle>,
    changed: bool,
    /// Tamaño de cada cuadro si la imagen es una hoja de sprites.
    frame: Option<[u32; 2]>,
    zoom: Option<f32>,
    stroke: Option<Stroke2>,
    mtime: Option<SystemTime>,
}

impl SpriteDoc {
    fn composite(&self) -> PixelImage {
        self.layers.composite()
    }

    fn dirty(&self) -> bool {
        self.composite() != self.saved
    }

    fn frames(&self) -> Vec<Rect> {
        let Some([fw, fh]) = self.frame.filter(|f| f[0] > 0 && f[1] > 0) else {
            return vec![Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0))];
        };
        let (w, h) = (self.layers.width() as f32, self.layers.height() as f32);
        let mut out = Vec::new();
        for y in 0..(self.layers.height() / fh) {
            for x in 0..(self.layers.width() / fw) {
                let min = pos2((x * fw) as f32 / w, (y * fh) as f32 / h);
                out.push(Rect::from_min_size(min, vec2(fw as f32 / w, fh as f32 / h)));
            }
        }
        if out.is_empty() {
            out.push(Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)));
        }
        out
    }
}

struct NewImage {
    name: String,
    width: u32,
    height: u32,
}

struct TemplateGallery {
    category: Option<TemplateCategory>,
    selected_id: &'static str,
    name: String,
    scale: u32,
}

/// Estado de la pestaña de sprites.
pub struct SpriteTab {
    docs: Vec<SpriteDoc>,
    current: Option<String>,
    tool: Tool,
    color: Rgba,
    color_b: Rgba,
    dither_brush: bool,
    palette_kind: PaletteKind,
    brush_size: i32,
    mirror_x: bool,
    mirror_y: bool,
    onion_skin: bool,
    show_grid: bool,
    fps: f32,
    new_image: Option<NewImage>,
    gallery: Option<TemplateGallery>,
    template_thumbs: HashMap<&'static str, TextureHandle>,
    resize: Option<[u32; 2]>,
    checker: Option<TextureHandle>,
    /// Solicitud de crear un prefab nuevo a partir de esta imagen (la recoge `app.rs`).
    pub create_prefab_request: Option<(String, Option<[u32; 2]>)>,
    /// Solicitud de guardar el sprite, crear/actualizar prefab y colocarlo en el centro de la escena actual.
    pub place_in_scene_request: Option<(String, Option<[u32; 2]>)>,
}

impl Default for SpriteTab {
    fn default() -> Self {
        let [r, g, b] = theme::PALETTE[8];
        Self {
            docs: Vec::new(),
            current: None,
            tool: Tool::Pencil,
            color: [r, g, b, 255],
            color_b: [0x14, 0x10, 0x20, 255],
            dither_brush: false,
            palette_kind: PaletteKind::Classic,
            brush_size: 1,
            mirror_x: false,
            mirror_y: false,
            onion_skin: false,
            show_grid: true,
            fps: 8.0,
            new_image: None,
            gallery: None,
            template_thumbs: HashMap::new(),
            resize: None,
            checker: None,
            create_prefab_request: None,
            place_in_scene_request: None,
        }
    }
}

fn mtime(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

fn color32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

impl SpriteTab {
    /// Abre (o pasa a) una imagen.
    pub fn open(&mut self, root: &Path, rel: &str) -> Result<(), String> {
        if !self.docs.iter().any(|d| d.rel == rel) {
            let path = full(root, rel);
            let image = PixelImage::load(&path)?;
            self.docs.push(SpriteDoc {
                rel: rel.to_owned(),
                saved: image.clone(),
                layers: SpriteLayers::from_base(image),
                history: History::new(200),
                texture: None,
                changed: true,
                frame: project::frame_size_for(root, rel),
                zoom: None,
                stroke: None,
                mtime: mtime(&path),
            });
        }
        self.current = Some(rel.to_owned());
        Ok(())
    }

    /// Imágenes con cambios sin guardar.
    pub fn dirty_files(&self) -> Vec<String> {
        self.docs
            .iter()
            .filter(|d| d.dirty())
            .map(|d| d.rel.clone())
            .collect()
    }

    fn save(&mut self, root: &Path, rel: &str) -> Result<String, String> {
        let doc = self
            .docs
            .iter_mut()
            .find(|d| d.rel == rel)
            .ok_or("imagen no abierta")?;
        let path = full(root, rel);
        let flat = doc.composite();
        flat.save(&path)?;
        doc.saved = flat;
        doc.mtime = mtime(&path);
        Ok(format!("Guardada {rel}"))
    }

    /// Guarda la imagen actual.
    pub fn save_current(&mut self, root: &Path) -> Result<String, String> {
        let rel = self
            .current
            .clone()
            .ok_or("no hay ninguna imagen abierta")?;
        self.save(root, &rel)
    }

    /// Guarda todas las imágenes modificadas. Devuelve las rutas guardadas.
    pub fn save_all(&mut self, root: &Path) -> Result<Vec<String>, String> {
        let dirty = self.dirty_files();
        for rel in &dirty {
            self.save(root, rel)?;
        }
        Ok(dirty)
    }

    /// Recarga las imágenes sin cambios que se modificaron fuera del IDE.
    pub fn reload_changed(&mut self, root: &Path) {
        for doc in &mut self.docs {
            let path = full(root, &doc.rel);
            let now = mtime(&path);
            if now != doc.mtime && !doc.dirty() && doc.stroke.is_none() {
                if let Ok(img) = PixelImage::load(&path) {
                    doc.saved = img.clone();
                    doc.layers = SpriteLayers::from_base(img);
                    doc.changed = true;
                }
                doc.mtime = now;
            }
        }
    }

    /// Abre el diálogo "Nueva imagen".
    pub fn ask_new_image(&mut self) {
        self.new_image = Some(NewImage {
            name: String::new(),
            width: 16,
            height: 16,
        });
    }

    /// Abre la galería de plantillas *pixel art* editables.
    pub fn open_gallery(&mut self) {
        let first = &SPRITE_TEMPLATES[0];
        self.gallery = Some(TemplateGallery {
            category: None,
            selected_id: first.id,
            name: first.id.to_owned(),
            scale: 1,
        });
    }

    /// Imagen actual.
    pub fn current(&self) -> Option<&str> {
        self.current.as_deref()
    }

    /// Cierra una imagen (si no tiene cambios o `force`). Devuelve si se cerró.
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
    /// Cambia la ruta de una imagen abierta (tras renombrarla).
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

    fn create_image(&mut self, root: &Path, new: &NewImage) -> Result<String, String> {
        let name = new.name.trim();
        if !valid_name(name) {
            return Err("usa solo letras, números y _ para el nombre".to_owned());
        }
        let rel = format!("imagenes/{name}.png");
        let path = full(root, &rel);
        if path.exists() {
            return Err(format!("{rel} ya existe"));
        }
        PixelImage::new(new.width.max(1), new.height.max(1)).save(&path)?;
        self.open(root, &rel)?;
        Ok(format!("Creada {rel}"))
    }

    fn create_from_template(
        &mut self,
        root: &Path,
        tpl: &SpriteTemplate,
        raw_name: &str,
        scale: u32,
    ) -> Result<String, String> {
        let base = raw_name.trim();
        if !valid_name(base) {
            return Err("usa solo letras, números y _ para el nombre".to_owned());
        }
        let mut name = base.to_owned();
        if full(root, &format!("imagenes/{name}.png")).exists() {
            for n in 2..=99 {
                let cand = format!("{base}_{n}");
                if !full(root, &format!("imagenes/{cand}.png")).exists() {
                    name = cand;
                    break;
                }
            }
        }
        let rel = format!("imagenes/{name}.png");
        let path = full(root, &rel);
        let img = tpl.render(scale);
        img.save(&path)?;
        self.open(root, &rel)?;
        Ok(format!(
            "Plantilla «{}» creada en {rel} ({}×{} px)",
            tpl.label, img.width, img.height
        ))
    }

    fn template_thumb(&mut self, ctx: &egui::Context, tpl: &SpriteTemplate) -> TextureHandle {
        self.template_thumbs
            .entry(tpl.id)
            .or_insert_with(|| {
                let img = tpl.render(1);
                let color = ColorImage::from_rgba_unmultiplied(
                    [img.width as usize, img.height as usize],
                    &img.as_bytes(),
                );
                ctx.load_texture(format!("tpl:{}", tpl.id), color, TextureOptions::NEAREST)
            })
            .clone()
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
        if self.checker.is_none() {
            let a = Color32::from_gray(0x2c);
            let b = Color32::from_gray(0x38);
            let img = ColorImage::new([2, 2], vec![a, b, b, a]);
            self.checker = Some(ctx.load_texture("ajedrez", img, TextureOptions::NEAREST_REPEAT));
        }

        let _ = files;
        let current = self.current.clone();
        let idx = current
            .as_ref()
            .and_then(|rel| self.docs.iter().position(|d| &d.rel == rel));

        egui::Panel::right("sprite_tools")
            .resizable(false)
            .exact_size(265.0)
            .show(ui, |ui| {
                ScrollArea::vertical().show(ui, |ui| self.tools_panel(ui, idx, root, status));
            });

        egui::CentralPanel::default_margins().show(ui, |ui| {
            let Some(i) = idx else {
                ui.vertical_centered(|ui| {
                    ui.add_space(70.0);
                    ui.heading("Estudio de Sprites");
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Elige una imagen a la izquierda, crea un lienzo vacío o abre una plantilla editable.",
                        )
                        .color(theme::dim()),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 320.0).max(0.0) * 0.5);
                        if icons::button(
                            ui,
                            Icon::Image,
                            "Galería de plantillas…",
                            ButtonStyle::Primary(theme::accent()),
                        )
                        .clicked()
                        {
                            self.open_gallery();
                        }
                        if icons::button(ui, Icon::Plus, "Nueva imagen vacía…", ButtonStyle::Normal)
                            .clicked()
                        {
                            self.ask_new_image();
                        }
                    });
                });
                return;
            };
            self.shortcuts(ui, i);
            let mut open_gallery_now = false;
            let doc = &mut self.docs[i];
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&doc.rel).strong());
                ui.label(
                    RichText::new(format!("{}×{} px", doc.layers.width(), doc.layers.height()))
                        .color(theme::dim()),
                );
                if doc.dirty() {
                    ui.label(RichText::new("● sin guardar").color(theme::warning()));
                }
                if icons::button(ui, Icon::Image, "Plantillas…", ButtonStyle::Flat)
                    .on_hover_text("Abre la galería de 14 plantillas pixel-art editables")
                    .clicked()
                {
                    open_gallery_now = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icons::button(
                        ui,
                        Icon::Scene,
                        "Colocar en escena",
                        ButtonStyle::Primary(theme::ok()),
                    )
                    .on_hover_text(
                        "Guarda este sprite, crea/actualiza su prefab y lo coloca en el centro de la escena actual",
                    )
                    .clicked()
                    {
                        self.place_in_scene_request = Some((doc.rel.clone(), doc.frame));
                    }
                    if icons::button(
                        ui,
                        Icon::Prefab,
                        "Crear prefab",
                        ButtonStyle::Primary(theme::accent()),
                    )
                    .on_hover_text(
                        "Crea un prefab listo con este sprite para arrastrarlo directamente al mapa",
                    )
                    .clicked()
                    {
                        self.create_prefab_request = Some((doc.rel.clone(), doc.frame));
                    }
                });
            });
            if open_gallery_now {
                self.open_gallery();
            }
            // Tira visual de fotogramas cuando la imagen es una hoja de animación.
            let doc = &mut self.docs[i];
            if let Some([fw, fh]) = doc.frame.filter(|f| f[0] > 0 && f[1] > 0) {
                let count = (doc.layers.width() / fw).max(1) as usize;
                egui::Frame::new()
                    .fill(theme::surface())
                    .corner_radius(6.0)
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Animación: {count} cuadro(s) de {fw}×{fh}"))
                                    .small()
                                    .strong(),
                            );
                            if ui
                                .small_button("+ Nuevo cuadro")
                                .on_hover_text("Añade un cuadro vacío a la derecha")
                                .clicked()
                            {
                                let before = doc.layers.clone();
                                doc.layers = doc.layers.append_frame(fw, None);
                                doc.history
                                    .record_labeled(before, &doc.layers, "Nuevo cuadro");
                                doc.changed = true;
                            }
                            if ui
                                .small_button("Duplicar último")
                                .on_hover_text("Copia el último cuadro para animar el siguiente")
                                .clicked()
                            {
                                let before = doc.layers.clone();
                                doc.layers =
                                    doc.layers.append_frame(fw, Some(count.saturating_sub(1)));
                                doc.history
                                    .record_labeled(before, &doc.layers, "Duplicar cuadro");
                                doc.changed = true;
                            }
                            if count > 1
                                && ui
                                    .small_button("Quitar último")
                                    .on_hover_text("Elimina el último cuadro de la tira")
                                    .clicked()
                                && let Some(next) = doc.layers.remove_frame(fw, count - 1)
                            {
                                let before = doc.layers.clone();
                                doc.layers = next;
                                doc.history
                                    .record_labeled(before, &doc.layers, "Quitar cuadro");
                                doc.changed = true;
                            }
                            ui.checkbox(&mut self.onion_skin, "Papel cebolla")
                                .on_hover_text("Muestra el cuadro anterior semitransparente debajo");
                        });
                    });
                ui.add_space(3.0);
            }
            let checker = self.checker.clone();
            let opts = CanvasOpts {
                tool: self.tool,
                color: self.color,
                color_b: self.color_b,
                dither_brush: self.dither_brush,
                brush_size: self.brush_size,
                mirror_x: self.mirror_x,
                mirror_y: self.mirror_y,
                onion_skin: self.onion_skin,
                show_grid: self.show_grid,
            };
            let picked = canvas(ui, doc, opts, checker.as_ref());
            if let Some(c) = picked {
                self.color = c;
            }
        });

        self.dialogs(&ctx, root, status);
    }

    fn shortcuts(&mut self, ui: &mut egui::Ui, i: usize) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let doc = &mut self.docs[i];
        ui.input_mut(|input| {
            use egui::{Key, Modifiers};
            if input.consume_key(Modifiers::COMMAND, Key::Z) {
                doc.changed |= doc.history.undo(&mut doc.layers);
            }
            if input.consume_key(Modifiers::COMMAND, Key::Y)
                || input.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
            {
                doc.changed |= doc.history.redo(&mut doc.layers);
            }
            for (key, tool) in [
                (Key::B, Tool::Pencil),
                (Key::E, Tool::Eraser),
                (Key::G, Tool::Fill),
                (Key::D, Tool::DitherFill),
                (Key::I, Tool::Picker),
                (Key::L, Tool::Line),
                (Key::O, Tool::Ellipse),
            ] {
                if input.consume_key(Modifiers::NONE, key) {
                    self.tool = tool;
                }
            }
            if input.consume_key(Modifiers::SHIFT, Key::R) {
                self.tool = Tool::FilledRect;
            }
            if input.consume_key(Modifiers::NONE, Key::R) {
                self.tool = Tool::Rect;
            }
        });
    }

    fn tools_panel(
        &mut self,
        ui: &mut egui::Ui,
        idx: Option<usize>,
        root: &Path,
        status: &mut Status,
    ) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.heading("Herramientas");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("Plantillas")
                    .on_hover_text("Galería de plantillas pixel-art editables")
                    .clicked()
                {
                    self.open_gallery();
                }
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for tool in Tool::ALL {
                if icons::tool_button(ui, tool.icon(), self.tool == tool, tool.label()).clicked() {
                    self.tool = tool;
                }
            }
        });
        ui.label(RichText::new(self.tool.label()).color(theme::accent()));
        ui.horizontal(|ui| {
            ui.label(RichText::new("Pincel:").small().color(theme::dim()));
            for sz in [1, 2, 3, 4] {
                ui.selectable_value(&mut self.brush_size, sz, format!("{sz}px"));
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.dither_brush, "Tramado 2×2")
                .on_hover_text("Alterna Color A y Color B en tablero para sombreado retro");
            if let Some(i) = idx
                && ui
                    .small_button("Contorno 1px")
                    .on_hover_text("Añade un borde automático de 1 px con el Color B (o Color A)")
                    .clicked()
            {
                let outline = if self.color_b[3] > 0 {
                    self.color_b
                } else {
                    self.color
                };
                let doc = &mut self.docs[i];
                let before = doc.layers.clone();
                doc.layers.active_mut().auto_outline(outline);
                doc.history
                    .record_labeled(before, &doc.layers, "Contorno 1px");
                doc.changed = true;
                status.live("Contorno automático de 1 px aplicado");
            }
        });
        ui.horizontal(|ui| {
            if icons::tool_button(
                ui,
                Icon::Symmetry,
                self.mirror_x,
                "Simetría horizontal (espejo X)",
            )
            .clicked()
            {
                self.mirror_x = !self.mirror_x;
            }
            ui.toggle_value(&mut self.mirror_y, "Espejo Y")
                .on_hover_text("Simetría vertical");
            if let Some(i) = idx {
                if icons::tool_button(ui, Icon::FlipH, false, "Voltear horizontalmente").clicked() {
                    let doc = &mut self.docs[i];
                    let before = doc.layers.clone();
                    doc.layers.flip_h(None);
                    doc.history.record_labeled(before, &doc.layers, "Voltear H");
                    doc.changed = true;
                }
                if icons::tool_button(ui, Icon::FlipV, false, "Voltear verticalmente").clicked() {
                    let doc = &mut self.docs[i];
                    let before = doc.layers.clone();
                    doc.layers.flip_v(None);
                    doc.history.record_labeled(before, &doc.layers, "Voltear V");
                    doc.changed = true;
                }
            }
        });
        ui.label(
            RichText::new("Clic derecho: tomar color")
                .small()
                .color(theme::dim()),
        );

        // --- Capas simples (Fondo / Base / Detalles) ------------------------
        if let Some(i) = idx {
            ui.separator();
            let doc = &mut self.docs[i];
            ui.horizontal(|ui| {
                ui.label(RichText::new("CAPAS").small().strong().color(theme::dim()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("Aplanar")
                        .on_hover_text("Combina todas las capas visibles en la capa Base")
                        .clicked()
                    {
                        let before = doc.layers.clone();
                        doc.layers.flatten();
                        doc.history
                            .record_labeled(before, &doc.layers, "Aplanar capas");
                        doc.changed = true;
                    }
                });
            });
            // Mostrar de arriba abajo: Detalles (2), Base (1), Fondo (0).
            for layer_idx in (0..3).rev() {
                ui.horizontal(|ui| {
                    let mut vis = doc.layers.visible[layer_idx];
                    if ui
                        .checkbox(&mut vis, "")
                        .on_hover_text("Mostrar u ocultar esta capa")
                        .changed()
                    {
                        doc.layers.visible[layer_idx] = vis;
                        doc.changed = true;
                    }
                    let selected = doc.layers.active == layer_idx;
                    if ui
                        .selectable_label(selected, LAYER_NAMES[layer_idx])
                        .clicked()
                    {
                        doc.layers.active = layer_idx;
                    }
                });
            }
        }

        // --- Color A / B y Paletas Temáticas --------------------------------
        ui.separator();
        ui.heading("Color y Paleta");
        ui.horizontal(|ui| {
            let (rect_a, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
            swatch(ui, rect_a, self.color, true);
            let mut ca = color32(self.color);
            if ui.color_edit_button_srgba(&mut ca).changed() {
                self.color = ca.to_srgba_unmultiplied();
            }
            let (rect_b, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
            swatch(ui, rect_b, self.color_b, false);
            let mut cb = color32(self.color_b);
            if ui
                .color_edit_button_srgba(&mut cb)
                .on_hover_text("Color B (tramado 2×2 y contorno 1px)")
                .changed()
            {
                self.color_b = cb.to_srgba_unmultiplied();
            }
            if ui
                .small_button("A/B")
                .on_hover_text("Intercambiar Color A y Color B")
                .clicked()
            {
                std::mem::swap(&mut self.color, &mut self.color_b);
            }
        });
        ui.horizontal(|ui| {
            ui.label(RichText::new("Paleta:").small().color(theme::dim()));
            egui::ComboBox::from_id_salt("paleta_tematica")
                .selected_text(self.palette_kind.label())
                .width(150.0)
                .show_ui(ui, |ui| {
                    for kind in PaletteKind::ALL {
                        ui.selectable_value(&mut self.palette_kind, kind, kind.label());
                    }
                });
        });
        ui.add_space(4.0);
        let palette = self.palette_kind.colors();
        if let Some(c) = palette_grid(ui, &palette, self.color, "paleta") {
            self.color = c;
            if self.tool == Tool::Picker {
                self.tool = Tool::Pencil;
            }
        }
        if let Some(i) = idx {
            let used = self.docs[i].composite().used_colors(24);
            if !used.is_empty() {
                ui.label(
                    RichText::new("Colores de esta imagen")
                        .small()
                        .color(theme::dim()),
                );
                if let Some(c) = palette_grid(ui, &used, self.color, "usados") {
                    self.color = c;
                }
            }
        }

        let Some(i) = idx else {
            return;
        };
        ui.separator();
        ui.heading("Vista");
        let doc = &mut self.docs[i];
        let mut zoom = doc.zoom.unwrap_or(8.0);
        if ui
            .add(
                egui::Slider::new(&mut zoom, 1.0..=48.0)
                    .step_by(1.0)
                    .text("zoom"),
            )
            .changed()
        {
            doc.zoom = Some(zoom);
        }
        ui.checkbox(&mut self.show_grid, "Cuadrícula");

        let mut sheet = doc.frame.is_some();
        if ui
            .checkbox(&mut sheet, "Hoja de cuadros (animación)")
            .changed()
        {
            doc.frame = sheet.then_some([doc.layers.height().min(doc.layers.width()); 2]);
        }
        if let Some(frame) = &mut doc.frame {
            ui.horizontal(|ui| {
                ui.label("Cuadro:");
                ui.add(egui::DragValue::new(&mut frame[0]).range(1..=doc.layers.width()));
                ui.label("×");
                ui.add(egui::DragValue::new(&mut frame[1]).range(1..=doc.layers.height()));
            });
            ui.add(egui::Slider::new(&mut self.fps, 1.0..=30.0).text("cuadros/s"));
        }
        preview(ui, doc, self.fps, self.checker.as_ref());

        ui.separator();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled_ui(doc.history.can_undo(), |ui| {
                    icons::button(ui, Icon::Undo, "Deshacer", ButtonStyle::Normal)
                })
                .inner
                .on_hover_text("Ctrl+Z")
                .clicked()
            {
                doc.changed |= doc.history.undo(&mut doc.layers);
            }
            if ui
                .add_enabled_ui(doc.history.can_redo(), |ui| {
                    icons::button(ui, Icon::Redo, "Rehacer", ButtonStyle::Normal)
                })
                .inner
                .on_hover_text("Ctrl+Y")
                .clicked()
            {
                doc.changed |= doc.history.redo(&mut doc.layers);
            }
            if ui.button("Tamaño…").clicked() {
                self.resize = Some([doc.layers.width(), doc.layers.height()]);
            }
        });
        let rel = doc.rel.clone();
        if ui
            .add_enabled_ui(self.docs[i].dirty(), |ui| {
                icons::button(ui, Icon::Save, "Guardar (Ctrl+S)", ButtonStyle::Normal)
            })
            .inner
            .clicked()
        {
            status.report(self.save(root, &rel));
        }
    }

    fn dialogs(&mut self, ctx: &egui::Context, root: &Path, status: &mut Status) {
        if let Some(new) = &mut self.new_image {
            let (mut create, mut close, mut open_tpl) = (false, false, false);
            let modal = egui::Modal::new(Id::unique("nueva_imagen")).show(ctx, |ui| {
                ui.heading("Nueva imagen");
                ui.horizontal(|ui| {
                    ui.label("Nombre:");
                    ui.text_edit_singleline(&mut new.name).request_focus();
                    ui.label(".png");
                });
                ui.horizontal(|ui| {
                    ui.label("Tamaño:");
                    ui.add(egui::DragValue::new(&mut new.width).range(1..=1024));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut new.height).range(1..=1024));
                    ui.label("px");
                });
                ui.horizontal(|ui| {
                    for (w, h) in [(8, 8), (16, 16), (32, 32), (64, 16), (128, 16)] {
                        if ui.small_button(format!("{w}×{h}")).clicked() {
                            new.width = w;
                            new.height = h;
                        }
                    }
                });
                ui.label(
                    RichText::new(
                        "Para una animación, pon los cuadros en fila: 4 cuadros de 16×16 → 64×16.",
                    )
                    .small()
                    .color(theme::dim()),
                );
                ui.horizontal(|ui| {
                    create = ui.button("Crear").clicked()
                        || ui.input(|i| i.key_pressed(egui::Key::Enter));
                    open_tpl = ui.button("Usar plantilla pixel-art…").clicked();
                    close = ui.button("Cancelar").clicked();
                });
            });
            if open_tpl {
                self.new_image = None;
                self.open_gallery();
            } else if create {
                let new = self.new_image.take().expect("diálogo abierto");
                match self.create_image(root, &new) {
                    Ok(msg) => status.ok(msg),
                    Err(e) => {
                        status.error(e);
                        self.new_image = Some(new);
                    }
                }
            } else if close || modal.should_close() {
                self.new_image = None;
            }
        }

        // Galería de plantillas pixel-art editables (14 siluetas en 16×16 o 32×32).
        if self.gallery.is_some() {
            // Preparar miniaturas en caché antes de tomar préstamo mutable de self.gallery.
            let thumbs: Vec<(&'static str, TextureHandle)> = SPRITE_TEMPLATES
                .iter()
                .map(|t| (t.id, self.template_thumb(ctx, t)))
                .collect();
            let (mut create, mut close) = (false, false);
            let modal = egui::Modal::new(Id::unique("galeria_sprites")).show(ctx, |ui| {
                ui.set_min_width(470.0);
                let g = self.gallery.as_mut().expect("galería abierta");
                ui.heading("Galería de plantillas pixel-art");
                ui.label(
                    RichText::new(
                        "Elige una silueta editable, ponle nombre y personalízala en el editor de Sprites.",
                    )
                    .small()
                    .color(theme::dim()),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut g.category, None, "Todas");
                    for cat in TemplateCategory::ALL {
                        ui.selectable_value(&mut g.category, Some(cat), cat.label());
                    }
                });
                ui.separator();
                ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                        for tpl in SPRITE_TEMPLATES {
                            if let Some(cat) = g.category
                                && tpl.category != cat
                            {
                                continue;
                            }
                            let selected = g.selected_id == tpl.id;
                            let (rect, resp) =
                                ui.allocate_exact_size(vec2(82.0, 74.0), Sense::click());
                            let painter = ui.painter();
                            painter.rect_filled(
                                rect,
                                6.0,
                                if selected {
                                    theme::accent().gamma_multiply(0.18)
                                } else {
                                    theme::editor()
                                },
                            );
                            painter.rect_stroke(
                                rect,
                                6.0,
                                Stroke::new(
                                    if selected { 1.8 } else { 1.0 },
                                    if selected {
                                        theme::accent()
                                    } else {
                                        theme::border()
                                    },
                                ),
                                egui::StrokeKind::Inside,
                            );
                            if let Some((_, tex)) = thumbs.iter().find(|(id, _)| *id == tpl.id) {
                                let img_rect = Rect::from_center_size(
                                    pos2(rect.center().x, rect.top() + 28.0),
                                    vec2(40.0, 40.0),
                                );
                                painter.image(
                                    tex.id(),
                                    img_rect,
                                    Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }
                            painter.text(
                                pos2(rect.center().x, rect.bottom() - 11.0),
                                egui::Align2::CENTER_CENTER,
                                tpl.label,
                                egui::FontId::proportional(11.5),
                                theme::text(),
                            );
                            if resp.clicked() {
                                g.selected_id = tpl.id;
                                g.name = tpl.id.to_owned();
                            }
                            if resp.double_clicked() {
                                g.selected_id = tpl.id;
                                g.name = tpl.id.to_owned();
                                create = true;
                            }
                        }
                    });
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("Archivo:");
                    ui.add(egui::TextEdit::singleline(&mut g.name).desired_width(150.0));
                    ui.label(".png");
                    ui.separator();
                    ui.label("Tamaño:");
                    ui.selectable_value(&mut g.scale, 1, "16×16");
                    ui.selectable_value(&mut g.scale, 2, "32×32");
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if icons::button(
                        ui,
                        Icon::Plus,
                        "Crear y editar",
                        ButtonStyle::Primary(theme::ok()),
                    )
                    .clicked()
                    {
                        create = true;
                    }
                    if ui.button("Cancelar").clicked() {
                        close = true;
                    }
                });
            });
            if create {
                let g = self.gallery.take().expect("galería abierta");
                if let Some(tpl) = SPRITE_TEMPLATES.iter().find(|t| t.id == g.selected_id) {
                    match self.create_from_template(root, tpl, &g.name, g.scale) {
                        Ok(msg) => status.ok(msg),
                        Err(e) => {
                            status.error(e);
                            self.gallery = Some(g);
                        }
                    }
                }
            } else if close || modal.should_close() {
                self.gallery = None;
            }
        }

        if let Some(size) = &mut self.resize {
            let (mut apply, mut close) = (false, false);
            let modal = egui::Modal::new(Id::unique("tamano_imagen")).show(ctx, |ui| {
                ui.heading("Tamaño de la imagen");
                ui.horizontal(|ui| {
                    ui.add(egui::DragValue::new(&mut size[0]).range(1..=1024));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut size[1]).range(1..=1024));
                    ui.label("px");
                });
                ui.label(
                    RichText::new(
                        "El dibujo queda arriba a la izquierda; lo que sobre se recorta.",
                    )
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
                if let Some(doc) = self
                    .current
                    .as_ref()
                    .and_then(|rel| self.docs.iter_mut().find(|d| &d.rel == rel))
                {
                    let before = doc.layers.clone();
                    doc.layers = doc.layers.resized(w, h);
                    doc.history
                        .record_labeled(before, &doc.layers, "Cambiar tamaño");
                    doc.changed = true;
                }
                self.resize = None;
            } else if close || modal.should_close() {
                self.resize = None;
            }
        }
    }
}

/// Muestra un color (con fondo de ajedrez si es transparente).
fn swatch(ui: &egui::Ui, rect: Rect, color: Rgba, selected: bool) {
    let painter = ui.painter();
    if color[3] < 255 {
        let half = rect.width() / 2.0;
        painter.rect_filled(rect, 3.0, Color32::from_gray(0x55));
        painter.rect_filled(
            Rect::from_min_size(rect.min, vec2(half, half)),
            0.0,
            Color32::from_gray(0x99),
        );
        painter.rect_filled(
            Rect::from_min_size(rect.min + vec2(half, half), vec2(half, half)),
            0.0,
            Color32::from_gray(0x99),
        );
    }
    painter.rect_filled(rect, 3.0, color32(color));
    let stroke = if selected {
        Stroke::new(2.0, Color32::WHITE)
    } else {
        Stroke::new(1.0, Color32::from_gray(0x10))
    };
    painter.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
}

fn palette_grid(ui: &mut egui::Ui, colors: &[Rgba], current: Rgba, id: &str) -> Option<Rgba> {
    let mut picked = None;
    let size = 24.0;
    egui::Grid::new(id)
        .spacing(vec2(3.0, 3.0))
        .min_col_width(size)
        .show(ui, |ui| {
            for (i, &c) in colors.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
                swatch(ui, rect, c, c == current);
                let response = response.on_hover_text(if c[3] == 0 {
                    "transparente".to_owned()
                } else {
                    project::to_hex(c)
                });
                if response.clicked() {
                    picked = Some(c);
                }
                if (i + 1) % 8 == 0 {
                    ui.end_row();
                }
            }
        });
    picked
}

fn upload(ctx: &egui::Context, doc: &mut SpriteDoc) {
    if !doc.changed && doc.texture.is_some() {
        return;
    }
    let flat = doc.composite();
    let size = [flat.width as usize, flat.height as usize];
    let img = ColorImage::from_rgba_unmultiplied(size, &flat.as_bytes());
    match &mut doc.texture {
        Some(t) => t.set(img, TextureOptions::NEAREST),
        None => {
            doc.texture =
                Some(ctx.load_texture(format!("sprite:{}", doc.rel), img, TextureOptions::NEAREST));
        }
    }
    doc.changed = false;
}

#[derive(Clone, Copy)]
struct CanvasOpts {
    tool: Tool,
    color: Rgba,
    color_b: Rgba,
    dither_brush: bool,
    brush_size: i32,
    mirror_x: bool,
    mirror_y: bool,
    onion_skin: bool,
    show_grid: bool,
}

/// El lienzo. Devuelve el color tomado con el cuentagotas o el clic derecho.
fn canvas(
    ui: &mut egui::Ui,
    doc: &mut SpriteDoc,
    opts: CanvasOpts,
    checker: Option<&TextureHandle>,
) -> Option<Rgba> {
    let (img_w, img_h) = (doc.layers.width(), doc.layers.height());
    let (w, h) = (img_w as f32, img_h as f32);
    let avail = ui.available_size();
    let zoom = *doc.zoom.get_or_insert_with(|| {
        ((avail.x - 40.0) / w)
            .min((avail.y - 40.0) / h)
            .floor()
            .clamp(1.0, 32.0)
    });
    // Ctrl + rueda: zoom.
    let zoom_delta = ui.input(|i| i.zoom_delta());
    if zoom_delta != 1.0 && ui.rect_contains_pointer(ui.max_rect()) {
        let z = (zoom * zoom_delta).clamp(1.0, 48.0);
        doc.zoom = Some(z.round().max(1.0));
    }
    let zoom = doc.zoom.unwrap_or(zoom);
    upload(ui.ctx(), doc);
    let size = vec2(w * zoom, h * zoom);
    let mut picked = None;
    let composite = doc.composite();

    ScrollArea::both()
        .id_salt(("lienzo", doc.rel.as_str()))
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let area = size.max(ui.available_size());
            let (outer, response) = ui.allocate_exact_size(area, Sense::click_and_drag());
            let rect = Rect::from_center_size(outer.center(), size);
            let painter = ui.painter_at(outer);

            if let Some(checker) = checker {
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(size.x / 16.0, size.y / 16.0));
                painter.image(checker.id(), rect, uv, Color32::WHITE);
            }
            if let Some(tex) = &doc.texture {
                // Papel cebolla: dibuja el cuadro anterior semitransparente debajo de cada cuadro.
                if opts.onion_skin
                    && let Some([fw, fh]) = doc.frame.filter(|f| f[0] > 0 && f[1] > 0)
                {
                    let count = img_w / fw;
                    for f in 1..count {
                        let prev_uv = Rect::from_min_size(
                            pos2(((f - 1) * fw) as f32 / w, 0.0),
                            vec2(fw as f32 / w, (fh as f32 / h).min(1.0)),
                        );
                        let dst = Rect::from_min_size(
                            pos2(rect.left() + (f * fw) as f32 * zoom, rect.top()),
                            vec2(fw as f32 * zoom, fh.min(img_h) as f32 * zoom),
                        );
                        painter.image(
                            tex.id(),
                            dst,
                            prev_uv,
                            Color32::from_rgba_unmultiplied(120, 210, 255, 85),
                        );
                    }
                }
                let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
                painter.image(tex.id(), rect, uv, Color32::WHITE);
            }
            // Cuadrícula de píxeles y de cuadros.
            if opts.show_grid && zoom >= 6.0 {
                let faint = Stroke::new(1.0, Color32::from_white_alpha(14));
                for x in 1..img_w {
                    let px = rect.left() + x as f32 * zoom;
                    painter.vline(px, rect.y_range(), faint);
                }
                for y in 1..img_h {
                    let py = rect.top() + y as f32 * zoom;
                    painter.hline(rect.x_range(), py, faint);
                }
            }
            if let Some([fw, fh]) = doc.frame.filter(|f| f[0] > 0 && f[1] > 0) {
                let strong = Stroke::new(1.5, theme::accent().gamma_multiply(0.7));
                for x in (fw..img_w).step_by(fw as usize) {
                    painter.vline(rect.left() + x as f32 * zoom, rect.y_range(), strong);
                }
                for y in (fh..img_h).step_by(fh as usize) {
                    painter.hline(rect.x_range(), rect.top() + y as f32 * zoom, strong);
                }
            }
            // Guías de simetría.
            let axis_stroke = Stroke::new(1.5, theme::cyan().gamma_multiply(0.65));
            if opts.mirror_x {
                painter.vline(rect.center().x, rect.y_range(), axis_stroke);
            }
            if opts.mirror_y {
                painter.hline(rect.x_range(), rect.center().y, axis_stroke);
            }
            painter.rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, Color32::from_gray(0x50)),
                egui::StrokeKind::Outside,
            );

            let to_pixel = |p: Pos2| {
                (
                    ((p.x - rect.left()) / zoom).floor() as i32,
                    ((p.y - rect.top()) / zoom).floor() as i32,
                )
            };
            if let Some(hover) = response.hover_pos() {
                let (x, y) = to_pixel(hover);
                if let Some(c) = composite.get(x, y) {
                    let cell = Rect::from_min_size(
                        pos2(rect.left() + x as f32 * zoom, rect.top() + y as f32 * zoom),
                        vec2(zoom, zoom),
                    );
                    painter.rect_stroke(
                        cell,
                        0.0,
                        Stroke::new(1.5, Color32::WHITE),
                        egui::StrokeKind::Outside,
                    );
                    let alpha = if c[3] == 0 {
                        "transparente".to_owned()
                    } else {
                        project::to_hex(c)
                    };
                    response
                        .clone()
                        .on_hover_text_at_pointer(format!("({x}, {y}) {alpha}"));
                }
            }

            let (primary, secondary) =
                ui.input(|i| (i.pointer.primary_down(), i.pointer.secondary_down()));
            let pointer = response.interact_pointer_pos();
            // Clic derecho: tomar el color compuesto visible.
            if secondary
                && let Some(p) = pointer
                && let Some(c) = composite.get(to_pixel(p).0, to_pixel(p).1)
            {
                picked = Some(c);
            }
            let pressed_here = response.is_pointer_button_down_on() && primary;
            match (pressed_here, pointer) {
                (true, Some(p)) => {
                    let p = to_pixel(p);
                    if opts.tool == Tool::Picker {
                        if let Some(c) = composite.get(p.0, p.1) {
                            picked = Some(c);
                        }
                    } else {
                        apply(doc, opts, p);
                    }
                }
                _ => finish_stroke(doc),
            }
            // Un clic muy rápido (pulsar y soltar en el mismo cuadro).
            if response.clicked()
                && doc.stroke.is_none()
                && let Some(p) = response.interact_pointer_pos().or(response.hover_pos())
            {
                let p = to_pixel(p);
                if opts.tool == Tool::Picker {
                    picked = composite.get(p.0, p.1).or(picked);
                } else {
                    apply(doc, opts, p);
                    finish_stroke(doc);
                }
            }
        });
    picked
}

/// Aplica la herramienta sobre la capa activa en el píxel `p`.
fn apply(doc: &mut SpriteDoc, opts: CanvasOpts, p: (i32, i32)) {
    let w = doc.layers.width() as i32;
    let h = doc.layers.height() as i32;
    let stroke = doc.stroke.get_or_insert_with(|| Stroke2 {
        before: doc.layers.clone(),
        start: p,
        last: p,
    });
    let first = stroke.start == p && stroke.last == p && doc.layers == stroke.before;
    let mx = |pt: (i32, i32)| (w - 1 - pt.0, pt.1);
    let my = |pt: (i32, i32)| (pt.0, h - 1 - pt.1);
    let mut pairs = vec![(stroke.last, p, stroke.start)];
    if opts.mirror_x {
        pairs.push((mx(stroke.last), mx(p), mx(stroke.start)));
    }
    if opts.mirror_y {
        pairs.push((my(stroke.last), my(p), my(stroke.start)));
    }
    if opts.mirror_x && opts.mirror_y {
        pairs.push((my(mx(stroke.last)), my(mx(p)), my(mx(stroke.start))));
    }

    match opts.tool {
        Tool::Pencil | Tool::Eraser => {
            let erase = opts.tool == Tool::Eraser;
            let c = if erase { TRANSPARENT } else { opts.color };
            let target = doc.layers.active_mut();
            for (from, to, _) in pairs {
                if !erase && opts.dither_brush {
                    let steps = (to.0 - from.0).abs().max((to.1 - from.1).abs()).max(1);
                    for s in 0..=steps {
                        let t = s as f32 / steps as f32;
                        let x = (from.0 as f32 + (to.0 - from.0) as f32 * t).round() as i32;
                        let y = (from.1 as f32 + (to.1 - from.1) as f32 * t).round() as i32;
                        target.dither_stamp(x, y, opts.brush_size, opts.color, opts.color_b);
                    }
                } else if opts.brush_size <= 1 {
                    target.line(from, to, c);
                } else {
                    let steps = (to.0 - from.0).abs().max((to.1 - from.1).abs()).max(1);
                    for s in 0..=steps {
                        let t = s as f32 / steps as f32;
                        let x = (from.0 as f32 + (to.0 - from.0) as f32 * t).round() as i32;
                        let y = (from.1 as f32 + (to.1 - from.1) as f32 * t).round() as i32;
                        target.stamp(x, y, opts.brush_size, c);
                    }
                }
            }
        }
        Tool::Fill => {
            if first {
                doc.layers.active_mut().fill(p.0, p.1, opts.color);
            }
        }
        Tool::DitherFill => {
            if first {
                doc.layers
                    .active_mut()
                    .dither_fill(p.0, p.1, opts.color, opts.color_b);
            }
        }
        Tool::Line | Tool::Rect | Tool::FilledRect | Tool::Ellipse => {
            doc.layers = stroke.before.clone();
            let target = doc.layers.active_mut();
            for (_, to, start) in pairs {
                match opts.tool {
                    Tool::Line => target.line(start, to, opts.color),
                    Tool::Rect => target.rect(start, to, opts.color, false),
                    Tool::FilledRect => target.rect(start, to, opts.color, true),
                    Tool::Ellipse => target.ellipse(start, to, opts.color, false),
                    _ => {}
                }
            }
        }
        Tool::Picker => {}
    }
    stroke.last = p;
    doc.changed = true;
}

fn finish_stroke(doc: &mut SpriteDoc) {
    if let Some(stroke) = doc.stroke.take() {
        doc.history
            .record_labeled(stroke.before, &doc.layers, "Pintar sprite");
    }
}

/// Vista previa a tamaño real (×2) con la animación de los cuadros.
fn preview(ui: &mut egui::Ui, doc: &mut SpriteDoc, fps: f32, checker: Option<&TextureHandle>) {
    let Some(tex) = &doc.texture else {
        return;
    };
    let frames = doc.frames();
    let index = if frames.len() > 1 {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f32(1.0 / fps));
        (ui.input(|i| i.time) * fps as f64) as usize % frames.len()
    } else {
        0
    };
    let uv = frames[index];
    let px = vec2(
        uv.width() * doc.layers.width() as f32,
        uv.height() * doc.layers.height() as f32,
    );
    let scale = (96.0 / px.x.max(px.y)).floor().clamp(1.0, 8.0);
    ui.label(
        RichText::new(if frames.len() > 1 {
            format!("Vista previa · cuadro {} de {}", index + 1, frames.len())
        } else {
            "Vista previa".to_owned()
        })
        .small()
        .color(theme::dim()),
    );
    let (rect, _) = ui.allocate_exact_size(px * scale, Sense::hover());
    if let Some(checker) = checker {
        let cuv = Rect::from_min_max(Pos2::ZERO, pos2(rect.width() / 16.0, rect.height() / 16.0));
        ui.painter().image(checker.id(), rect, cuv, Color32::WHITE);
    }
    ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
}
