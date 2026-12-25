//! Editor visual de `proyecto.json` («Ajustes del juego»).
//!
//! Permite configurar título, ventana, cámara, gravedad (con presets de género),
//! pixel art, escena inicial y modo aula sin tener que editar JSON manualmente.

use std::path::Path;

use eframe::egui::{self, Color32, Id, RichText};
use serde_json::{Map, Value, json};

use crate::icons::{self, ButtonStyle, Icon};
use crate::json_fmt;
use crate::project::{self, ProjectFiles};
use crate::status::Status;
use crate::theme;

/// Modo de cámara editable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum CameraMode {
    #[default]
    FixedHeight,
    Fit,
    Pixels,
}

/// Ventana de ajustes del proyecto (`proyecto.json`).
#[derive(Default)]
pub struct ProjectSettings {
    /// ¿Está abierta la ventana?
    pub open: bool,
    title: String,
    window: [u32; 2],
    start_scene: String,
    camera_mode: CameraMode,
    camera_height: f32,
    camera_fit: [f32; 2],
    pixel_art: bool,
    gravity: [f32; 2],
    physics_unit: f32,
    bg_color: [u8; 4],
    classroom_on: bool,
    time_limit: f64,
    allowed_modules: String,
    assistant_hints: bool,
    raw: Value,
}

impl ProjectSettings {
    /// Carga `proyecto.json` desde `root` y abre la ventana.
    pub fn open(&mut self, root: &Path) -> Result<(), String> {
        let text = std::fs::read_to_string(root.join("proyecto.json"))
            .map_err(|e| format!("no se pudo leer proyecto.json: {e}"))?;
        let raw: Value =
            serde_json::from_str(&text).map_err(|e| format!("proyecto.json no es válido: {e}"))?;

        self.title = raw
            .get("titulo")
            .and_then(Value::as_str)
            .unwrap_or("Mi juego")
            .to_owned();
        self.window = raw
            .get("ventana")
            .and_then(Value::as_array)
            .and_then(|a| Some([a.first()?.as_u64()? as u32, a.get(1)?.as_u64()? as u32]))
            .unwrap_or([1280, 720]);
        self.start_scene = raw
            .get("escena")
            .and_then(Value::as_str)
            .unwrap_or("escenas/principal.json")
            .to_owned();
        self.pixel_art = raw
            .get("pixel_art")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        self.gravity = raw
            .get("gravedad")
            .and_then(Value::as_array)
            .and_then(|a| Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32]))
            .unwrap_or([0.0, 0.0]);
        self.physics_unit = raw
            .get("unidad_fisica")
            .and_then(Value::as_f64)
            .unwrap_or(16.0) as f32;
        self.bg_color = raw
            .get("fondo")
            .and_then(Value::as_str)
            .and_then(project::parse_hex)
            .unwrap_or([0x14, 0x15, 0x1f, 255]);

        if let Some(cam) = raw.get("camara").and_then(Value::as_object) {
            if let Some(h) = cam.get("alto").and_then(Value::as_f64) {
                self.camera_mode = CameraMode::FixedHeight;
                self.camera_height = h as f32;
                self.camera_fit = [320.0, h as f32];
            } else if let Some(a) = cam.get("ajustar").and_then(Value::as_array) {
                self.camera_mode = CameraMode::Fit;
                self.camera_fit = [
                    a.first().and_then(Value::as_f64).unwrap_or(640.0) as f32,
                    a.get(1).and_then(Value::as_f64).unwrap_or(360.0) as f32,
                ];
                self.camera_height = self.camera_fit[1];
            } else {
                self.camera_mode = CameraMode::Pixels;
                self.camera_height = 180.0;
                self.camera_fit = [640.0, 360.0];
            }
        } else {
            self.camera_mode = CameraMode::FixedHeight;
            self.camera_height = 180.0;
            self.camera_fit = [320.0, 180.0];
        }

        if let Some(aula) = raw.get("aula").and_then(Value::as_object) {
            self.classroom_on = true;
            self.time_limit = aula
                .get("tiempo_maximo")
                .and_then(Value::as_f64)
                .unwrap_or(2.0);
            self.allowed_modules = aula
                .get("modulos")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
        } else {
            self.classroom_on = false;
            self.time_limit = 2.0;
            self.allowed_modules = "math, random".to_owned();
        }
        self.assistant_hints = raw.get("asistente").and_then(Value::as_str) == Some("pistas");
        self.raw = raw;
        self.open = true;
        Ok(())
    }

    fn save(&self, root: &Path) -> Result<String, String> {
        let mut val = self.raw.clone();
        let Some(map) = val.as_object_mut() else {
            return Err("proyecto.json no es un objeto".to_owned());
        };
        map.insert("titulo".into(), json!(self.title.trim()));
        map.insert("ventana".into(), json!(self.window));
        map.insert("escena".into(), json!(self.start_scene));
        match self.camera_mode {
            CameraMode::FixedHeight => {
                map.insert("camara".into(), json!({ "alto": self.camera_height }));
            }
            CameraMode::Fit => {
                map.insert("camara".into(), json!({ "ajustar": self.camera_fit }));
            }
            CameraMode::Pixels => {
                map.shift_remove("camara");
            }
        }
        map.insert("pixel_art".into(), json!(self.pixel_art));
        map.insert("gravedad".into(), json!(self.gravity));
        map.insert("unidad_fisica".into(), json!(self.physics_unit));
        map.insert("fondo".into(), json!(project::to_hex(self.bg_color)));
        if self.classroom_on {
            let mut aula = Map::new();
            aula.insert("tiempo_maximo".into(), json!(self.time_limit));
            let mods: Vec<String> = self
                .allowed_modules
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            if !mods.is_empty() {
                aula.insert("modulos".into(), json!(mods));
            }
            map.insert("aula".into(), Value::Object(aula));
        } else {
            map.shift_remove("aula");
        }
        if self.assistant_hints {
            map.insert("asistente".into(), json!("pistas"));
        } else if map.get("asistente").and_then(Value::as_str) == Some("pistas") {
            map.shift_remove("asistente");
        }
        std::fs::write(root.join("proyecto.json"), json_fmt::to_pretty(&val))
            .map_err(|e| format!("no se pudo guardar proyecto.json: {e}"))?;
        Ok("Ajustes del juego guardados en proyecto.json".to_owned())
    }

    /// Dibuja la ventana de ajustes. Devuelve `true` si guardó cambios.
    pub fn ui(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        files: &ProjectFiles,
        status: &mut Status,
    ) -> bool {
        if !self.open {
            return false;
        }
        let mut open = self.open;
        let mut close_now = false;
        let mut saved = false;
        egui::Window::new("Ajustes del juego (proyecto.json)")
            .id(Id::unique("ajustes_proyecto"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_width(460.0)
            .show(ctx, |ui| {
                egui::Grid::new("settings_grid")
                    .num_columns(2)
                    .spacing([12.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("Título:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.title).desired_width(240.0),
                        );
                        ui.end_row();

                        ui.label("Escena inicial:");
                        egui::ComboBox::from_id_salt("set_start_scene")
                            .selected_text(&self.start_scene)
                            .width(240.0)
                            .show_ui(ui, |ui| {
                                for s in &files.scenes {
                                    ui.selectable_value(&mut self.start_scene, s.clone(), s);
                                }
                            });
                        ui.end_row();

                        ui.label("Ventana (px):");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut self.window[0]).range(320..=3840));
                            ui.label("×");
                            ui.add(egui::DragValue::new(&mut self.window[1]).range(240..=2160));
                            for (w, h) in [(960, 540), (1280, 720)] {
                                if ui.small_button(format!("{w}×{h}")).clicked() {
                                    self.window = [w, h];
                                }
                            }
                        });
                        ui.end_row();

                        ui.label("Cámara:");
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.selectable_value(
                                    &mut self.camera_mode,
                                    CameraMode::FixedHeight,
                                    "Alto fijo",
                                );
                                ui.selectable_value(
                                    &mut self.camera_mode,
                                    CameraMode::Fit,
                                    "Resolución virtual",
                                );
                                ui.selectable_value(
                                    &mut self.camera_mode,
                                    CameraMode::Pixels,
                                    "Píxeles",
                                );
                            });
                            match self.camera_mode {
                                CameraMode::FixedHeight => {
                                    ui.horizontal(|ui| {
                                        ui.label("Alto visible:");
                                        ui.add(
                                            egui::DragValue::new(&mut self.camera_height)
                                                .range(64.0..=1080.0),
                                        );
                                        ui.label("u");
                                    });
                                }
                                CameraMode::Fit => {
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::DragValue::new(&mut self.camera_fit[0])
                                                .range(120.0..=1920.0),
                                        );
                                        ui.label("×");
                                        ui.add(
                                            egui::DragValue::new(&mut self.camera_fit[1])
                                                .range(90.0..=1080.0),
                                        );
                                    });
                                }
                                CameraMode::Pixels => {}
                            }
                        });
                        ui.end_row();

                        ui.label("Gravedad:");
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(&mut self.gravity[0])
                                        .speed(10.0)
                                        .prefix("x "),
                                );
                                ui.add(
                                    egui::DragValue::new(&mut self.gravity[1])
                                        .speed(10.0)
                                        .prefix("y "),
                                );
                            });
                            ui.horizontal(|ui| {
                                if ui.small_button("Cenital (0)").clicked() {
                                    self.gravity = [0.0, 0.0];
                                }
                                if ui.small_button("Plataformas (-650)").clicked() {
                                    self.gravity = [0.0, -650.0];
                                }
                                if ui.small_button("Fuerte (-980)").clicked() {
                                    self.gravity = [0.0, -980.0];
                                }
                            });
                        });
                        ui.end_row();

                        ui.label("Gráficos:");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.pixel_art, "Filtro Pixel Art (nítido)");
                            let mut c = Color32::from_rgba_unmultiplied(
                                self.bg_color[0],
                                self.bg_color[1],
                                self.bg_color[2],
                                255,
                            );
                            if ui.color_edit_button_srgba(&mut c).changed() {
                                self.bg_color = c.to_srgba_unmultiplied();
                            }
                            ui.label(RichText::new("Fondo").small().color(theme::dim()));
                        });
                        ui.end_row();
                    });

                ui.separator();
                ui.label(RichText::new("Modo Aula y Docencia").strong());
                ui.checkbox(
                    &mut self.classroom_on,
                    "Activar protección de aula (límite de tiempo y módulos)",
                );
                if self.classroom_on {
                    ui.horizontal(|ui| {
                        ui.label("Tiempo máximo/cuadro:");
                        ui.add(
                            egui::DragValue::new(&mut self.time_limit)
                                .range(0.5..=10.0)
                                .speed(0.5)
                                .suffix(" s"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Módulos permitidos:");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.allowed_modules)
                                .hint_text("math, random (vacío = todos)")
                                .desired_width(220.0),
                        );
                    });
                }
                ui.checkbox(
                    &mut self.assistant_hints,
                    "Asistente IA en modo «pistas» (explica sin escribir la solución)",
                );

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if icons::button(
                        ui,
                        Icon::Save,
                        "Guardar ajustes",
                        ButtonStyle::Primary(theme::ok()),
                    )
                    .clicked()
                    {
                        match self.save(root) {
                            Ok(msg) => {
                                status.ok(msg);
                                saved = true;
                                close_now = true;
                            }
                            Err(e) => status.error(e),
                        }
                    }
                    if ui.button("Cancelar").clicked() {
                        close_now = true;
                    }
                });
            });
        self.open = open && !close_now;
        saved
    }
}
