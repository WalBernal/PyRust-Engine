//! Inspector visual de componentes y puente «Objeto ↔ Código».
//!
//! Permite editar los componentes de una entidad o de un prefab sin escribir
//! JSON a mano: sprite, colisionador, cuerpo/personaje, etiquetas en chips y
//! tarjeta de script con lectura automática de los campos públicos de la clase
//! Python (`velocidad = 80.0`, `vidas = 3`, etc.).

use std::path::Path;

use eframe::egui::{self, Color32, RichText};
use serde_json::{Map, Value, json};

use crate::icons::{self, ButtonStyle, Icon};
use crate::project::{self, ProjectFiles, class_name, full};
use crate::theme;

/// Valor por defecto de un campo de clase detectado en un script Python.
#[derive(Debug, Clone, PartialEq)]
pub enum PyFieldDefault {
    /// Número entero.
    Int(i64),
    /// Número decimal.
    Float(f64),
    /// Booleano (`True` / `False`).
    Bool(bool),
    /// Cadena de texto.
    Text(String),
}

/// Un campo configurable en una clase Python (`velocidad = 85.0`).
#[derive(Debug, Clone, PartialEq)]
pub struct PyField {
    /// Nombre del atributo.
    pub name: String,
    /// Valor por defecto encontrado en la clase.
    pub default: PyFieldDefault,
    /// Comentario en la misma línea (si existe), usado como ayuda.
    pub comment: String,
}

/// Acción solicitada desde el inspector visual (abrir o crear un script).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspectorAction {
    /// Abrir el archivo de script (`scripts/heroe.py`) en el editor de código.
    OpenScript(String),
    /// Crear un script nuevo con nombre base y conectarlo al componente `script`.
    CreateScript {
        /// Nombre sugerido para el archivo (sin `.py`).
        stem: String,
        /// Plantilla contextual (personaje, sensor o genérica).
        template_kind: ScriptTemplateKind,
    },
}

/// Tipo de plantilla contextual al crear un script desde un objeto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptTemplateKind {
    /// Personaje controlable con WASD/flechas.
    Character,
    /// Objeto coleccionable o disparador (sensor).
    Sensor,
    /// Objeto genérico con `on_start` y `on_update`.
    Generic,
}

/// Genera el código inicial de un script Python según los componentes del objeto.
pub fn generate_script_source(stem: &str, kind: ScriptTemplateKind) -> (String, String) {
    let cls = class_name(stem);
    let src = match kind {
        ScriptTemplateKind::Character => format!(
            "from motor import Input, Script\n\n\nclass {cls}(Script):\n    \"\"\"Control del personaje {stem}.\"\"\"\n\n    velocidad = 110.0  # unidades por segundo\n\n    def on_start(self):\n        self.puntos = 0\n\n    def on_update(self, dt):\n        direccion = Input.vector()\n        self.velocity = direccion * self.velocidad\n        if direccion.x != 0:\n            self.entity.flip_x = direccion.x < 0\n\n    def on_collision(self, otra):\n        if otra.has_tag(\"moneda\"):\n            otra.destroy()\n            self.puntos += 1\n            print(\"Puntos:\", self.puntos)\n"
        ),
        ScriptTemplateKind::Sensor => format!(
            "from motor import Script\n\n\nclass {cls}(Script):\n    \"\"\"Comportamiento del objeto interactivo {stem}.\"\"\"\n\n    valor = 1\n\n    def on_collision(self, otra):\n        if otra.has_tag(\"jugador\") or otra.has_tag(\"heroe\"):\n            print(\"Activado:\", self.name or \"{stem}\")\n            self.destroy()\n"
        ),
        ScriptTemplateKind::Generic => format!(
            "from motor import Input, Scene, Script, Vec2\n\n\nclass {cls}(Script):\n    \"\"\"Comportamiento de {stem}.\"\"\"\n\n    velocidad = 80.0\n\n    def on_start(self):\n        pass\n\n    def on_update(self, dt):\n        pass\n\n    def on_collision(self, otra):\n        pass\n"
        ),
    };
    (cls, src)
}

/// Convierte una especificación `"modulo.Clase"` en la ruta relativa `scripts/modulo.py`.
pub fn script_spec_to_rel(spec: &str) -> Option<String> {
    let (module, _) = spec.rsplit_once('.')?;
    if module.is_empty() {
        return None;
    }
    Some(format!("scripts/{}.py", module.replace('.', "/")))
}

/// Extrae el nombre del script (`"modulo.Clase"`) de un componente `script`
/// (que puede ser cadena o `{ "clase": "...", ... }`).
pub fn script_spec_of(comps: &Map<String, Value>) -> Option<String> {
    match comps.get("script") {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Object(obj)) => obj
            .get("clase")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
        _ => None,
    }
}

/// Resuelve el script efectivo de una entidad (propio o heredado de su prefab).
pub fn resolve_entity_script(root: &Path, entity: &Value) -> Option<String> {
    if let Some(comps) = entity.get("componentes").and_then(Value::as_object)
        && let Some(spec) = script_spec_of(comps)
    {
        return Some(spec);
    }
    let prefab = entity.get("prefab").and_then(Value::as_str)?;
    resolve_prefab_script(root, prefab)
}

/// Lee el componente `script` de un prefab (siguiendo herencia `"prefab"`).
pub fn resolve_prefab_script(root: &Path, prefab: &str) -> Option<String> {
    let comps = resolve_prefab_components(root, prefab);
    script_spec_of(&comps)
}

/// Componentes heredados de un prefab base para diferenciarlos de los propios en el Inspector.
#[derive(Debug, Clone, Copy)]
pub struct InheritedPrefab<'a> {
    /// Nombre del prefab (sin `prefabs/` ni `.json`).
    pub name: &'a str,
    /// Mapa efectivo de componentes heredados del prefab (con su cadena de herencia resuelta).
    pub comps: &'a Map<String, Value>,
}

/// Resuelve todos los componentes efectivos de un prefab (siguiendo su cadena `"prefab"`).
pub fn resolve_prefab_components(root: &Path, prefab: &str) -> Map<String, Value> {
    let mut chain: Vec<Map<String, Value>> = Vec::new();
    let mut current = prefab.to_owned();
    for _ in 0..8 {
        let Ok(text) = std::fs::read_to_string(full(root, &format!("prefabs/{current}.json")))
        else {
            break;
        };
        let Ok(val) = serde_json::from_str::<Value>(&text) else {
            break;
        };
        if let Some(comps) = val.get("componentes").and_then(Value::as_object) {
            chain.push(comps.clone());
        }
        let Some(parent) = val.get("prefab").and_then(Value::as_str) else {
            break;
        };
        current = parent.to_owned();
    }
    let mut merged = Map::new();
    for comps in chain.into_iter().rev() {
        for (k, v) in comps {
            merged.insert(k, v);
        }
    }
    merged
}

/// Lee los atributos de clase públicos de `class_name` dentro de un script Python.
pub fn parse_script_fields(source: &str, target_class: &str) -> Vec<PyField> {
    let mut fields = Vec::new();
    let mut in_class = false;
    for line in source.lines() {
        let trimmed = line.trim();
        let indent = line.len() - line.trim_start().len();
        if indent == 0 {
            if let Some(rest) = trimmed.strip_prefix("class ") {
                let name = rest.split(['(', ':']).next().unwrap_or("").trim();
                in_class = name == target_class;
            } else if !trimmed.is_empty() && !trimmed.starts_with('#') {
                in_class = false;
            }
            continue;
        }
        if !in_class || indent != 4 {
            continue;
        }
        if trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("def ")
            || trimmed.starts_with("class ")
            || trimmed.starts_with('@')
            || trimmed.starts_with('"')
            || trimmed.starts_with('\'')
        {
            continue;
        }
        let (code, comment) = match trimmed.split_once('#') {
            Some((c, cm)) => (c.trim(), cm.trim().to_owned()),
            None => (trimmed, String::new()),
        };
        let Some((lhs, rhs)) = code.split_once('=') else {
            continue;
        };
        if rhs.starts_with('=') {
            continue;
        }
        let name = lhs.split(':').next().unwrap_or("").trim();
        if name.is_empty()
            || name.starts_with('_')
            || !name.chars().all(|c| c.is_alphanumeric() || c == '_')
        {
            continue;
        }
        let rhs = rhs.trim();
        let default = if rhs == "True" {
            Some(PyFieldDefault::Bool(true))
        } else if rhs == "False" {
            Some(PyFieldDefault::Bool(false))
        } else if let Ok(i) = rhs.parse::<i64>() {
            Some(PyFieldDefault::Int(i))
        } else if let Ok(f) = rhs.parse::<f64>() {
            Some(PyFieldDefault::Float(f))
        } else if ((rhs.starts_with('"') && rhs.ends_with('"'))
            || (rhs.starts_with('\'') && rhs.ends_with('\'')))
            && rhs.len() >= 2
        {
            Some(PyFieldDefault::Text(rhs[1..rhs.len() - 1].to_owned()))
        } else {
            None
        };
        if let Some(default) = default {
            fields.push(PyField {
                name: name.to_owned(),
                default,
                comment,
            });
        }
    }
    fields
}

/// Lee los campos públicos de un script dado su `"modulo.Clase"`.
pub fn script_fields_for(root: &Path, spec: &str) -> Vec<PyField> {
    let Some((_, cls)) = spec.rsplit_once('.') else {
        return Vec::new();
    };
    let Some(rel) = script_spec_to_rel(spec) else {
        return Vec::new();
    };
    let Ok(text) = std::fs::read_to_string(full(root, &rel)) else {
        return Vec::new();
    };
    parse_script_fields(&text, cls)
}

/// Lista de specs `"modulo.Clase"` disponibles en el proyecto.
pub fn available_scripts(root: &Path, files: &ProjectFiles) -> Vec<String> {
    let mut out = Vec::new();
    for rel in &files.scripts {
        let Some(stem) = rel
            .strip_prefix("scripts/")
            .and_then(|s| s.strip_suffix(".py"))
        else {
            continue;
        };
        let module = stem.replace('/', ".");
        let Ok(text) = std::fs::read_to_string(full(root, rel)) else {
            continue;
        };
        let mut found = false;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("class ") {
                let cls = rest.split(['(', ':']).next().unwrap_or("").trim();
                if !cls.is_empty() {
                    out.push(format!("{module}.{cls}"));
                    found = true;
                }
            }
        }
        if !found {
            let last = module.rsplit('.').next().unwrap_or(&module);
            out.push(format!("{module}.{}", class_name(last)));
        }
    }
    out
}

/// Dibuja la tarjeta visual de Script + edición de variables públicas Python
/// y los editores visuales de componentes (`sprite`, `colisionador`, `cuerpo`,
/// `personaje`, `etiquetas`), diferenciando claramente los heredados de un
/// prefab frente a los personalizados en la instancia. Devuelve `(changed, action)`.
pub fn visual_components_ui(
    ui: &mut egui::Ui,
    root: &Path,
    comps: &mut Map<String, Value>,
    inherited: Option<InheritedPrefab<'_>>,
    suggested_stem: &str,
    files: &ProjectFiles,
    new_tag_buf: &mut String,
) -> (bool, Option<InspectorAction>) {
    let mut changed = false;
    let mut action = None;
    let inherited_script = inherited.as_ref().and_then(|p| script_spec_of(p.comps));
    let inherited_has = |key: &str| {
        inherited
            .as_ref()
            .is_some_and(|p| p.comps.contains_key(key))
    };

    // --- 1. Tarjeta protagonista: Script Python -----------------------------
    let own_spec = script_spec_of(comps);
    let effective_spec = own_spec.as_deref().or(inherited_script.as_deref()).map(str::to_owned);

    egui::Frame::new()
        .fill(theme::editor())
        .stroke(egui::Stroke::new(1.0, theme::accent().gamma_multiply(0.4)))
        .corner_radius(7.0)
        .inner_margin(egui::Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                icons::show(ui, Icon::Code, theme::accent());
                ui.label(RichText::new("Comportamiento (Python)").strong());
            });
            ui.add_space(3.0);
            if let Some(spec) = &effective_spec {
                let script_rel = script_spec_to_rel(spec);
                let script_exists = script_rel
                    .as_deref()
                    .is_some_and(|r| full(root, r).is_file());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(spec)
                            .monospace()
                            .color(if script_exists {
                                theme::accent()
                            } else {
                                theme::error()
                            }),
                    );
                    if own_spec.is_none()
                        && let Some(p) = &inherited
                    {
                        ui.label(
                            RichText::new(format!("(del prefab «{}»)", p.name))
                                .small()
                                .color(theme::dim()),
                        );
                    }
                });
                if !script_exists {
                    let missing_rel = script_rel.as_deref().unwrap_or(spec.as_str());
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new(format!(
                            "⚠ El archivo «{missing_rel}» fue eliminado. Causará error al ejecutar (F5)."
                        ))
                        .small()
                        .color(theme::error()),
                    );
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if script_exists {
                        if let Some(rel) = script_rel
                            && icons::button(
                                ui,
                                Icon::Code,
                                "Editar código",
                                ButtonStyle::Primary(theme::accent()),
                            )
                            .on_hover_text(format!("Abre {rel} (también doble clic en el mapa)"))
                            .clicked()
                        {
                            action = Some(InspectorAction::OpenScript(rel));
                        }
                    } else {
                        let stem = spec
                            .split('.')
                            .next()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(suggested_stem)
                            .to_owned();
                        let kind = infer_template_kind(comps);
                        if icons::button(
                            ui,
                            Icon::Plus,
                            "Recrear script",
                            ButtonStyle::Primary(theme::ok()),
                        )
                        .on_hover_text("Vuelve a crear el archivo .py faltante y lo abre")
                        .clicked()
                        {
                            action = Some(InspectorAction::CreateScript {
                                stem,
                                template_kind: kind,
                            });
                        }
                    }
                    if own_spec.is_some() {
                        let label = if !script_exists {
                            "Desvincular"
                        } else if inherited_script.is_some() {
                            "Restaurar"
                        } else {
                            "Quitar"
                        };
                        if ui
                            .small_button(label)
                            .on_hover_text("Desvincula el script propio de este objeto")
                            .clicked()
                        {
                            comps.shift_remove("script");
                            changed = true;
                        }
                    }
                });

                // Campos públicos editables del script!
                let fields = script_fields_for(root, spec);
                if !fields.is_empty() {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Variables del script (personalizables aquí):")
                            .small()
                            .color(theme::dim()),
                    );
                    egui::Grid::new(("py_fields", spec))
                        .num_columns(2)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            for f in &fields {
                                let label = ui.label(RichText::new(&f.name).monospace().small());
                                if !f.comment.is_empty() {
                                    label.on_hover_text(&f.comment);
                                }
                                let current = comps
                                    .get("script")
                                    .and_then(Value::as_object)
                                    .and_then(|o| o.get(&f.name))
                                    .cloned();
                                let mut updated: Option<Value> = None;
                                match &f.default {
                                    PyFieldDefault::Float(def) => {
                                        let mut v =
                                            current.as_ref().and_then(Value::as_f64).unwrap_or(*def);
                                        if ui
                                            .add(egui::DragValue::new(&mut v).speed(1.0))
                                            .changed()
                                        {
                                            updated = Some(json!(v));
                                        }
                                    }
                                    PyFieldDefault::Int(def) => {
                                        let mut v =
                                            current.as_ref().and_then(Value::as_i64).unwrap_or(*def);
                                        if ui
                                            .add(egui::DragValue::new(&mut v).speed(1.0))
                                            .changed()
                                        {
                                            updated = Some(json!(v));
                                        }
                                    }
                                    PyFieldDefault::Bool(def) => {
                                        let mut v = current
                                            .as_ref()
                                            .and_then(Value::as_bool)
                                            .unwrap_or(*def);
                                        if ui.checkbox(&mut v, "").changed() {
                                            updated = Some(json!(v));
                                        }
                                    }
                                    PyFieldDefault::Text(def) => {
                                        let mut v = current
                                            .as_ref()
                                            .and_then(Value::as_str)
                                            .unwrap_or(def)
                                            .to_owned();
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut v)
                                                    .desired_width(110.0),
                                            )
                                            .changed()
                                        {
                                            updated = Some(json!(v));
                                        }
                                    }
                                }
                                if let Some(val) = updated {
                                    set_script_field(comps, spec, &f.name, val);
                                    changed = true;
                                }
                                ui.end_row();
                            }
                        });
                }
            } else {
                ui.label(
                    RichText::new("Este objeto aún no tiene código Python.")
                        .small()
                        .color(theme::dim()),
                );
                ui.add_space(4.0);
                let kind = infer_template_kind(comps);
                if icons::button(
                    ui,
                    Icon::Plus,
                    "Crear y programar script",
                    ButtonStyle::Primary(theme::ok()),
                )
                .on_hover_text("Crea un archivo .py listo, lo conecta aquí y abre el editor")
                .clicked()
                {
                    action = Some(InspectorAction::CreateScript {
                        stem: suggested_stem.to_owned(),
                        template_kind: kind,
                    });
                }
            }

            // Selector rápido de scripts existentes.
            let scripts = available_scripts(root, files);
            if !scripts.is_empty() {
                ui.add_space(4.0);
                let mut picked = own_spec.clone().unwrap_or_default();
                let before = picked.clone();
                egui::ComboBox::from_id_salt("elegir_script_visual")
                    .selected_text(if picked.is_empty() {
                        "Asignar script existente…"
                    } else {
                        picked.as_str()
                    })
                    .width(ui.available_width().min(220.0))
                    .show_ui(ui, |ui| {
                        for s in &scripts {
                            ui.selectable_value(&mut picked, s.clone(), s);
                        }
                    });
                if picked != before && !picked.is_empty() {
                    comps.insert("script".into(), Value::String(picked));
                    changed = true;
                }
            }
        });

    ui.add_space(6.0);

    // --- 2. Sprite visual ---------------------------------------------------
    if let Some(Value::Object(sprite)) = comps.get_mut("sprite") {
        let mut remove = false;
        let is_override = inherited_has("sprite");
        component_card(ui, "Sprite (aspecto)", is_override, &mut remove, |ui| {
            let mut img = sprite
                .get("imagen")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let prev_img = img.clone();
            ui.horizontal(|ui| {
                ui.label("Imagen:");
                egui::ComboBox::from_id_salt("vis_sprite_img")
                    .selected_text(if img.is_empty() {
                        "(color sólido)"
                    } else {
                        img.trim_start_matches("imagenes/")
                    })
                    .width(145.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut img, String::new(), "(color sólido)");
                        for f in &files.images {
                            ui.selectable_value(
                                &mut img,
                                f.clone(),
                                f.trim_start_matches("imagenes/"),
                            );
                        }
                    });
            });
            if img != prev_img {
                set_sprite_image(sprite, (!img.is_empty()).then_some(img.as_str()));
                changed = true;
            }

            if img.is_empty() {
                let mut shape = sprite
                    .get("forma")
                    .and_then(Value::as_str)
                    .unwrap_or("caja")
                    .to_owned();
                let prev_shape = shape.clone();
                ui.horizontal(|ui| {
                    ui.label("Forma:");
                    egui::ComboBox::from_id_salt("vis_sprite_shape")
                        .selected_text(&shape)
                        .width(100.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut shape, "caja".to_owned(), "caja");
                            ui.selectable_value(&mut shape, "circulo".to_owned(), "circulo");
                        });
                });
                if shape != prev_shape {
                    set_sprite_shape(sprite, &shape);
                    changed = true;
                }
            }

            ui.horizontal(|ui| {
                ui.label(if img.is_empty() { "Color:" } else { "Tinte:" });
                let hex = sprite
                    .get("color")
                    .and_then(Value::as_str)
                    .and_then(project::parse_hex)
                    .unwrap_or([255, 255, 255, 255]);
                let mut c = Color32::from_rgba_unmultiplied(hex[0], hex[1], hex[2], hex[3]);
                if ui.color_edit_button_srgba(&mut c).changed() {
                    sprite.insert(
                        "color".into(),
                        json!(project::to_hex(c.to_srgba_unmultiplied())),
                    );
                    changed = true;
                }
                ui.label("Capa:");
                let mut layer = sprite.get("capa").and_then(Value::as_i64).unwrap_or(0);
                if ui.add(egui::DragValue::new(&mut layer).speed(1)).changed() {
                    if layer == 0 {
                        sprite.shift_remove("capa");
                    } else {
                        sprite.insert("capa".into(), json!(layer));
                    }
                    changed = true;
                }
            });
        });
        if remove {
            comps.shift_remove("sprite");
            changed = true;
        }
    } else if let Some(p) = inherited
        && let Some(val) = p.comps.get("sprite")
    {
        let (mut customize, mut edit_prefab) = (false, false);
        inherited_component_card(
            ui,
            "Sprite (aspecto)",
            p.name,
            &summarize_component("sprite", val),
            &mut customize,
            &mut edit_prefab,
        );
        if customize {
            comps.insert("sprite".into(), val.clone());
            changed = true;
        } else if edit_prefab {
            action = Some(InspectorAction::OpenScript(format!(
                "prefabs/{}.json",
                p.name
            )));
        }
    }

    // --- 3. Colisionador ----------------------------------------------------
    if let Some(Value::Object(col)) = comps.get_mut("colisionador") {
        let mut remove = false;
        let is_override = inherited_has("colisionador");
        component_card(ui, "Colisionador (hitbox)", is_override, &mut remove, |ui| {
            let mut shape = col
                .get("forma")
                .and_then(Value::as_str)
                .unwrap_or("caja")
                .to_owned();
            let prev_shape = shape.clone();
            ui.horizontal(|ui| {
                ui.label("Forma:");
                egui::ComboBox::from_id_salt("vis_col_shape")
                    .selected_text(&shape)
                    .width(100.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut shape, "caja".to_owned(), "caja");
                        ui.selectable_value(&mut shape, "circulo".to_owned(), "circulo");
                        ui.selectable_value(&mut shape, "capsula".to_owned(), "capsula");
                    });
            });
            if shape != prev_shape {
                col.insert("forma".into(), json!(shape));
                if shape == "circulo" {
                    col.shift_remove("tamano");
                    col.entry("radio").or_insert_with(|| json!(8));
                } else {
                    col.entry("tamano").or_insert_with(|| json!([16, 16]));
                }
                changed = true;
            }
            if shape == "circulo" {
                let mut r = col.get("radio").and_then(Value::as_f64).unwrap_or(8.0);
                ui.horizontal(|ui| {
                    ui.label("Radio:");
                    if ui
                        .add(egui::DragValue::new(&mut r).range(1.0..=512.0).speed(0.5))
                        .changed()
                    {
                        col.insert("radio".into(), json!(r));
                        changed = true;
                    }
                });
            } else {
                let mut sz = col
                    .get("tamano")
                    .and_then(Value::as_array)
                    .and_then(|a| Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?]))
                    .unwrap_or([16.0, 16.0]);
                ui.horizontal(|ui| {
                    ui.label("Tamaño:");
                    let a = ui.add(
                        egui::DragValue::new(&mut sz[0])
                            .range(1.0..=512.0)
                            .prefix("an "),
                    );
                    let b = ui.add(
                        egui::DragValue::new(&mut sz[1])
                            .range(1.0..=512.0)
                            .prefix("al "),
                    );
                    if a.changed() || b.changed() {
                        col.insert("tamano".into(), json!(sz));
                        changed = true;
                    }
                });
            }
            let mut sensor = col.get("sensor").and_then(Value::as_bool).unwrap_or(false);
            if ui
                .checkbox(&mut sensor, "Sensor (detecta sin bloquear)")
                .changed()
            {
                if sensor {
                    col.insert("sensor".into(), json!(true));
                } else {
                    col.shift_remove("sensor");
                }
                changed = true;
            }
        });
        if remove {
            comps.shift_remove("colisionador");
            changed = true;
        }
    } else if let Some(p) = inherited
        && let Some(val) = p.comps.get("colisionador")
    {
        let (mut customize, mut edit_prefab) = (false, false);
        inherited_component_card(
            ui,
            "Colisionador (hitbox)",
            p.name,
            &summarize_component("colisionador", val),
            &mut customize,
            &mut edit_prefab,
        );
        if customize {
            comps.insert("colisionador".into(), val.clone());
            changed = true;
        } else if edit_prefab {
            action = Some(InspectorAction::OpenScript(format!(
                "prefabs/{}.json",
                p.name
            )));
        }
    }

    // --- 4. Física / Movimiento (cuerpo / personaje) ------------------------
    let has_body = comps.contains_key("cuerpo");
    let has_char = comps.contains_key("personaje");
    if has_body || has_char {
        let mut remove = false;
        let title = if has_char {
            "Movimiento (personaje)"
        } else {
            "Física (cuerpo rígido)"
        };
        let is_override = if has_char {
            inherited_has("personaje")
        } else {
            inherited_has("cuerpo")
        };
        component_card(ui, title, is_override, &mut remove, |ui| {
            if let Some(Value::Object(ch)) = comps.get_mut("personaje") {
                let mut grav = ch.get("gravedad").and_then(Value::as_f64).unwrap_or(0.0);
                ui.horizontal(|ui| {
                    ui.label("Gravedad:");
                    if ui.add(egui::DragValue::new(&mut grav).speed(10.0)).changed() {
                        ch.insert("gravedad".into(), json!(grav));
                        changed = true;
                    }
                });
            } else if let Some(Value::Object(body)) = comps.get_mut("cuerpo") {
                let mut kind = body
                    .get("tipo")
                    .and_then(Value::as_str)
                    .unwrap_or("dinamico")
                    .to_owned();
                let prev = kind.clone();
                ui.horizontal(|ui| {
                    ui.label("Tipo:");
                    egui::ComboBox::from_id_salt("vis_body_kind")
                        .selected_text(&kind)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut kind, "dinamico".to_owned(), "dinamico");
                            ui.selectable_value(&mut kind, "fijo".to_owned(), "fijo");
                            ui.selectable_value(&mut kind, "cinematico".to_owned(), "cinematico");
                        });
                });
                if kind != prev {
                    body.insert("tipo".into(), json!(kind));
                    changed = true;
                }
            }
        });
        if remove {
            comps.shift_remove("personaje");
            comps.shift_remove("cuerpo");
            changed = true;
        }
    } else if let Some(p) = inherited
        && let Some((key, title, val)) = p
            .comps
            .get("personaje")
            .map(|v| ("personaje", "Movimiento (personaje)", v))
            .or_else(|| {
                p.comps
                    .get("cuerpo")
                    .map(|v| ("cuerpo", "Física (cuerpo rígido)", v))
            })
    {
        let (mut customize, mut edit_prefab) = (false, false);
        inherited_component_card(
            ui,
            title,
            p.name,
            &summarize_component(key, val),
            &mut customize,
            &mut edit_prefab,
        );
        if customize {
            comps.insert(key.to_owned(), val.clone());
            changed = true;
        } else if edit_prefab {
            action = Some(InspectorAction::OpenScript(format!(
                "prefabs/{}.json",
                p.name
            )));
        }
    }

    // --- 5. Etiquetas como chips --------------------------------------------
    if comps.contains_key("etiquetas") {
        let mut remove = false;
        let is_override = inherited_has("etiquetas");
        component_card(ui, "Etiquetas", is_override, &mut remove, |ui| {
            let mut tags: Vec<String> = comps
                .get("etiquetas")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let mut remove_idx = None;
            ui.horizontal_wrapped(|ui| {
                for (idx, tag) in tags.iter().enumerate() {
                    egui::Frame::new()
                        .fill(theme::accent().gamma_multiply(0.18))
                        .corner_radius(4.0)
                        .inner_margin(egui::Margin::symmetric(6, 2))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                ui.label(RichText::new(tag).small().color(theme::accent()));
                                if ui.small_button("×").clicked() {
                                    remove_idx = Some(idx);
                                }
                            });
                        });
                }
            });
            if let Some(idx) = remove_idx {
                tags.remove(idx);
                comps.insert("etiquetas".into(), json!(tags));
                changed = true;
            }
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(new_tag_buf)
                        .hint_text("nueva etiqueta…")
                        .desired_width(120.0),
                );
                let add = ui.small_button("+").clicked()
                    || (r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                if add {
                    let clean = new_tag_buf.trim().to_owned();
                    if !clean.is_empty() && !tags.contains(&clean) {
                        tags.push(clean);
                        comps.insert("etiquetas".into(), json!(tags));
                        changed = true;
                    }
                    new_tag_buf.clear();
                }
            });
        });
        if remove {
            comps.shift_remove("etiquetas");
            changed = true;
        }
    } else if let Some(p) = inherited
        && let Some(val) = p.comps.get("etiquetas")
    {
        let (mut customize, mut edit_prefab) = (false, false);
        inherited_component_card(
            ui,
            "Etiquetas",
            p.name,
            &summarize_component("etiquetas", val),
            &mut customize,
            &mut edit_prefab,
        );
        if customize {
            comps.insert("etiquetas".into(), val.clone());
            changed = true;
        } else if edit_prefab {
            action = Some(InspectorAction::OpenScript(format!(
                "prefabs/{}.json",
                p.name
            )));
        }
    }

    // --- 6. Botones rápidos para añadir componentes faltantes ---------------
    let missing: Vec<&str> = ["sprite", "colisionador", "personaje", "cuerpo", "etiquetas"]
        .into_iter()
        .filter(|name| !comps.contains_key(*name) && !inherited_has(name))
        .collect();

    if !missing.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Añadir:").small().color(theme::dim()));
            for name in missing {
                if ui.small_button(format!("+ {name}")).clicked() {
                    comps.insert(name.to_owned(), default_component(name));
                    changed = true;
                }
            }
        });
    }

    (changed, action)
}

/// Cambia la imagen de un componente `sprite` manteniendo siempre un JSON válido:
/// al usar `imagen` elimina `forma` (evitando el error «usa 'imagen' o 'forma', no las dos»)
/// y limpia tintes/tamaños por defecto; al volver a color sólido garantiza `tamano` y `color`.
pub fn set_sprite_image(sprite: &mut Map<String, Value>, image: Option<&str>) {
    match image.filter(|s| !s.is_empty()) {
        Some(img) => {
            sprite.insert("imagen".into(), json!(img));
            sprite.shift_remove("forma");
            // Si tenía uno de los colores de marcador por defecto, quitar el tinte para ver el PNG tal cual.
            if let Some(c) = sprite.get("color").and_then(Value::as_str)
                && matches!(
                    c.to_lowercase().as_str(),
                    "#5cc15a" | "#38e6ff" | "#22e58b"
                )
            {
                sprite.shift_remove("color");
            }
            if sprite.get("tamano") == Some(&json!([16, 16])) {
                sprite.shift_remove("tamano");
            }
        }
        None => {
            sprite.shift_remove("imagen");
            sprite.shift_remove("cuadro");
            sprite.entry("tamano").or_insert_with(|| json!([16, 16]));
            sprite.entry("color").or_insert_with(|| json!("#38e6ff"));
        }
    }
}

/// Cambia la forma de un `sprite` de color sólido (`"caja"` o `"circulo"`),
/// asegurando que no queden claves incompatibles de imagen.
pub fn set_sprite_shape(sprite: &mut Map<String, Value>, shape: &str) {
    sprite.shift_remove("imagen");
    sprite.shift_remove("cuadro");
    if shape == "caja" {
        sprite.shift_remove("forma");
    } else {
        sprite.insert("forma".into(), json!(shape));
    }
    sprite.entry("tamano").or_insert_with(|| json!([16, 16]));
    sprite.entry("color").or_insert_with(|| json!("#38e6ff"));
}

fn infer_template_kind(comps: &Map<String, Value>) -> ScriptTemplateKind {
    if comps.contains_key("personaje") {
        ScriptTemplateKind::Character
    } else if comps
        .get("colisionador")
        .and_then(|c| c.get("sensor"))
        .and_then(Value::as_bool)
        == Some(true)
    {
        ScriptTemplateKind::Sensor
    } else {
        ScriptTemplateKind::Generic
    }
}

/// Valor inicial seguro para cada componente añadido desde el Inspector visual.
pub fn default_component(name: &str) -> Value {
    match name {
        // Sin clave "forma" redundante: motor_scene usa "caja" por defecto y evita conflictos al elegir imagen.
        "sprite" => json!({ "tamano": [16, 16], "color": "#38e6ff" }),
        "colisionador" => json!({ "forma": "caja", "tamano": [16, 16] }),
        "personaje" => json!({}),
        "cuerpo" => json!({ "tipo": "dinamico" }),
        "etiquetas" => json!(["objeto"]),
        _ => json!({}),
    }
}

/// Resumen legible en 1 línea de un componente heredado del prefab.
pub fn summarize_component(name: &str, val: &Value) -> String {
    match name {
        "sprite" => {
            if let Some(img) = val.get("imagen").and_then(Value::as_str) {
                format!("imagen: {}", img.trim_start_matches("imagenes/"))
            } else {
                let shape = val.get("forma").and_then(Value::as_str).unwrap_or("caja");
                let col = val
                    .get("color")
                    .and_then(Value::as_str)
                    .unwrap_or("#ffffff");
                format!("{shape} · color {col}")
            }
        }
        "colisionador" => {
            let shape = val.get("forma").and_then(Value::as_str).unwrap_or("caja");
            let sensor = if val.get("sensor").and_then(Value::as_bool) == Some(true) {
                " · sensor"
            } else {
                ""
            };
            format!("forma {shape}{sensor}")
        }
        "personaje" => {
            let g = val.get("gravedad").and_then(Value::as_f64).unwrap_or(0.0);
            format!("personaje · gravedad {g}")
        }
        "cuerpo" => {
            let k = val
                .get("tipo")
                .and_then(Value::as_str)
                .unwrap_or("dinamico");
            format!("cuerpo {k}")
        }
        "etiquetas" => {
            let list: Vec<&str> = val
                .as_array()
                .map(|a| a.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            if list.is_empty() {
                "sin etiquetas".to_owned()
            } else {
                list.join(", ")
            }
        }
        _ => "heredado".to_owned(),
    }
}

fn inherited_component_card(
    ui: &mut egui::Ui,
    title: &str,
    prefab_name: &str,
    summary: &str,
    customize: &mut bool,
    edit_prefab: &mut bool,
) {
    ui.push_id(("heredado", title), |ui| {
        egui::Frame::new()
            .fill(theme::surface())
            .stroke(egui::Stroke::new(1.0, theme::border().gamma_multiply(0.75)))
            .corner_radius(7.0)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(title).small().strong().color(theme::dim()));
                    ui.label(
                        RichText::new(format!("(del prefab «{prefab_name}»)"))
                            .small()
                            .color(theme::cyan().gamma_multiply(0.85)),
                    );
                });
                ui.label(RichText::new(summary).small().color(theme::dim()));
                ui.add_space(3.0);
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .small_button("Personalizar aquí")
                        .on_hover_text("Crea una copia local de este componente solo para esta instancia")
                        .clicked()
                    {
                        *customize = true;
                    }
                    if ui
                        .small_button("Editar prefab")
                        .on_hover_text(format!("Abre prefabs/{prefab_name}.json para cambiar todas sus instancias"))
                        .clicked()
                    {
                        *edit_prefab = true;
                    }
                });
            });
    });
    ui.add_space(4.0);
}

fn component_card(
    ui: &mut egui::Ui,
    title: &str,
    is_override: bool,
    remove: &mut bool,
    body: impl FnOnce(&mut egui::Ui),
) {
    ui.push_id(title, |ui| {
        egui::Frame::new()
            .fill(theme::editor())
            .stroke(egui::Stroke::new(
                1.0,
                if is_override {
                    theme::cyan().gamma_multiply(0.55)
                } else {
                    theme::border()
                },
            ))
            .corner_radius(7.0)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).small().strong());
                    if is_override {
                        ui.label(
                            RichText::new("(personalizado)")
                                .small()
                                .color(theme::cyan()),
                        );
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if is_override {
                            if ui
                                .small_button("Restaurar")
                                .on_hover_text("Vuelve al valor heredado del prefab")
                                .clicked()
                            {
                                *remove = true;
                            }
                        } else if ui
                            .small_button("×")
                            .on_hover_text("Quitar componente")
                            .clicked()
                        {
                            *remove = true;
                        }
                    });
                });
                body(ui);
            });
    });
    ui.add_space(4.0);
}

fn set_script_field(comps: &mut Map<String, Value>, spec: &str, field: &str, value: Value) {
    let mut obj = match comps.get("script") {
        Some(Value::Object(m)) => m.clone(),
        _ => {
            let mut m = Map::new();
            m.insert("clase".into(), Value::String(spec.to_owned()));
            m
        }
    };
    obj.entry("clase")
        .or_insert_with(|| Value::String(spec.to_owned()));
    obj.insert(field.to_owned(), value);
    comps.insert("script".into(), Value::Object(obj));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detecta_campos_de_clase_python() {
        let src = r#"
from motor import Script

class Heroe(Script):
    """Mago."""
    velocidad = 85.0  # rapidez al caminar
    vidas_max = 3
    invulnerable = False
    apodo = "Mago"
    _oculto = 99

    def on_start(self):
        self.otra = 1
"#;
        let fields = parse_script_fields(src, "Heroe");
        assert_eq!(fields.len(), 4);
        assert_eq!(fields[0].name, "velocidad");
        assert_eq!(fields[0].default, PyFieldDefault::Float(85.0));
        assert_eq!(fields[0].comment, "rapidez al caminar");
        assert_eq!(fields[1].default, PyFieldDefault::Int(3));
        assert_eq!(fields[2].default, PyFieldDefault::Bool(false));
        assert_eq!(fields[3].default, PyFieldDefault::Text("Mago".to_owned()));
    }

    #[test]
    fn convierte_script_a_objeto_al_editar_campo() {
        let mut comps = Map::new();
        comps.insert("script".into(), json!("heroe.Heroe"));
        set_script_field(&mut comps, "heroe.Heroe", "velocidad", json!(120.0));
        assert_eq!(
            comps["script"],
            json!({ "clase": "heroe.Heroe", "velocidad": 120.0 })
        );
    }

    #[test]
    fn sprite_imagen_quita_forma_y_evita_conflicto() {
        // Caso reportado: sprite creado con forma + color y luego se le asigna imagen.
        let mut sprite: Map<String, Value> = serde_json::from_value(json!({
            "forma": "caja",
            "tamano": [16, 16],
            "color": "#5cc15a"
        }))
        .unwrap();
        set_sprite_image(&mut sprite, Some("imagenes/heroe.png"));
        assert_eq!(sprite.get("imagen"), Some(&json!("imagenes/heroe.png")));
        assert!(sprite.get("forma").is_none(), "no debe quedar 'forma' con 'imagen'");
        assert!(sprite.get("color").is_none(), "debe quitar el color de marcador");

        // Al volver a color sólido, quita imagen y garantiza tamaño/color válidos.
        set_sprite_image(&mut sprite, None);
        assert!(sprite.get("imagen").is_none());
        assert!(sprite.get("tamano").is_some());
        assert!(sprite.get("color").is_some());

        // Forma círculo limpia imagen y pone forma.
        set_sprite_shape(&mut sprite, "circulo");
        assert_eq!(sprite.get("forma"), Some(&json!("circulo")));
        assert!(sprite.get("imagen").is_none());

        // Componente sprite por defecto no incluye clave 'forma' redundante.
        let def = default_component("sprite");
        assert!(def.get("forma").is_none());
        assert!(def.get("tamano").is_some());
    }

    #[test]
    fn resuelve_componentes_heredados_en_cadena() {
        let dir = std::env::temp_dir().join(format!(
            "motor_inspector_herencia_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("prefabs")).unwrap();
        std::fs::write(
            dir.join("prefabs/base.json"),
            r#"{ "componentes": { "sprite": { "imagen": "imagenes/base.png" }, "etiquetas": ["enemigo"] } }"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("prefabs/jefe.json"),
            r#"{ "prefab": "base", "componentes": { "sprite": { "imagen": "imagenes/jefe.png" }, "colisionador": { "forma": "caja", "tamano": [24, 24] } } }"#,
        )
        .unwrap();

        let comps = resolve_prefab_components(&dir, "jefe");
        assert_eq!(
            comps["sprite"]["imagen"],
            json!("imagenes/jefe.png"),
            "el hijo sobrescribe el sprite del padre"
        );
        assert_eq!(comps["etiquetas"], json!(["enemigo"]));
        assert!(comps.contains_key("colisionador"));
        assert_eq!(
            summarize_component("sprite", &comps["sprite"]),
            "imagen: jefe.png"
        );
        assert_eq!(summarize_component("etiquetas", &comps["etiquetas"]), "enemigo");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
