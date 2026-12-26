//! Árbol del proyecto: todas las carpetas y archivos, con iconos, vista previa
//! de imágenes y menú (crear, renombrar, borrar).

use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

use eframe::egui::{self, ColorImage, RichText, TextureHandle, TextureOptions};

use crate::icons::{self, Icon};
use crate::project::{full, relative};
use crate::theme;

/// Un archivo o carpeta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Nombre (`jugador.py`).
    pub name: String,
    /// Ruta relativa (`scripts/jugador.py`).
    pub rel: String,
    /// ¿Es una carpeta?
    pub is_dir: bool,
    /// Contenido (si es carpeta), carpetas primero.
    pub children: Vec<Node>,
}

/// Carpetas y archivos internos que no se muestran en el árbol del alumno.
const HIDDEN: &[&str] = &[
    "__pycache__",
    "typings",
    "target",
    "node_modules",
    "AGENTS.md",
    "CLAUDE.md",
];

/// Lee el árbol de `root`.
pub fn scan(root: &Path) -> Vec<Node> {
    scan_dir(root, root, 0)
}

fn scan_dir(root: &Path, dir: &Path, depth: usize) -> Vec<Node> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut nodes: Vec<Node> = entries
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || HIDDEN.contains(&name.as_str()) {
                return None;
            }
            let is_dir = path.is_dir();
            Some(Node {
                rel: relative(root, &path)?,
                children: if is_dir && depth < 8 {
                    scan_dir(root, &path, depth + 1)
                } else {
                    Vec::new()
                },
                name,
                is_dir,
            })
        })
        .collect();
    nodes.sort_by(|a, b| {
        (!a.is_dir, a.name.to_lowercase()).cmp(&(!b.is_dir, b.name.to_lowercase()))
    });
    nodes
}

/// Icono y color de un archivo según su tipo.
pub fn file_icon(rel: &str) -> (Icon, egui::Color32) {
    let lower = rel.to_lowercase();
    if lower.ends_with(".py") {
        (Icon::Script, egui::Color32::from_rgb(0x6f, 0xa8, 0xff))
    } else if lower.ends_with(".png") {
        (Icon::Image, egui::Color32::from_rgb(0xff, 0x8a, 0xc8))
    } else if lower.ends_with(".wav") || lower.ends_with(".ogg") {
        (Icon::Sound, egui::Color32::from_rgb(0x3a, 0xd1, 0xe0))
    } else if lower.starts_with("prefabs/") && lower.ends_with(".json") {
        (Icon::Prefab, egui::Color32::from_rgb(0xc0, 0x7a, 0xff))
    } else if lower.ends_with(".json") && !lower.contains('/') {
        (Icon::Document, theme::accent())
    } else if lower.ends_with(".json") {
        (Icon::Scene, egui::Color32::from_rgb(0x5c, 0xc1, 0x5a))
    } else {
        (Icon::Document, theme::dim())
    }
}

/// Lo que pide el usuario desde el árbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeAction {
    /// Abrir un archivo.
    Open(String),
    /// Crear algo nuevo en una carpeta (`scripts`, `imagenes`...).
    New(String),
    /// Renombrar (abre el diálogo).
    Rename(String),
    /// Borrar (pide confirmación).
    Delete(String),
    /// Elegir esta escena como la inicial.
    SetStartScene(String),
    /// Ejecutar esta escena.
    RunScene(String),
}

/// El panel del árbol.
#[derive(Default)]
pub struct ProjectTree {
    /// Miniaturas de las imágenes (ruta → textura, fecha).
    thumbs: HashMap<String, (TextureHandle, Option<SystemTime>)>,
}

impl ProjectTree {
    /// Dibuja el árbol y devuelve lo que se pidió.
    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        nodes: &[Node],
        selected: Option<&str>,
        dirty: &[String],
        start_scene: &str,
    ) -> Option<TreeAction> {
        let mut action = None;
        for node in nodes {
            self.node(ui, root, node, selected, dirty, start_scene, &mut action);
        }
        action
    }

    #[allow(clippy::too_many_arguments)]
    fn node(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        node: &Node,
        selected: Option<&str>,
        dirty: &[String],
        start_scene: &str,
        action: &mut Option<TreeAction>,
    ) {
        if node.is_dir {
            let id = ui.make_persistent_id(("arbol", &node.rel));
            let state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                !node.rel.contains('/'),
            );
            let open = state.is_open();
            let header = state.show_header(ui, |ui| {
                icons::show(
                    ui,
                    if open { Icon::FolderOpen } else { Icon::Folder },
                    theme::accent(),
                );
                ui.label(RichText::new(&node.name).strong());
            });
            let (_, header_response, _) = header.body(|ui| {
                for child in &node.children {
                    self.node(ui, root, child, selected, dirty, start_scene, action);
                }
                if node.children.is_empty() {
                    ui.label(RichText::new("(vacía)").small().color(theme::dim()));
                }
            });
            header_response.response.context_menu(|ui| {
                if let Some(label) = new_label(&node.rel)
                    && ui.button(label).clicked()
                {
                    *action = Some(TreeAction::New(node.rel.clone()));
                    ui.close();
                }
            });
            return;
        }

        let (icon, color) = file_icon(&node.rel);
        let is_selected = selected == Some(node.rel.as_str());
        let is_dirty = dirty.contains(&node.rel);
        let is_start = node.rel == start_scene;
        let payload = drag_payload_for(&node.rel);
        let response = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                icons::show(ui, icon, color);
                let mut text = RichText::new(&node.name);
                if is_dirty {
                    text = text.italics();
                }
                let r = ui.add(
                    egui::Button::selectable(is_selected, text).sense(if payload.is_some() {
                        egui::Sense::click_and_drag()
                    } else {
                        egui::Sense::click()
                    }),
                );
                if is_dirty {
                    ui.label(RichText::new("●").color(theme::warning()))
                        .on_hover_text("sin guardar");
                }
                if is_start {
                    icons::show(ui, Icon::Flag, theme::accent())
                        .on_hover_text("escena inicial del juego");
                }
                r
            })
            .inner;
        if let Some(payload) = payload {
            if response.drag_started() {
                egui::DragAndDrop::set_payload(ui.ctx(), payload.clone());
            }
            if response.dragged() {
                crate::dnd::paint_drag_pill(ui.ctx(), &payload);
            }
        }
        let response = if node.rel.ends_with(".png") {
            response.on_hover_ui(|ui| self.preview(ui, root, &node.rel))
        } else {
            response
        };
        if response.clicked() || response.double_clicked() {
            *action = Some(TreeAction::Open(node.rel.clone()));
        }
        response.context_menu(|ui| {
            if ui.button("Abrir").clicked() {
                *action = Some(TreeAction::Open(node.rel.clone()));
                ui.close();
            }
            if node.rel.starts_with("escenas/") && node.rel.ends_with(".json") {
                if ui.button("Probar esta escena").clicked() {
                    *action = Some(TreeAction::RunScene(node.rel.clone()));
                    ui.close();
                }
                if !is_start && ui.button("Usar como escena inicial").clicked() {
                    *action = Some(TreeAction::SetStartScene(node.rel.clone()));
                    ui.close();
                }
            }
            if node.rel != "proyecto.json" {
                if ui.button("Renombrar…").clicked() {
                    *action = Some(TreeAction::Rename(node.rel.clone()));
                    ui.close();
                }
                if ui.button("Mover a la papelera").clicked() {
                    *action = Some(TreeAction::Delete(node.rel.clone()));
                    ui.close();
                }
            }
        });
    }

    fn preview(&mut self, ui: &mut egui::Ui, root: &Path, rel: &str) {
        let path = full(root, rel);
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let stale = self.thumbs.get(rel).is_none_or(|(_, t)| *t != mtime);
        if stale && let Ok(img) = image::open(&path) {
            let img = img.to_rgba8();
            let size = [img.width() as usize, img.height() as usize];
            let color = ColorImage::from_rgba_unmultiplied(size, img.as_raw());
            let tex =
                ui.ctx()
                    .load_texture(format!("miniatura:{rel}"), color, TextureOptions::NEAREST);
            self.thumbs.insert(rel.to_owned(), (tex, mtime));
        }
        if let Some((tex, _)) = self.thumbs.get(rel) {
            let size = tex.resolution_vec2();
            let scale = (160.0 / size.x.max(size.y)).clamp(1.0, 8.0).floor();
            ui.image((tex.id(), size * scale));
            ui.label(
                RichText::new(format!("{}×{} px", size.x, size.y))
                    .small()
                    .color(theme::dim()),
            );
        }
    }
}

/// Texto del menú "nuevo" según la carpeta.
fn new_label(dir: &str) -> Option<&'static str> {
    match dir.split('/').next() {
        Some("scripts") => Some("Nuevo script…"),
        Some("imagenes") => Some("Nueva imagen…"),
        Some("escenas") => Some("Nueva escena…"),
        Some("prefabs") => Some("Nuevo prefab…"),
        _ => None,
    }
}

fn drag_payload_for(rel: &str) -> Option<crate::dnd::DragPayload> {
    let lower = rel.to_lowercase();
    if lower.starts_with("prefabs/") && lower.ends_with(".json") {
        let name = rel
            .trim_start_matches("prefabs/")
            .trim_end_matches(".json")
            .to_owned();
        Some(crate::dnd::DragPayload::Prefab(name))
    } else if lower.ends_with(".png") {
        Some(crate::dnd::DragPayload::Image(rel.to_owned()))
    } else if lower.ends_with(".py") {
        Some(crate::dnd::DragPayload::Script(rel.to_owned()))
    } else if lower.ends_with(".wav") || lower.ends_with(".ogg") {
        Some(crate::dnd::DragPayload::Sound(rel.to_owned()))
    } else {
        None
    }
}

/// Carpeta donde va un archivo que se arrastra al IDE (por su extensión).
pub fn folder_for(name: &str) -> Option<&'static str> {
    let lower = name.to_lowercase();
    if lower.ends_with(".png") {
        Some("imagenes")
    } else if lower.ends_with(".wav") || lower.ends_with(".ogg") {
        Some("sonidos")
    } else if lower.ends_with(".py") {
        Some("scripts")
    } else if lower.ends_with(".json") {
        Some("escenas")
    } else if lower.ends_with(".ttf") || lower.ends_with(".otf") {
        Some("fuentes")
    } else {
        None
    }
}

/// Cambia en los archivos del proyecto las referencias a `from` por `to`
/// (rutas de imágenes, sonidos y escenas, nombres de prefabs y módulos de
/// scripts). Devuelve cuántos archivos cambió.
pub fn update_references(root: &Path, from: &str, to: &str) -> usize {
    let mut pairs: Vec<(String, String)> = vec![(format!("\"{from}\""), format!("\"{to}\""))];
    let stem = |rel: &str, dir: &str, ext: &str| {
        rel.strip_prefix(dir)
            .and_then(|r| r.strip_suffix(ext))
            .map(str::to_owned)
    };
    if let (Some(a), Some(b)) = (
        stem(from, "prefabs/", ".json"),
        stem(to, "prefabs/", ".json"),
    ) {
        pairs.push((
            format!("\"prefab\": \"{a}\""),
            format!("\"prefab\": \"{b}\""),
        ));
        pairs.push((format!("\"prefab\":\"{a}\""), format!("\"prefab\":\"{b}\"")));
        pairs.push((format!("spawn(\"{a}\""), format!("spawn(\"{b}\"")));
        pairs.push((format!("spawn('{a}'"), format!("spawn('{b}'")));
    }
    if let (Some(a), Some(b)) = (stem(from, "scripts/", ".py"), stem(to, "scripts/", ".py")) {
        let (a, b) = (a.replace('/', "."), b.replace('/', "."));
        pairs.push((format!("\"{a}."), format!("\"{b}.")));
    }
    let mut changed = 0;
    let mut files = crate::project::list(root, "", "json");
    files.extend(crate::project::list(root, "", "py"));
    for rel in files {
        if rel.starts_with('.') {
            continue;
        }
        let path = full(root, &rel);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let mut new = text.clone();
        for (a, b) in &pairs {
            new = new.replace(a, b);
        }
        if new != text && std::fs::write(&path, new).is_ok() {
            changed += 1;
        }
    }
    changed
}

/// Busca qué archivos del proyecto (escenas, prefabs o scripts) referencian a `rel`.
pub fn find_references(root: &Path, rel: &str) -> Vec<String> {
    let mut needles: Vec<String> = vec![format!("\"{rel}\""), format!("'{rel}'")];
    if let Some(prefab) = rel
        .strip_prefix("prefabs/")
        .and_then(|s| s.strip_suffix(".json"))
    {
        needles.push(format!("\"prefab\": \"{prefab}\""));
        needles.push(format!("\"prefab\":\"{prefab}\""));
        needles.push(format!("spawn(\"{prefab}\""));
        needles.push(format!("spawn('{prefab}'"));
    }
    if let Some(stem) = rel
        .strip_prefix("scripts/")
        .and_then(|s| s.strip_suffix(".py"))
    {
        let module = stem.replace('/', ".");
        needles.push(format!("\"{module}."));
        needles.push(format!("import {module}"));
        needles.push(format!("from {module}"));
    }

    let mut files = crate::project::list(root, "", "json");
    files.extend(crate::project::list(root, "", "py"));
    let mut refs = Vec::new();
    for other in files {
        if other.starts_with('.') || other == rel {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(full(root, &other)) else {
            continue;
        };
        if needles.iter().any(|n| text.contains(n)) {
            refs.push(other);
        }
    }
    refs.sort();
    refs.dedup();
    refs
}

/// Desvincula de forma segura las referencias a `rel` (script `.py`, imagen `.png`
/// o prefab `prefabs/*.json`) en los JSON del proyecto para evitar errores fantasma.
/// Devuelve cuántos archivos modificó.
pub fn unlink_references(root: &Path, rel: &str) -> usize {
    let script_prefix = rel
        .strip_prefix("scripts/")
        .and_then(|s| s.strip_suffix(".py"))
        .map(|stem| format!("{}.", stem.replace('/', ".")));
    let prefab_name = rel
        .strip_prefix("prefabs/")
        .and_then(|s| s.strip_suffix(".json"))
        .map(str::to_owned);
    let image_rel = rel.to_lowercase().ends_with(".png").then_some(rel);

    if script_prefix.is_none() && prefab_name.is_none() && image_rel.is_none() {
        return 0;
    }

    let mut changed_files = 0;
    for other in crate::project::list(root, "", "json") {
        if other.starts_with('.') || other == rel {
            continue;
        }
        let path = full(root, &other);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let mut modified = false;

        if let Some(root_obj) = val.as_object_mut() {
            // 1. Caso prefab raíz (prefabs/*.json).
            if let Some(pname) = prefab_name.as_deref()
                && root_obj.get("prefab").and_then(serde_json::Value::as_str) == Some(pname)
            {
                root_obj.shift_remove("prefab");
                modified = true;
            }
            if let Some(serde_json::Value::Object(comps)) = root_obj.get_mut("componentes") {
                modified |= unlink_in_components(comps, script_prefix.as_deref(), image_rel);
            }

            // 2. Caso entidades en escenas/*.json.
            if let Some(serde_json::Value::Array(ents)) = root_obj.get_mut("entidades") {
                for ent in ents {
                    let Some(eobj) = ent.as_object_mut() else {
                        continue;
                    };
                    if let Some(pname) = prefab_name.as_deref()
                        && eobj.get("prefab").and_then(serde_json::Value::as_str) == Some(pname)
                    {
                        eobj.shift_remove("prefab");
                        modified = true;
                    }
                    if let Some(serde_json::Value::Object(comps)) = eobj.get_mut("componentes") {
                        modified |=
                            unlink_in_components(comps, script_prefix.as_deref(), image_rel);
                    }
                }
            }

            // 3. Caso leyenda del tilemap en escenas/*.json.
            if let Some(pname) = prefab_name.as_deref()
                && let Some(serde_json::Value::Object(tm)) = root_obj.get_mut("tilemap")
                && let Some(serde_json::Value::Object(leyenda)) = tm.get_mut("leyenda")
            {
                for entry in leyenda.values_mut() {
                    if let Some(eobj) = entry.as_object_mut()
                        && eobj.get("prefab").and_then(serde_json::Value::as_str) == Some(pname)
                    {
                        eobj.shift_remove("prefab");
                        modified = true;
                    }
                }
            }
        }

        if modified {
            let formatted = format!("{}\n", crate::json_fmt::to_pretty(&val));
            if std::fs::write(&path, formatted).is_ok() {
                changed_files += 1;
            }
        }
    }
    changed_files
}

fn unlink_in_components(
    comps: &mut serde_json::Map<String, serde_json::Value>,
    script_prefix: Option<&str>,
    image_rel: Option<&str>,
) -> bool {
    let mut modified = false;
    if let Some(prefix) = script_prefix {
        let matches = match comps.get("script") {
            Some(serde_json::Value::String(s)) => s.starts_with(prefix),
            Some(serde_json::Value::Object(obj)) => obj
                .get("clase")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|s| s.starts_with(prefix)),
            _ => false,
        };
        if matches {
            comps.shift_remove("script");
            modified = true;
        }
    }
    if let Some(img) = image_rel
        && let Some(serde_json::Value::Object(sprite)) = comps.get_mut("sprite")
        && sprite.get("imagen").and_then(serde_json::Value::as_str) == Some(img)
    {
        crate::inspector::set_sprite_image(sprite, None);
        modified = true;
    }
    modified
}

/// Mueve `rel` a la papelera del proyecto (`.papelera/`), sin borrarlo del todo.
pub fn move_to_trash(root: &Path, rel: &str) -> Result<String, String> {
    let from = full(root, rel);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let name = rel.replace('/', "_");
    let to = root.join(".papelera").join(format!("{stamp}_{name}"));
    std::fs::create_dir_all(to.parent().unwrap_or(root)).map_err(|e| e.to_string())?;
    std::fs::rename(&from, &to).map_err(|e| format!("no se pudo mover {rel}: {e}"))?;
    Ok(format!(
        "{rel} se movió a la carpeta .papelera del proyecto (puedes recuperarlo de ahí)"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arbol_y_referencias() {
        let dir = std::env::temp_dir()
            .join("motor_ide_pruebas")
            .join(format!("arbol-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = [
            ("proyecto.json", "{}"),
            (
                "escenas/a.json",
                r#"{ "tilemap": { "imagen": "imagenes/t.png", "leyenda": { "o": { "prefab": "moneda" } } }, "entidades": [ { "componentes": { "script": "jugador.Jugador" } } ] }"#,
            ),
            ("prefabs/moneda.json", "{}"),
            ("scripts/jugador.py", "Scene.spawn(\"moneda\", (0, 0))\n"),
            ("scripts/__pycache__/x.pyc", ""),
            ("imagenes/t.png", ""),
        ];
        for (rel, text) in files {
            let p = full(&dir, rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let tree = scan(&dir);
        let names: Vec<_> = tree.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(
            names,
            ["escenas", "imagenes", "prefabs", "scripts", "proyecto.json"]
        );
        assert_eq!(tree[3].children.len(), 1, "sin __pycache__");

        assert_eq!(
            update_references(&dir, "prefabs/moneda.json", "prefabs/oro.json"),
            2
        );
        assert_eq!(
            update_references(&dir, "imagenes/t.png", "imagenes/tiles.png"),
            1
        );
        assert_eq!(
            update_references(&dir, "scripts/jugador.py", "scripts/heroe.py"),
            1
        );
        let scene = std::fs::read_to_string(full(&dir, "escenas/a.json")).unwrap();
        assert!(scene.contains("\"prefab\": \"oro\""), "{scene}");
        assert!(scene.contains("\"imagenes/tiles.png\""));
        assert!(scene.contains("\"heroe.Jugador\""));
        let py = std::fs::read_to_string(full(&dir, "scripts/jugador.py")).unwrap();
        assert!(py.contains("spawn(\"oro\""));

        let msg = move_to_trash(&dir, "imagenes/t.png").unwrap();
        assert!(msg.contains(".papelera"));
        assert!(!full(&dir, "imagenes/t.png").exists());
        assert_eq!(folder_for("Salto.WAV"), Some("sonidos"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn buscar_y_desvincular_referencias_al_borrar() {
        let dir = std::env::temp_dir()
            .join("motor_ide_pruebas")
            .join(format!("desvincular-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = [
            ("proyecto.json", "{}"),
            (
                "escenas/nivel.json",
                r#"{
                  "entidades": [
                    { "nombre": "hero", "posicion": [16, 16], "componentes": { "script": "jugador.Jugador", "sprite": { "imagen": "imagenes/hero.png" } } },
                    { "prefab": "moneda", "posicion": [32, 16] }
                  ]
                }"#,
            ),
            (
                "prefabs/moneda.json",
                r#"{ "componentes": { "script": { "clase": "jugador.Otro", "valor": 5 }, "sprite": { "imagen": "imagenes/hero.png" } } }"#,
            ),
            ("scripts/jugador.py", "class Jugador: pass\n"),
            ("imagenes/hero.png", ""),
        ];
        for (rel, text) in files {
            let p = full(&dir, rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }

        let refs = find_references(&dir, "scripts/jugador.py");
        assert_eq!(refs, vec!["escenas/nivel.json", "prefabs/moneda.json"]);

        assert_eq!(unlink_references(&dir, "scripts/jugador.py"), 2);
        assert!(find_references(&dir, "scripts/jugador.py").is_empty());

        assert_eq!(unlink_references(&dir, "imagenes/hero.png"), 2);
        let scene: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(full(&dir, "escenas/nivel.json")).unwrap())
                .unwrap();
        let sprite = &scene["entidades"][0]["componentes"]["sprite"];
        assert!(sprite.get("imagen").is_none());
        assert!(sprite.get("forma").is_none());
        assert!(sprite.get("color").is_some());

        assert_eq!(unlink_references(&dir, "prefabs/moneda.json"), 1);
        let scene: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(full(&dir, "escenas/nivel.json")).unwrap())
                .unwrap();
        assert!(scene["entidades"][1].get("prefab").is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
