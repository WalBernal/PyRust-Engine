//! Recetas de código Python y explorador rápido de la API `motor`.
//!
//! Pensado para alumnos universitarios que están empezando con Python:
//! fragmentos idiomáticos listos para insertar (añadiendo automáticamente los
//! `import` necesarios) y una referencia buscable de toda la API del motor.

use eframe::egui::{self, RichText, ScrollArea};

use crate::api::{Api, MemberKind};
use crate::theme;

/// Una receta de código reutilizable.
pub struct Recipe {
    /// Categoría (Movimiento, Física, Combate, Interfaz...).
    pub category: &'static str,
    /// Título corto.
    pub title: &'static str,
    /// Qué enseña o para qué sirve.
    pub summary: &'static str,
    /// Símbolos de `motor` que requiere importar (`from motor import ...`).
    pub imports: &'static [&'static str],
    /// Fragmento de código (indentado para pegar dentro de una clase o método).
    pub code: &'static str,
}

/// Catálogo de recetas didácticas para estudiantes de ingeniería de software.
pub const RECIPES: &[Recipe] = &[
    Recipe {
        category: "Movimiento",
        title: "Mover en 8 direcciones (WASD)",
        summary: "Mueve el personaje suavemente y voltea el sprite según la dirección.",
        imports: &["Input"],
        code: "    def on_update(self, dt):\n        dir = Input.vector()\n        self.velocity = dir * self.velocidad\n        if dir.x != 0:\n            self.entity.flip_x = dir.x < 0\n",
    },
    Recipe {
        category: "Movimiento",
        title: "Saltar con gravedad (Plataformas)",
        summary: "Salto clásico comprobando self.entity.grounded.",
        imports: &["Input", "Key", "Vec2"],
        code: "    velocidad = 140.0\n    salto = 320.0\n\n    def on_update(self, dt):\n        vx = Input.axis(Key.A, Key.D) * self.velocidad\n        vy = self.velocity.y\n        if Input.key_pressed(Key.SPACE) and self.entity.grounded:\n            vy = self.salto\n        self.velocity = Vec2(vx, vy)\n",
    },
    Recipe {
        category: "Colisiones",
        title: "Recoger objeto por etiqueta",
        summary: "Detecta una colisión con una etiqueta, suma puntos y reproduce sonido.",
        imports: &["Audio"],
        code: "    def on_collision(self, otra):\n        if otra.has_tag(\"moneda\"):\n            otra.destroy()\n            self.puntos = getattr(self, \"puntos\", 0) + 1\n            print(\"Puntos:\", self.puntos)\n",
    },
    Recipe {
        category: "Colisiones",
        title: "Cambiar de nivel al tocar meta",
        summary: "Carga otra escena cuando el jugador llega a la salida.",
        imports: &["Scene"],
        code: "    def on_collision(self, otra):\n        if otra.has_tag(\"salida\"):\n            Scene.load(\"escenas/nivel2.json\")\n",
    },
    Recipe {
        category: "Combate e IA",
        title: "Disparar proyectil hacia el ratón",
        summary: "Instancia un prefab con dirección calculada con Vec2.direction_to.",
        imports: &["Input", "Mouse", "Scene"],
        code: "    def disparar(self):\n        objetivo = Input.mouse_position()\n        direccion = self.position.direction_to(objetivo)\n        Scene.spawn(\"proyectil\", self.position, direccion=direccion)\n",
    },
    Recipe {
        category: "Combate e IA",
        title: "Enemigo con patrulla simple",
        summary: "Camina de lado a lado y gira al tocar una pared.",
        imports: &["Vec2"],
        code: "    velocidad = 60.0\n    direccion = 1.0\n\n    def on_update(self, dt):\n        if self.entity.on_wall:\n            self.direccion *= -1\n        self.velocity = Vec2(self.direccion * self.velocidad, 0)\n        self.entity.flip_x = self.direccion < 0\n",
    },
    Recipe {
        category: "Combate e IA",
        title: "Perseguir al jugador si está cerca",
        summary: "Usa Scene.find y distance_to para activar persecución.",
        imports: &["Scene", "Vec2"],
        code: "    rango_vision = 120.0\n    velocidad = 75.0\n\n    def on_update(self, dt):\n        jugador = Scene.find(\"jugador\")\n        if jugador and self.position.distance_to(jugador.position) < self.rango_vision:\n            dir = self.position.direction_to(jugador.position)\n            self.velocity = dir * self.velocidad\n        else:\n            self.velocity = Vec2.ZERO\n",
    },
    Recipe {
        category: "Interfaz y Cámara",
        title: "Cámara que sigue al jugador",
        summary: "En on_start, engancha la cámara con seguimiento suave.",
        imports: &["Camera"],
        code: "    def on_start(self):\n        Camera.follow(self.entity, speed=6.0)\n",
    },
    Recipe {
        category: "Interfaz y Cámara",
        title: "Barra de vida y marcador HUD",
        summary: "Dibuja una barra y texto fijo en pantalla con UI.",
        imports: &["UI"],
        code: "    def on_update(self, dt):\n        UI.bar((20, 20), (160, 18), self.vidas, 3, anchor=\"top_left\", text=\"Vida\")\n        UI.label(f\"Puntos: {self.puntos}\", (20, 48), anchor=\"top_left\")\n",
    },
    Recipe {
        category: "Interfaz y Cámara",
        title: "Guardar y cargar récord",
        summary: "Persiste datos entre partidas en formato JSON con Save.",
        imports: &["Save"],
        code: "    def guardar_record(self, puntos):\n        mejor = Save.load(\"record\", 0)\n        if puntos > mejor:\n            Save.store(\"record\", puntos)\n",
    },
];

/// Inserta un fragmento de código en `text` (al final o en `cursor`) y asegura
/// que `from motor import ...` incluya todos los símbolos de `imports`.
pub fn merge_recipe(text: &str, imports: &[&str], snippet: &str) -> String {
    let mut out = ensure_motor_imports(text, imports);
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.ends_with("\n\n") && !out.is_empty() {
        out.push('\n');
    }
    out.push_str(snippet);
    out
}

/// Añade a la línea `from motor import ...` los símbolos que falten (o la crea arriba).
pub fn ensure_motor_imports(text: &str, needed: &[&str]) -> String {
    if needed.is_empty() {
        return text.to_owned();
    }
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    if let Some(idx) = lines
        .iter()
        .position(|l| l.trim_start().starts_with("from motor import "))
    {
        let prefix = "from motor import ";
        let current = lines[idx].trim_start().strip_prefix(prefix).unwrap_or("");
        let mut names: Vec<String> = current
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        for &sym in needed {
            if !names.iter().any(|n| n == sym) {
                names.push(sym.to_owned());
            }
        }
        names.sort();
        lines[idx] = format!("from motor import {}", names.join(", "));
        let mut res = lines.join("\n");
        if text.ends_with('\n') {
            res.push('\n');
        }
        res
    } else {
        let mut sorted: Vec<&str> = needed.to_vec();
        sorted.sort_unstable();
        sorted.dedup();
        let header = format!("from motor import {}\n", sorted.join(", "));
        if text.is_empty() {
            header
        } else {
            format!("{header}{text}")
        }
    }
}

/// Pestaña activa del panel de ayuda del editor de código.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HelperTab {
    /// Recetas de código listas para insertar.
    #[default]
    Recipes,
    /// Explorador buscable de la API `motor`.
    Api,
}

/// Estado del panel de ayuda (recetas + API) en la pestaña Código.
#[derive(Default)]
pub struct CodeHelper {
    /// ¿Está abierto el panel lateral?
    pub open: bool,
    /// Subpestaña activa.
    pub tab: HelperTab,
    /// Filtro de búsqueda.
    pub filter: String,
    /// Grupo de API seleccionado (`Input`, `Scene`, `Entity`...).
    pub api_group: String,
}

/// Acción devuelta por el panel de ayuda al editor.
pub enum HelperAction {
    /// Insertar una receta (con sus imports).
    InsertRecipe {
        /// Símbolos a importar de `motor`.
        imports: &'static [&'static str],
        /// Código a insertar.
        code: &'static str,
        /// Título para el aviso de estado.
        title: &'static str,
    },
    /// Insertar una llamada de la API en el cursor.
    InsertSnippet(String),
}

impl CodeHelper {
    /// Dibuja el panel lateral de Recetas y API.
    pub fn ui(&mut self, ui: &mut egui::Ui, api: &Api) -> Option<HelperAction> {
        let mut action = None;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.tab, HelperTab::Recipes, "Recetas");
            ui.selectable_value(&mut self.tab, HelperTab::Api, "API motor");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Cerrar panel").clicked() {
                    self.open = false;
                }
            });
        });
        ui.add_space(4.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.filter)
                .hint_text("Filtrar…")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(4.0);
        let q = self.filter.trim().to_lowercase();

        ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| match self.tab {
                HelperTab::Recipes => {
                    let mut last_cat = "";
                    for r in RECIPES {
                        if !q.is_empty()
                            && !r.title.to_lowercase().contains(&q)
                            && !r.summary.to_lowercase().contains(&q)
                            && !r.category.to_lowercase().contains(&q)
                        {
                            continue;
                        }
                        if r.category != last_cat {
                            if !last_cat.is_empty() {
                                ui.add_space(4.0);
                            }
                            ui.label(
                                RichText::new(r.category.to_uppercase())
                                    .small()
                                    .strong()
                                    .color(theme::accent()),
                            );
                            last_cat = r.category;
                        }
                        egui::Frame::new()
                            .fill(theme::editor())
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new(r.title).strong());
                                ui.label(RichText::new(r.summary).small().color(theme::dim()));
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if ui
                                        .small_button("+ Insertar en script")
                                        .on_hover_text("Añade el código e importa lo necesario")
                                        .clicked()
                                    {
                                        action = Some(HelperAction::InsertRecipe {
                                            imports: r.imports,
                                            code: r.code,
                                            title: r.title,
                                        });
                                    }
                                    if ui.small_button("Copiar").clicked() {
                                        ui.ctx().copy_text(r.code.to_owned());
                                    }
                                });
                            });
                        ui.add_space(4.0);
                    }
                }
                HelperTab::Api => {
                    let groups: Vec<&str> = [
                        "Input", "Scene", "Entity", "Script", "Vec2", "UI", "Draw", "Camera",
                        "Audio", "Time", "Save", "Game",
                    ]
                    .into_iter()
                    .filter(|g| api.members_of(g).is_some())
                    .collect();
                    if self.api_group.is_empty()
                        && let Some(first) = groups.first()
                    {
                        self.api_group = (*first).to_owned();
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                        for g in &groups {
                            let active = self.api_group == *g;
                            if ui.selectable_label(active, *g).clicked() {
                                self.api_group = (*g).to_owned();
                            }
                        }
                    });
                    ui.separator();
                    let list_groups: Vec<&str> = if q.is_empty() {
                        vec![self.api_group.as_str()]
                    } else {
                        groups
                    };
                    for g in list_groups {
                        let Some(members) = api.members_of(g) else {
                            continue;
                        };
                        for m in members {
                            if !q.is_empty()
                                && !m.name.to_lowercase().contains(&q)
                                && !m.doc.to_lowercase().contains(&q)
                                && !g.to_lowercase().contains(&q)
                            {
                                continue;
                            }
                            let prefix = match g {
                                "Script" => "self",
                                "Entity" => "self.entity",
                                other => other,
                            };
                            let call = if m.kind == MemberKind::Method {
                                format!("{prefix}.{}()", m.name)
                            } else {
                                format!("{prefix}.{}", m.name)
                            };
                            egui::Frame::new()
                                .fill(theme::editor())
                                .corner_radius(5.0)
                                .inner_margin(egui::Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal_wrapped(|ui| {
                                        if ui
                                            .link(
                                                RichText::new(format!("{prefix}.{}", m.name))
                                                    .monospace()
                                                    .strong()
                                                    .color(theme::accent()),
                                            )
                                            .on_hover_text("Clic para insertar en el script")
                                            .clicked()
                                        {
                                            action = Some(HelperAction::InsertSnippet(call));
                                        }
                                        if !m.signature.is_empty() {
                                            ui.label(
                                                RichText::new(&m.signature)
                                                    .monospace()
                                                    .small()
                                                    .color(theme::dim()),
                                            );
                                        }
                                    });
                                    if !m.doc.is_empty() {
                                        ui.label(RichText::new(&m.doc).small().color(theme::dim()));
                                    }
                                });
                            ui.add_space(3.0);
                        }
                    }
                }
            });
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrega_imports_sin_duplicar() {
        let src = "from motor import Input, Script\n\nclass Jugador(Script):\n    pass\n";
        let merged = ensure_motor_imports(src, &["Input", "Audio", "Scene"]);
        assert!(merged.starts_with("from motor import Audio, Input, Scene, Script\n"));
        let fresh = ensure_motor_imports("x = 1\n", &["Vec2", "Input"]);
        assert!(fresh.starts_with("from motor import Input, Vec2\nx = 1\n"));
    }
}
