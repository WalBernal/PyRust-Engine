//! La ventana del IDE: bienvenida, árbol del proyecto, pestañas, consola y
//! ejecutar el juego.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, Id, Key, Layout, Modifiers, RichText, ScrollArea, vec2,
};
use serde_json::Value;

use crate::agent::{AgentAction, AgentWatch};
use crate::api::Api;
use crate::audio_studio::AudioStudio;
use crate::check::{self, Severity, SyntaxChecker};
use crate::code::CodeTab;
use crate::config::{self, Config};
use crate::icons::{self, ButtonStyle, Icon};
use crate::inspector::{self, ScriptTemplateKind};
use crate::journal;
use crate::live;
use crate::maps::{MapScriptRequest, MapTab};
use crate::missions::MissionPanel;
use crate::perf;
use crate::project::{self, ProjectFiles, full, valid_name};
use crate::runner::{ConsoleLine, GameRunner, LineKind};
use crate::settings::ProjectSettings;
use crate::sprites::SpriteTab;
use crate::status::Status;
use crate::tree::{self, Node, ProjectTree, TreeAction};
use crate::{IdeOptions, ProjectCreator, TemplateInfo, json_fmt, theme};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Code,
    Sprites,
    Maps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BottomTab {
    Console,
    Problems,
    Audio,
}

/// Captura automática (para pruebas y documentación): `MOTOR_SCREENSHOT`.
struct Capture {
    path: PathBuf,
    frame: u64,
    done: Arc<AtomicBool>,
    requested: bool,
}

/// Diálogos del proyecto.
enum Dialog {
    Rename {
        rel: String,
        name: String,
    },
    Delete {
        rel: String,
        refs: Vec<String>,
        unlink: bool,
    },
    NewPrefab {
        name: String,
    },
    CloseDirty {
        tab: Tab,
        rel: String,
    },
    Export {
        zip: bool,
    },
    Exported {
        folder: PathBuf,
        zip: Option<PathBuf>,
    },
}

/// Qué hacer cuando se resuelvan los cambios sin guardar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Leave {
    Quit,
    Home,
}

/// Un proyecto abierto.
struct Workspace {
    root: PathBuf,
    files: ProjectFiles,
    nodes: Vec<Node>,
    tree: ProjectTree,
    tab: Tab,
    /// Vista dividida lado a lado (Escena + Código simultáneos).
    split_view: bool,
    code: CodeTab,
    sprites: SpriteTab,
    maps: MapTab,
    runner: GameRunner,
    status: Status,
    seen_lines: usize,
    /// ¿Se ve el panel «Rendimiento»?
    show_perf: bool,
    /// ¿Se ve el panel «En vivo» (entidades y variables Python en tiempo real)?
    show_live: bool,
    live_filter: String,
    /// Panel acoplable de Guía / Misiones (`GUIA.md`).
    missions: MissionPanel,
    /// Reproductor de audio y sintetizador 8-bit.
    audio: AudioStudio,
    /// Editor visual de `proyecto.json`.
    settings: ProjectSettings,
    /// Pestaña del panel inferior (Consola / Problemas / Audio).
    bottom_tab: BottomTab,
    /// ¿El panel inferior está expandido?
    bottom_open: bool,
    /// Mensajes de error sin leer cuando el dock inferior está colapsado.
    unread_errors: usize,
    last_tick: Instant,
    dialog: Option<Dialog>,
    /// Cambios de un agente de IA (`motor mcp`).
    agent: AgentWatch,
    /// Exportación en marcha: `(carpeta, zip)`.
    exporting: Option<(PathBuf, Option<PathBuf>)>,
}

/// Formulario de proyecto nuevo de la bienvenida.
struct NewProject {
    name: String,
    parent: PathBuf,
    /// Plantilla elegida (índice en `templates`).
    template: usize,
}

/// El IDE.
pub struct IdeApp {
    config: Config,
    motor_exe: PathBuf,
    api: Arc<Api>,
    checker: Option<SyntaxChecker>,
    creator: Option<ProjectCreator>,
    templates: Vec<TemplateInfo>,
    examples: Vec<PathBuf>,
    ws: Option<Workspace>,
    new_project: NewProject,
    welcome_status: Status,
    leave: Option<Leave>,
    allow_close: bool,
    capture: Option<Capture>,
    /// `MOTOR_IDE_EJECUTAR`: lanzar el juego al abrir (para pruebas).
    autorun: bool,
    /// Ventana de referencia rápida de atajos de teclado.
    show_shortcuts: bool,
    frame: u64,
}

/// Carpeta donde se proponen los proyectos nuevos.
fn default_parent() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    let docs = home.join("Documents");
    if docs.is_dir() { docs } else { home }.join("Juegos Motor")
}

impl IdeApp {
    /// Crea el IDE (con el proyecto de `options` o la bienvenida).
    pub fn new(cc: &eframe::CreationContext<'_>, options: IdeOptions) -> Self {
        let config_path = options
            .config_path
            .clone()
            .or_else(|| std::env::var_os("MOTOR_IDE_CONFIG").map(PathBuf::from))
            .or_else(config::default_path);
        let config = Config::load(config_path);
        let parent = config.projects_dir.clone().unwrap_or_else(default_parent);
        theme::set_code_size(config.code_size);
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx, config.light);
        let capture = std::env::var_os("MOTOR_SCREENSHOT").map(|p| Capture {
            path: PathBuf::from(p),
            frame: std::env::var("MOTOR_SCREENSHOT_FRAME")
                .ok()
                .and_then(|f| f.parse().ok())
                .unwrap_or(30),
            done: Arc::default(),
            requested: false,
        });
        let mut app = Self {
            config,
            motor_exe: options.motor_exe,
            api: Arc::new(Api::parse(&options.api_stub)),
            checker: options.syntax_checker,
            creator: options.create_project,
            templates: options.templates,
            examples: options.examples,
            ws: None,
            new_project: NewProject {
                name: String::new(),
                parent,
                template: 0,
            },
            welcome_status: Status::default(),
            leave: None,
            allow_close: false,
            capture,
            autorun: std::env::var_os("MOTOR_IDE_EJECUTAR").is_some(),
            show_shortcuts: false,
            frame: 0,
        };
        if let Some(root) = options.project {
            app.open_project(&cc.egui_ctx, root, options.open);
        }
        // `MOTOR_IDE_RENDIMIENTO`: abrir con el panel de rendimiento (para pruebas).
        if let Some(ws) = &mut app.ws
            && std::env::var_os("MOTOR_IDE_RENDIMIENTO").is_some()
        {
            ws.show_perf = true;
            ws.runner.set_profiling(true);
        }
        app
    }

    fn open_project(&mut self, ctx: &egui::Context, root: PathBuf, open: Option<String>) {
        let root = std::path::absolute(&root).unwrap_or(root);
        if !root.join("proyecto.json").is_file() {
            self.welcome_status.error(format!(
                "{} no es un proyecto del motor (falta proyecto.json)",
                root.display()
            ));
            return;
        }
        if let Some(ws) = &mut self.ws {
            ws.runner.stop();
        }
        let ws = Workspace::new(ctx, root, open, &self.motor_exe, &self.api, &self.checker);
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(if ws.files.title.is_empty() {
            "Py-Rust Engine".to_owned()
        } else {
            format!("{} — Py-Rust Engine", ws.files.title)
        }));
        self.config.add_recent(&ws.root);
        self.ws = Some(ws);
    }

    fn close_project(&mut self, ctx: &egui::Context) {
        if let Some(mut ws) = self.ws.take() {
            ws.runner.stop();
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Title("Py-Rust Engine".to_owned()));
    }

    fn create_project(&mut self, ctx: &egui::Context) {
        let name = self.new_project.name.trim().to_owned();
        let clean: String = name
            .chars()
            .filter(|c| !"<>:\"/\\|?*".contains(*c))
            .collect();
        if clean.trim().is_empty() {
            self.welcome_status.error("Escribe un nombre para el juego");
            return;
        }
        let Some(creator) = &self.creator else {
            self.welcome_status
                .error("Este IDE no puede crear proyectos");
            return;
        };
        let dir = self.new_project.parent.join(clean.trim());
        let template = self
            .templates
            .get(self.new_project.template)
            .map_or("basica", |t| t.id.as_str());
        match creator(&dir, template) {
            Ok(()) => {
                self.new_project.name.clear();
                // Las plantillas por tema traen una guía: abrirla primero.
                let guide = dir.join("GUIA.md").is_file().then(|| "GUIA.md".to_owned());
                self.open_project(ctx, dir, guide);
            }
            Err(e) => self.welcome_status.error(e),
        }
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let mut open = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::bg()))
            .show(ui, |ui| {
                // Fondo estudio de videojuegos: retícula de puntos + auras suaves + escuadras HUD.
                let bg_rect = ui.max_rect();
                let painter = ui.painter();
                let dot_color = theme::dim().gamma_multiply(0.18);
                let step = 28.0;
                let mut y = bg_rect.top() + 14.0;
                while y < bg_rect.bottom() {
                    let mut x = bg_rect.left() + 14.0;
                    while x < bg_rect.right() {
                        painter.circle_filled(egui::pos2(x, y), 1.1, dot_color);
                        x += step;
                    }
                    y += step;
                }
                // Auras radiales sutiles (cian arriba, violeta abajo) para profundidad visual.
                if !theme::is_light() {
                    let top_center = egui::pos2(bg_rect.center().x, bg_rect.top() + 90.0);
                    for (r, a) in [(260.0, 0.045), (160.0, 0.055), (80.0, 0.06)] {
                        painter.circle_filled(top_center, r, theme::accent().gamma_multiply(a));
                    }
                    let bot_right = egui::pos2(bg_rect.right() - 140.0, bg_rect.bottom() - 80.0);
                    for (r, a) in [(220.0, 0.04), (120.0, 0.05)] {
                        painter.circle_filled(bot_right, r, theme::violet().gamma_multiply(a));
                    }
                }
                icons::paint_hud_brackets(
                    painter,
                    bg_rect.shrink(16.0),
                    theme::accent().gamma_multiply(0.32),
                    22.0,
                    1.6,
                );

                ui.add_space((ui.available_height() * 0.08).min(64.0));
                ui.vertical_centered(|ui| {
                    let _ = icons::paint_logo(ui, 68.0);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let w = 310.0;
                        ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                        ui.label(
                            RichText::new("Py-Rust")
                                .size(34.0)
                                .strong()
                                .color(theme::amber()),
                        );
                        ui.label(
                            RichText::new("Engine")
                                .size(34.0)
                                .strong()
                                .color(theme::accent()),
                        );
                    });
                    ui.add_space(4.0);
                    theme::pill_frame().show(ui, |ui| {
                        ui.label(
                            RichText::new("MOTOR RUST 2D  ·  PYTHON EN VIVO  ·  DRAG & DROP")
                                .small()
                                .strong()
                                .color(theme::accent()),
                        );
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "Crea tu juego desde un lienzo limpio o parte de una guía interactiva.",
                        )
                        .color(theme::dim()),
                    );
                });
                ui.add_space(24.0);
                let width = ui.available_width().min(940.0);
                ui.horizontal_top(|ui| {
                    ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                    ui.allocate_ui(vec2(width, ui.available_height()), |ui| {
                        ui.columns(2, |cols| {
                            card(&mut cols[0], theme::accent(), |ui| {
                                ui.heading("Proyectos recientes");
                                ui.add_space(6.0);
                                let recent = self.config.existing_recent();
                                if recent.is_empty() {
                                    ui.label(
                                        RichText::new(
                                            "Aún no hay ninguno. Crea tu primer juego a la derecha.",
                                        )
                                        .color(theme::dim()),
                                    );
                                }
                                let height = if self.examples.is_empty() {
                                    340.0
                                } else {
                                    210.0
                                };
                                ScrollArea::vertical().max_height(height).show(ui, |ui| {
                                    for path in recent {
                                        let title = ProjectFiles::scan(&path).title;
                                        let title = if title.is_empty() {
                                            path.file_name().map_or_else(String::new, |n| {
                                                n.to_string_lossy().into_owned()
                                            })
                                        } else {
                                            title
                                        };
                                        if recent_entry(ui, &title, &path).clicked() {
                                            open = Some(path.clone());
                                        }
                                    }
                                });
                                if !self.examples.is_empty() {
                                    ui.add_space(10.0);
                                    ui.label(RichText::new("Ejemplos").strong());
                                    ui.add_space(4.0);
                                    for path in &self.examples {
                                        let title = ProjectFiles::scan(path).title;
                                        if recent_entry(ui, &title, path)
                                            .on_hover_text(
                                                "Un juego hecho con Motor para estudiarlo y cambiarlo",
                                            )
                                            .clicked()
                                        {
                                            open = Some(path.clone());
                                        }
                                    }
                                }
                                ui.add_space(8.0);
                                if icons::button(
                                    ui,
                                    Icon::FolderOpen,
                                    "Abrir carpeta…",
                                    ButtonStyle::Normal,
                                )
                                .on_hover_text("Abre un proyecto (una carpeta con proyecto.json)")
                                .clicked()
                                    && let Some(dir) = rfd::FileDialog::new()
                                        .set_title("Abrir proyecto")
                                        .pick_folder()
                                {
                                    open = Some(dir);
                                }
                            });
                            card(&mut cols[1], theme::ok(), |ui| {
                                ui.heading("Nuevo juego");
                                ui.add_space(6.0);
                                ui.label("Nombre:");
                                let r = ui.add(
                                    egui::TextEdit::singleline(&mut self.new_project.name)
                                        .hint_text("Mi aventura")
                                        .desired_width(f32::INFINITY),
                                );
                                let enter =
                                    r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                ui.add_space(4.0);
                                ui.label("Se guardará en:");
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(short_path(&self.new_project.parent))
                                            .small()
                                            .color(theme::dim()),
                                    );
                                    if ui.small_button("Cambiar…").clicked()
                                        && let Some(dir) = rfd::FileDialog::new()
                                            .set_title("Carpeta para el proyecto nuevo")
                                            .set_directory(&self.new_project.parent)
                                            .pick_folder()
                                    {
                                        self.new_project.parent = dir.clone();
                                        self.config.projects_dir = Some(dir);
                                        self.config.save();
                                    }
                                });
                                ui.add_space(8.0);
                                if self.templates.is_empty() {
                                    ui.label(
                                        RichText::new(
                                            "Proyecto limpio listo para colocar objetos y programar en Python.",
                                        )
                                        .small()
                                        .color(theme::dim()),
                                    );
                                } else {
                                    let current =
                                        self.new_project.template.min(self.templates.len() - 1);
                                    ui.horizontal(|ui| {
                                        let label = ui.label("Inicio:");
                                        egui::ComboBox::from_id_salt("plantilla")
                                            .selected_text(self.templates[current].title.as_str())
                                            .width(210.0)
                                            .show_ui(ui, |ui| {
                                                for (i, t) in self.templates.iter().enumerate() {
                                                    ui.selectable_value(
                                                        &mut self.new_project.template,
                                                        i,
                                                        t.title.as_str(),
                                                    )
                                                    .on_hover_text(t.summary.as_str());
                                                }
                                            })
                                            .response
                                            .labelled_by(label.id);
                                    });
                                    let chosen = &self.templates[current];
                                    let summary = &chosen.summary;
                                    let extra = if chosen.id == "vacio" || chosen.id == "basica" {
                                        ""
                                    } else {
                                        " Trae una GUIA.md con explicaciones y retos."
                                    };
                                    ui.label(
                                        RichText::new(format!("{summary}{extra}"))
                                            .small()
                                            .color(theme::dim()),
                                    );
                                }
                                ui.add_space(10.0);
                                if icons::play_button(ui, Icon::Plus, "Crear proyecto", theme::ok())
                                    .clicked()
                                    || enter
                                {
                                    self.create_project(&ctx);
                                }
                            });
                        });
                    });
                });
                ui.add_space(12.0);
                ui.vertical_centered(|ui| {
                    match self.welcome_status.current() {
                        Some((text, true)) => {
                            ui.label(RichText::new(text).color(theme::error()));
                        }
                        Some((text, false)) => {
                            ui.label(RichText::new(text).color(theme::ok()));
                        }
                        None => {}
                    }
                    ui.add_space(6.0);
                    theme_toggle(ui, &mut self.config);
                });
            });
        if let Some(dir) = open {
            self.open_project(&ctx, dir, None);
        }
    }

    /// Pide cerrar (o volver a la bienvenida) y pregunta si hay cambios.
    fn leave(&mut self, ctx: &egui::Context, what: Leave) {
        let dirty = self.ws.as_ref().map_or(0, |w| w.dirty_files().len());
        if dirty == 0 {
            self.do_leave(ctx, what);
        } else {
            self.leave = Some(what);
        }
    }

    fn do_leave(&mut self, ctx: &egui::Context, what: Leave) {
        self.leave = None;
        match what {
            Leave::Home => self.close_project(ctx),
            Leave::Quit => {
                self.allow_close = true;
                if let Some(ws) = &mut self.ws {
                    ws.runner.stop();
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn leave_dialog(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.leave(ctx, Leave::Quit);
        }
        let (Some(what), Some(ws)) = (self.leave, &mut self.ws) else {
            return;
        };
        let dirty = ws.dirty_files();
        let mut choice = None;
        egui::Modal::new(Id::unique("salir")).show(ctx, |ui| {
            ui.heading("Hay cambios sin guardar");
            for f in &dirty {
                ui.label(format!("• {f}"));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if icons::button(ui, Icon::Save, "Guardar", ButtonStyle::Primary(theme::ok()))
                    .clicked()
                {
                    choice = Some(1);
                }
                if ui.button("No guardar").clicked() {
                    choice = Some(2);
                }
                if ui.button("Cancelar").clicked() {
                    choice = Some(0);
                }
            });
        });
        match choice {
            Some(1) => match ws.save_all() {
                Ok(_) => self.do_leave(ctx, what),
                Err(e) => {
                    ws.status.error(e);
                    self.leave = None;
                }
            },
            Some(2) => self.do_leave(ctx, what),
            Some(_) => self.leave = None,
            None => {}
        }
    }

    fn capture(&mut self, ctx: &egui::Context) {
        let Some(cap) = &mut self.capture else {
            return;
        };
        ctx.request_repaint();
        if cap.done.load(Ordering::Relaxed) {
            self.capture = None;
            self.do_leave(ctx, Leave::Quit);
            return;
        }
        if !cap.requested && self.frame >= cap.frame {
            cap.requested = true;
            let path = cap.path.clone();
            let done = cap.done.clone();
            let repaint = ctx.clone();
            ctx.request_screenshot(move |image| {
                let [w, h] = image.resolution();
                let raw: Vec<u8> = image.pixels().iter().flat_map(|c| c.to_array()).collect();
                if let Some(img) = image::RgbaImage::from_raw(w as u32, h as u32, raw) {
                    match img.save(&path) {
                        Ok(()) => log::info!("captura guardada en {}", path.display()),
                        Err(e) => log::error!("no se pudo guardar la captura: {e}"),
                    }
                }
                done.store(true, Ordering::Relaxed);
                repaint.request_repaint();
            });
        }
    }

    fn tour(&mut self, ctx: &egui::Context) {
        if self.config.tour_done || self.ws.is_none() {
            return;
        }
        let mut done = false;
        egui::Modal::new(Id::unique("guia")).show(ctx, |ui| {
            ui.set_max_width(520.0);
            ui.heading("Primeros pasos");
            ui.add_space(6.0);
            let tips: [(Icon, &str, &str); 5] = [
                (Icon::Folder, "Proyecto (izquierda)", "Tus archivos del juego. Arrastra prefabs o imágenes directo al mapa, o scripts/sonidos al código. También puedes soltar archivos desde tu computadora."),
                (Icon::Map, "Mapas · Arrastra y suelta", "Pinta terrenos o arrastra prefabs desde la Paleta al lienzo. Haz doble clic en cualquier objeto para abrir o crear su script Python."),
                (Icon::Code, "Código + Recetas", "Escribe en Python con autocompletado (Ctrl+Espacio), correcciones en 1 clic y la biblioteca de Recetas listas para insertar."),
                (Icon::Sprite, "Sprites y Sonido 8-bit", "Dibuja personajes pixel a pixel (con simetría y cuadros de animación) y genera efectos retro desde el Estudio 8-bit."),
                (Icon::Play, "Ejecutar (F5) y En vivo", "Guarda todo, revisa errores y lanza el juego. Usa «En vivo» para ver variables Python en tiempo real y «Hitboxes» (F2) para ver colisiones."),
            ];
            for (icon, title, text) in tips {
                ui.horizontal_top(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(26.0, 26.0), egui::Sense::hover());
                    icons::paint(ui.painter(), rect.shrink(3.0), icon, theme::accent());
                    ui.vertical(|ui| {
                        ui.label(RichText::new(title).strong());
                        ui.label(RichText::new(text).color(theme::dim()));
                    });
                });
                ui.add_space(4.0);
            }
            ui.add_space(4.0);
            if icons::button(ui, Icon::Check, "Entendido", ButtonStyle::Primary(theme::accent())).clicked() {
                done = true;
            }
        });
        if done {
            self.config.tour_done = true;
            self.config.save();
        }
    }
}

/// Marco de tarjeta HUD elevada para la bienvenida.
fn card(ui: &mut egui::Ui, accent: Color32, add: impl FnOnce(&mut egui::Ui)) {
    let r = egui::Frame::new()
        .fill(theme::panel())
        .stroke(egui::Stroke::new(1.0, theme::border()))
        .corner_radius(12.0)
        .inner_margin(egui::Margin::same(20))
        .show(ui, |ui| {
            ui.set_min_height(310.0);
            ui.set_width(ui.available_width());
            add(ui);
        });
    // Línea luminosa superior estilo consola de videojuego.
    let top = r.response.rect;
    ui.painter().hline(
        (top.left() + 18.0)..=(top.right() - 18.0),
        top.top() + 1.0,
        egui::Stroke::new(2.0, accent.gamma_multiply(0.8)),
    );
}

fn recent_entry(ui: &mut egui::Ui, title: &str, path: &Path) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, 44.0), egui::Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    if response.hovered() {
        ui.painter()
            .rect_filled(rect, 6.0, ui.visuals().widgets.hovered.weak_bg_fill);
    }
    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(rect.left() + 20.0, rect.center().y),
        vec2(20.0, 20.0),
    );
    icons::paint(ui.painter(), icon_rect, Icon::Folder, theme::accent());
    ui.painter().text(
        egui::pos2(rect.left() + 40.0, rect.top() + 5.0),
        Align2::LEFT_TOP,
        title,
        egui::FontId::proportional(15.0),
        theme::text(),
    );
    // Rutas largas: se ve el final (lo que distingue un proyecto de otro).
    let full_path = short_path(path);
    let max = ((width - 50.0) / 6.2).max(10.0) as usize;
    let count = full_path.chars().count();
    let shown = if count > max {
        let tail: String = full_path.chars().skip(count - max + 1).collect();
        format!("…{tail}")
    } else {
        full_path
    };
    ui.painter().text(
        egui::pos2(rect.left() + 40.0, rect.bottom() - 5.0),
        Align2::LEFT_BOTTOM,
        shown,
        egui::FontId::proportional(11.5),
        theme::dim(),
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn theme_toggle(ui: &mut egui::Ui, config: &mut Config) {
    let (icon, tip) = if config.light {
        (Icon::Moon, "Cambiar al tema oscuro")
    } else {
        (Icon::Sun, "Cambiar al tema claro")
    };
    if icons::button(ui, icon, "", ButtonStyle::Flat)
        .on_hover_text(tip)
        .clicked()
    {
        config.light = !config.light;
        theme::apply(ui.ctx(), config.light);
        config.save();
    }
}

impl Workspace {
    fn new(
        ctx: &egui::Context,
        root: PathBuf,
        open: Option<String>,
        motor_exe: &Path,
        api: &Arc<Api>,
        checker: &Option<SyntaxChecker>,
    ) -> Self {
        let files = ProjectFiles::scan(&root);
        let mut runner = GameRunner::new(motor_exe.to_path_buf());
        let repaint = ctx.clone();
        runner.set_repaint(move || repaint.request_repaint());
        runner.system(format!(
            "Proyecto «{}» abierto. F5 revisa y ejecuta el juego; al guardar, el juego en marcha se actualiza.",
            if files.title.is_empty() { "sin título" } else { &files.title }
        ));
        let mut missions = MissionPanel::default();
        missions.load(&root);
        let auto_missions = missions.has_guide();
        missions.open = auto_missions;
        let mut ws = Self {
            nodes: tree::scan(&root),
            tree: ProjectTree::default(),
            root,
            files,
            tab: Tab::Code,
            split_view: false,
            code: CodeTab::new(api.clone(), checker.clone()),
            sprites: SpriteTab::default(),
            maps: MapTab::default(),
            runner,
            status: Status::default(),
            seen_lines: 0,
            show_perf: false,
            show_live: false,
            live_filter: String::new(),
            missions,
            audio: AudioStudio::default(),
            settings: ProjectSettings::default(),
            bottom_tab: BottomTab::Console,
            bottom_open: true,
            unread_errors: 0,
            last_tick: Instant::now(),
            dialog: None,
            agent: AgentWatch::default(),
            exporting: None,
        };
        ws.agent.poll(&ws.root);
        // Abrir siempre la escena inicial en segundo plano (útil para vista dividida).
        let start_scene = Some(ws.files.start_scene.clone())
            .filter(|s| ws.files.scenes.contains(s))
            .or_else(|| ws.files.scenes.first().cloned());
        let has_scene = start_scene.is_some();
        if let Some(scene) = start_scene {
            let _ = ws.maps.open(&ws.root, &scene);
        }
        match open {
            Some(rel) => ws.open_file(&rel),
            None => {
                if let Some(first) = ws.files.scripts.first().cloned() {
                    let _ = ws.code.open(&ws.root, &first);
                }
                if let Some(first) = ws.files.images.first().cloned() {
                    let _ = ws.sprites.open(&ws.root, &first);
                }
                if has_scene {
                    ws.tab = Tab::Maps;
                }
            }
        }
        ws
    }

    /// Abre un archivo del proyecto en la pestaña que le corresponde.
    fn open_file(&mut self, rel: &str) {
        let rel = rel.replace('\\', "/");
        let lower = rel.to_lowercase();
        let result = if lower.ends_with(".png") {
            self.tab = Tab::Sprites;
            self.sprites.open(&self.root, &rel)
        } else if lower.starts_with("escenas/") && lower.ends_with(".json") {
            self.tab = Tab::Maps;
            self.maps.open(&self.root, &rel)
        } else if [".py", ".json", ".txt", ".md", ".pyi", ".csv"]
            .iter()
            .any(|e| lower.ends_with(e))
        {
            if !self.split_view {
                self.tab = Tab::Code;
            }
            self.code.open(&self.root, &rel)
        } else if lower.ends_with(".wav") || lower.ends_with(".ogg") {
            self.bottom_open = true;
            self.bottom_tab = BottomTab::Audio;
            match self.audio.preview_file(&self.root, &rel) {
                Ok(msg) => {
                    self.status.ok(msg);
                    Ok(())
                }
                Err(e) => Err(e),
            }
        } else {
            Err(format!("el IDE no sabe abrir {rel}"))
        };
        if let Err(e) = result {
            self.status.error(e);
        }
    }

    fn dirty_files(&self) -> Vec<String> {
        let mut all = self.code.dirty_files();
        all.extend(self.sprites.dirty_files());
        all.extend(self.maps.dirty_files());
        all
    }

    fn save_all(&mut self) -> Result<usize, String> {
        let code = self.code.save_all(&self.root)?;
        let images = self.sprites.save_all(&self.root)?;
        let scenes = self.maps.save_all(&self.root)?;
        if !images.is_empty() {
            // El mapa usa las imágenes guardadas.
            self.maps.reload_changed(&self.root);
        }
        Ok(code + images.len() + scenes)
    }

    /// Guarda todos los archivos modificados (o el actual) con aviso de recarga en vivo.
    fn save_current(&mut self) {
        let running = self.runner.is_running();
        let dirty = self.dirty_files();
        if dirty.len() > 1 {
            match self.save_all() {
                Ok(n) => {
                    if running {
                        self.status
                            .live(format!("Guardados {n} archivo(s) · Actualizado en vivo"));
                    } else {
                        self.status.ok(format!("Guardados {n} archivo(s)"));
                    }
                }
                Err(e) => self.status.error(e),
            }
            self.refresh();
            return;
        }
        let result = match self.tab {
            Tab::Code => self.code.save_current(&self.root),
            Tab::Sprites => {
                let r = self.sprites.save_current(&self.root);
                self.maps.reload_changed(&self.root);
                r
            }
            Tab::Maps => self.maps.save_current(&self.root),
        };
        match result {
            Ok(msg) => {
                if running {
                    self.status.live(format!("{msg} · Actualizado en vivo"));
                } else {
                    self.status.ok(msg);
                }
            }
            Err(e) => self.status.error(e),
        }
        self.refresh();
    }

    /// Crea un script contextual desde un objeto del mapa o prefab y devuelve `(rel, spec)`.
    fn create_contextual_script(
        &mut self,
        stem: &str,
        kind: ScriptTemplateKind,
    ) -> Result<(String, String), String> {
        let mut base = if valid_name(stem) {
            stem.to_owned()
        } else {
            "objeto".to_owned()
        };
        if full(&self.root, &format!("scripts/{base}.py")).exists() {
            for n in 2..=99 {
                let cand = format!("{base}_{n}");
                if !full(&self.root, &format!("scripts/{cand}.py")).exists() {
                    base = cand;
                    break;
                }
            }
        }
        let rel = format!("scripts/{base}.py");
        let path = full(&self.root, &rel);
        let (cls, src) = inspector::generate_script_source(&base, kind);
        std::fs::create_dir_all(path.parent().unwrap_or(&self.root)).map_err(|e| e.to_string())?;
        std::fs::write(&path, src).map_err(|e| format!("no se pudo crear {rel}: {e}"))?;
        let spec = format!("{base}.{cls}");
        self.refresh();
        Ok((rel, spec))
    }

    /// Procesa las solicitudes que conectan Mapas ↔ Código ↔ Sprites.
    fn handle_cross_tab_requests(&mut self) {
        if let Some(req) = self.maps.script_request.take() {
            match req {
                MapScriptRequest::Open(rel) => {
                    if !self.split_view {
                        self.tab = Tab::Code;
                    }
                    if let Err(e) = self.code.open(&self.root, &rel) {
                        self.status.error(e);
                    }
                }
                MapScriptRequest::CreateForEntity {
                    scene_rel,
                    entity_index,
                    stem,
                    template_kind,
                } => match self.create_contextual_script(&stem, template_kind) {
                    Ok((rel, spec)) => {
                        self.maps
                            .attach_script_to_entity(&scene_rel, entity_index, &spec);
                        if !self.split_view {
                            self.tab = Tab::Code;
                        }
                        let _ = self.code.open(&self.root, &rel);
                        self.status.live(format!(
                            "Creado {rel} y conectado al objeto como «{spec}»"
                        ));
                    }
                    Err(e) => self.status.error(e),
                },
            }
        }
        if self.maps.refresh_needed {
            self.maps.refresh_needed = false;
            self.refresh();
        }
        if self.maps.new_prefab_request {
            self.maps.new_prefab_request = false;
            self.dialog = Some(Dialog::NewPrefab {
                name: String::new(),
            });
        }
        if let Some((prefab_rel, stem, kind)) = self.code.create_script_for_prefab.take() {
            match self.create_contextual_script(&stem, kind) {
                Ok((rel, spec)) => {
                    self.code.attach_script_to_prefab(&prefab_rel, &spec);
                    let _ = self.code.open(&self.root, &rel);
                    self.status
                        .live(format!("Creado {rel} y conectado al prefab ({spec})"));
                }
                Err(e) => self.status.error(e),
            }
        }
        if let Some((img_rel, frame)) = self.sprites.create_prefab_request.take() {
            let _ = self.sprites.save_current(&self.root);
            let stem = Path::new(&img_rel)
                .file_stem()
                .map_or_else(|| "objeto".to_owned(), |s| s.to_string_lossy().into_owned());
            let clean: String = stem
                .to_lowercase()
                .chars()
                .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' })
                .collect();
            let mut name = if valid_name(&clean) {
                clean
            } else {
                "objeto".to_owned()
            };
            if full(&self.root, &format!("prefabs/{name}.json")).exists() {
                for n in 2..=99 {
                    let cand = format!("{name}_{n}");
                    if !full(&self.root, &format!("prefabs/{cand}.json")).exists() {
                        name = cand;
                        break;
                    }
                }
            }
            let rel = format!("prefabs/{name}.json");
            let mut sprite = serde_json::json!({ "imagen": img_rel });
            if let Some(f) = frame {
                sprite["cuadro"] = serde_json::json!(f);
            }
            let size = frame.unwrap_or([16, 16]);
            let val = serde_json::json!({
                "componentes": {
                    "sprite": sprite,
                    "colisionador": { "forma": "caja", "tamano": size },
                    "etiquetas": [name],
                }
            });
            let path = full(&self.root, &rel);
            let res = std::fs::create_dir_all(path.parent().unwrap_or(&self.root))
                .and_then(|()| std::fs::write(&path, json_fmt::to_pretty(&val)));
            match res {
                Ok(()) => {
                    self.refresh();
                    self.maps.reload_changed(&self.root);
                    self.tab = Tab::Maps;
                    self.status.live(format!(
                        "Prefab «{name}» listo · arrástralo desde la Paleta de Objetos al mapa"
                    ));
                }
                Err(e) => self.status.error(format!("no se pudo crear {rel}: {e}")),
            }
        }
        if let Some((img_rel, frame)) = self.sprites.place_in_scene_request.take() {
            let _ = self.sprites.save_current(&self.root);
            let stem = Path::new(&img_rel)
                .file_stem()
                .map_or_else(|| "objeto".to_owned(), |s| s.to_string_lossy().into_owned());
            let clean: String = stem
                .to_lowercase()
                .chars()
                .map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' })
                .collect();
            let name = if valid_name(&clean) {
                clean
            } else {
                "objeto".to_owned()
            };
            let rel = format!("prefabs/{name}.json");
            let path = full(&self.root, &rel);
            let write_res = if path.exists() {
                // Actualiza solo el sprite del prefab existente si ya existía con este nombre.
                std::fs::read_to_string(&path)
                    .ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .map_or_else(
                        || {
                            let mut sprite = serde_json::json!({ "imagen": img_rel });
                            if let Some(f) = frame {
                                sprite["cuadro"] = serde_json::json!(f);
                            }
                            let size = frame.unwrap_or([16, 16]);
                            let val = serde_json::json!({
                                "componentes": {
                                    "sprite": sprite,
                                    "colisionador": { "forma": "caja", "tamano": size },
                                    "etiquetas": [name],
                                }
                            });
                            std::fs::write(&path, json_fmt::to_pretty(&val))
                        },
                        |mut val| {
                            if let Some(obj) = val.as_object_mut() {
                                let comps = obj
                                    .entry("componentes")
                                    .or_insert_with(|| serde_json::json!({}));
                                if let Some(cmap) = comps.as_object_mut() {
                                    let sp = cmap
                                        .entry("sprite")
                                        .or_insert_with(|| serde_json::json!({}));
                                    if let Some(smap) = sp.as_object_mut() {
                                        inspector::set_sprite_image(smap, Some(&img_rel));
                                        if let Some(f) = frame {
                                            smap.insert("cuadro".into(), serde_json::json!(f));
                                        }
                                    }
                                }
                            }
                            std::fs::write(&path, json_fmt::to_pretty(&val))
                        },
                    )
            } else {
                let mut sprite = serde_json::json!({ "imagen": img_rel });
                if let Some(f) = frame {
                    sprite["cuadro"] = serde_json::json!(f);
                }
                let size = frame.unwrap_or([16, 16]);
                let val = serde_json::json!({
                    "componentes": {
                        "sprite": sprite,
                        "colisionador": { "forma": "caja", "tamano": size },
                        "etiquetas": [name],
                    }
                });
                std::fs::create_dir_all(path.parent().unwrap_or(&self.root))
                    .and_then(|()| std::fs::write(&path, json_fmt::to_pretty(&val)))
            };
            match write_res {
                Ok(()) => {
                    self.refresh();
                    self.maps.reload_changed(&self.root);
                    if self.maps.current().is_none() && !self.files.start_scene.is_empty() {
                        let start = self.files.start_scene.clone();
                        let _ = self.maps.open(&self.root, &start);
                    }
                    self.tab = Tab::Maps;
                    if !self
                        .maps
                        .place_prefab_at_center(&self.root, &name, &mut self.status)
                    {
                        self.status.live(format!(
                            "Prefab «{name}» listo · abre una escena para colocarlo"
                        ));
                    }
                }
                Err(e) => self.status.error(format!("no se pudo crear {rel}: {e}")),
            }
        }
    }

    /// Guarda todo, revisa el proyecto y, si no hay errores, lanza el juego.
    fn run(&mut self, scene: Option<String>, api: &Api, checker: Option<&SyntaxChecker>) {
        if !self.save_and_check(api, checker, "ejecutar", "No se ejecutó") {
            return;
        }
        if let Err(e) = self.runner.start(&self.root, scene.as_deref()) {
            self.status.error(e);
        }
    }

    /// Carpeta donde se exporta el juego (al lado del proyecto).
    fn export_folder(&self) -> PathBuf {
        let name = self
            .root
            .file_name()
            .map_or_else(|| "juego".to_owned(), |n| n.to_string_lossy().into_owned());
        self.root.with_file_name(format!("{name}-exportado"))
    }

    /// Guarda, revisa y lanza `motor export` (la salida va a la consola).
    fn export(&mut self, zip: bool, api: &Api, checker: Option<&SyntaxChecker>) {
        if !self.save_and_check(api, checker, "exportar", "No se exportó") {
            return;
        }
        let folder = self.export_folder();
        let zip_path = zip.then(|| {
            folder.with_file_name(format!(
                "{}.zip",
                folder.file_name().unwrap_or_default().to_string_lossy()
            ))
        });
        let mut args: Vec<std::ffi::OsString> = vec![
            "export".into(),
            self.root.clone().into(),
            "--destino".into(),
            folder.clone().into(),
        ];
        if zip {
            args.push("--zip".into());
        }
        self.runner.system("▶ Exportando el juego…".to_owned());
        match self.runner.start_task(&args) {
            Ok(()) => {
                self.exporting = Some((folder, zip_path));
                self.status
                    .ok("Exportando… (tarda unos segundos)".to_owned());
            }
            Err(e) => self.status.error(e),
        }
    }

    /// Guarda todo y revisa el proyecto: `false` si hay errores (quedan en la
    /// consola y el editor va al primero).
    fn save_and_check(
        &mut self,
        api: &Api,
        checker: Option<&SyntaxChecker>,
        verb: &str,
        refused: &str,
    ) -> bool {
        match self.save_all() {
            Ok(0) => {}
            Ok(n) => self
                .status
                .ok(format!("Guardados {n} archivo(s) antes de {verb}")),
            Err(e) => {
                self.status.error(e);
                return false;
            }
        }
        self.refresh();
        let problems = check::check_project(&self.root, &self.files, checker, api);
        let errors = problems
            .iter()
            .filter(|p| p.severity == Severity::Error)
            .count();
        if !problems.is_empty() {
            let warnings = problems.len() - errors;
            self.runner.system(format!(
                "Revisión antes de ejecutar: {errors} error(es), {warnings} aviso(s)"
            ));
            for p in &problems {
                let (icon, kind) = match p.severity {
                    Severity::Error => ("✖", LineKind::Error),
                    Severity::Warning => ("⚠", LineKind::Warning),
                };
                self.runner.push(ConsoleLine {
                    text: format!("  {icon} {}, línea {}: {}", p.rel, p.line, p.message),
                    kind,
                    location: Some((p.rel.clone(), p.line)),
                    from_check: true,
                });
            }
            self.seen_lines = self.runner.line_count();
        }
        if errors > 0 {
            if let Some(first) = problems.iter().find(|p| p.severity == Severity::Error) {
                self.tab = Tab::Code;
                let _ = self.code.goto(&self.root, &first.rel, first.line);
            }
            self.status.error(format!(
                "{refused}: hay {errors} error(es). Están en la consola; haz clic en cada uno para ir allí"
            ));
            return false;
        }
        true
    }

    fn refresh(&mut self) {
        self.files = ProjectFiles::scan(&self.root);
        self.nodes = tree::scan(&self.root);
    }

    /// Tareas periódicas: releer la carpeta y lo que cambió fuera del IDE.
    fn tick(&mut self) {
        self.runner.poll();
        if let Some(ok) = self.runner.finish_task()
            && let Some((folder, zip)) = self.exporting.take()
        {
            if ok {
                self.runner
                    .system(format!("■ Juego exportado en {}", folder.display()));
                self.status.ok("Juego exportado".to_owned());
                self.dialog = Some(Dialog::Exported { folder, zip });
            } else {
                self.status
                    .error("No se pudo exportar: la consola explica por qué".to_owned());
            }
        }
        if self.last_tick.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_tick = Instant::now();
        self.refresh();
        let dirty = self.dirty_files();
        for change in self.agent.poll(&self.root) {
            self.runner.system(format!(
                "Agente: {} ({}). Para deshacerlo: «Cambios del agente», abajo a la derecha",
                change.summary, change.file
            ));
            if dirty.contains(&change.file) {
                self.status.error(format!(
                    "El agente cambió {}, pero tú tienes cambios sin guardar ahí: si guardas, sustituyes los suyos",
                    change.file
                ));
            } else {
                self.status.ok(format!(
                    "El agente cambió {}: {}",
                    change.file, change.summary
                ));
            }
        }
        self.code.reload_changed(&self.root);
        self.sprites.reload_changed(&self.root);
        self.maps.reload_changed(&self.root);
    }

    /// Mira las líneas nuevas de la consola en busca de errores del juego.
    fn watch_console(&mut self) {
        let count = self.runner.line_count();
        if count == self.seen_lines {
            return;
        }
        let lines = self.runner.lines();
        for line in lines.iter().skip(self.seen_lines.min(lines.len())) {
            if line.kind == LineKind::Error {
                if !self.bottom_open || self.bottom_tab != BottomTab::Console {
                    self.unread_errors = self.unread_errors.saturating_add(1);
                }
                if !line.from_check
                    && let Some((path, number)) = &line.location
                {
                    let rel = self.project_path(path);
                    self.code.mark_error(&rel, *number);
                    self.status.error(format!(
                        "Error en {rel}, línea {number}: haz clic en la consola para ir allí"
                    ));
                }
            }
        }
        self.seen_lines = count;
    }

    /// Ruta relativa al proyecto (si era absoluta y está dentro).
    fn project_path(&self, path: &str) -> String {
        let p = Path::new(path);
        if p.is_absolute() {
            project::relative(&self.root, p).unwrap_or_else(|| path.to_owned())
        } else {
            path.to_owned()
        }
    }

    fn current_rel(&self) -> Option<&str> {
        match self.tab {
            Tab::Code => self.code.current(),
            Tab::Sprites => self.sprites.current(),
            Tab::Maps => self.maps.current(),
        }
    }

    fn tree_panel(&mut self, ui: &mut egui::Ui) {
        let mut action = None;
        egui::Panel::left("proyecto")
            .frame(theme::hud_deck_frame())
            .resizable(true)
            .default_size(240.0)
            .size_range(170.0..=420.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    icons::show(ui, Icon::Folder, theme::accent());
                    ui.label(
                        RichText::new("PROYECTO")
                            .small()
                            .strong()
                            .color(theme::text()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.menu_button(
                            RichText::new("+ Nuevo").small().strong().color(theme::accent()),
                            |ui| {
                                for (label, dir) in [
                                    ("Prefab (Objeto)", "prefabs"),
                                    ("Script Python", "scripts"),
                                    ("Sprite / Imagen", "imagenes"),
                                    ("Escena", "escenas"),
                                ] {
                                    if ui.button(label).clicked() {
                                        action = Some(TreeAction::New(dir.to_owned()));
                                        ui.close();
                                    }
                                }
                                ui.separator();
                                if ui.button("Sonido 8-bit…").clicked() {
                                    self.audio.open_synth();
                                    ui.close();
                                }
                            },
                        );
                    });
                });
                ui.separator();
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let dirty = self.dirty_files();
                        let selected = self.current_rel().map(str::to_owned);
                        if let Some(a) = self.tree.ui(
                            ui,
                            &self.root,
                            &self.nodes,
                            selected.as_deref(),
                            &dirty,
                            &self.files.start_scene,
                        ) {
                            action = Some(a);
                        }
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Arrastra aquí imágenes o sonidos para añadirlos.")
                                .small()
                                .color(theme::dim()),
                        );
                    });
            });
        if let Some(action) = action {
            self.tree_action(action);
        }
    }

    fn tree_action(&mut self, action: TreeAction) {
        match action {
            TreeAction::Open(rel) => self.open_file(&rel),
            TreeAction::New(dir) => match dir.split('/').next().unwrap_or("") {
                "scripts" => {
                    self.tab = Tab::Code;
                    self.code.ask_new_script();
                }
                "imagenes" => {
                    self.tab = Tab::Sprites;
                    self.sprites.ask_new_image();
                }
                "escenas" => {
                    self.tab = Tab::Maps;
                    self.maps.ask_new_scene(&self.files);
                }
                "prefabs" => {
                    self.dialog = Some(Dialog::NewPrefab {
                        name: String::new(),
                    });
                }
                _ => {}
            },
            TreeAction::Rename(rel) => {
                let name = Path::new(&rel)
                    .file_stem()
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
                self.dialog = Some(Dialog::Rename { rel, name });
            }
            TreeAction::Delete(rel) => {
                let refs = tree::find_references(&self.root, &rel);
                let unlink = !refs.is_empty();
                self.dialog = Some(Dialog::Delete { rel, refs, unlink });
            }
            TreeAction::SetStartScene(rel) => {
                let result = set_start_scene(&self.root, &rel);
                self.status.report(result);
                self.refresh();
            }
            TreeAction::RunScene(rel) => self.maps.run_request = Some(rel),
        }
    }

    fn rename(&mut self, rel: &str, name: &str) -> Result<String, String> {
        let name = name.trim();
        if !valid_name(name) {
            return Err("usa solo letras, números y _ (sin espacios)".to_owned());
        }
        if self.dirty_files().iter().any(|d| d == rel) {
            return Err(format!("guarda {rel} antes de renombrarlo"));
        }
        let ext = Path::new(rel)
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let to = match rel.rsplit_once('/') {
            Some((dir, _)) => format!("{dir}/{name}{ext}"),
            None => format!("{name}{ext}"),
        };
        if to == rel {
            return Ok("Sin cambios".to_owned());
        }
        if full(&self.root, &to).exists() {
            return Err(format!("{to} ya existe"));
        }
        std::fs::rename(full(&self.root, rel), full(&self.root, &to))
            .map_err(|e| format!("no se pudo renombrar: {e}"))?;
        let changed = tree::update_references(&self.root, rel, &to);
        self.code.renamed(rel, &to);
        self.sprites.renamed(rel, &to);
        self.maps.renamed(rel, &to);
        self.refresh();
        Ok(if changed > 0 {
            format!("{rel} → {to} (actualizado en {changed} archivo(s) que lo usaban)")
        } else {
            format!("{rel} → {to}")
        })
    }

    fn create_prefab(&mut self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if !valid_name(name) {
            return Err("usa solo letras, números y _ para el nombre".to_owned());
        }
        let rel = format!("prefabs/{name}.json");
        let path = full(&self.root, &rel);
        if path.exists() {
            return Err(format!("{rel} ya existe"));
        }
        let text = "{\n  \"componentes\": {\n    \"sprite\": { \"color\": \"#5cc15a\", \"tamano\": [16, 16] },\n    \"colisionador\": { \"forma\": \"caja\", \"tamano\": [16, 16] }\n  }\n}\n";
        std::fs::create_dir_all(path.parent().unwrap_or(&self.root)).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
        self.refresh();
        self.open_file(&rel);
        Ok(format!(
            "Creado {rel}. Ponlo en un mapa desde la leyenda o crea uno con Scene.spawn(\"{name}\", (x, y))"
        ))
    }

    fn dialogs(&mut self, ctx: &egui::Context, api: &Api, checker: Option<&SyntaxChecker>) {
        let export_dest = self.export_folder();
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let mut ok = false;
        let mut alt = false;
        let mut cancel = false;
        let modal = egui::Modal::new(Id::unique("dialogo_proyecto")).show(ctx, |ui| {
            ui.set_min_width(340.0);
            match dialog {
                Dialog::Rename { rel, name } => {
                    ui.heading("Renombrar");
                    ui.label(RichText::new(rel.as_str()).color(theme::dim()));
                    let r = ui.text_edit_singleline(name);
                    r.request_focus();
                    ok = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.label(
                        RichText::new("Las escenas, prefabs y scripts que lo usan se actualizan solos.")
                            .small()
                            .color(theme::dim()),
                    );
                }
                Dialog::Delete { rel, refs, unlink } => {
                    ui.heading("Mover a la papelera");
                    ui.label(format!("¿Quitar {rel} del proyecto?"));
                    if !refs.is_empty() {
                        ui.add_space(4.0);
                        egui::Frame::new()
                            .fill(theme::warning().gamma_multiply(0.12))
                            .stroke(egui::Stroke::new(1.0, theme::warning().gamma_multiply(0.55)))
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::same(8))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "⚠ Este archivo se usa en {} archivo(s):",
                                        refs.len()
                                    ))
                                    .small()
                                    .strong()
                                    .color(theme::warning()),
                                );
                                for r in refs.iter().take(6) {
                                    ui.label(RichText::new(format!("• {r}")).small().monospace());
                                }
                                if refs.len() > 6 {
                                    ui.label(
                                        RichText::new(format!("… y {} más", refs.len() - 6))
                                            .small()
                                            .color(theme::dim()),
                                    );
                                }
                            });
                        ui.add_space(4.0);
                        ui.checkbox(
                            unlink,
                            "Desvincular referencias automáticamente en escenas y prefabs",
                        );
                    }
                    ui.label(
                        RichText::new("Se mueve a la carpeta .papelera del proyecto; de ahí lo puedes recuperar.")
                            .small()
                            .color(theme::dim()),
                    );
                }
                Dialog::NewPrefab { name } => {
                    ui.heading("Nuevo prefab");
                    ui.label("Nombre (sin .json):");
                    let r = ui.text_edit_singleline(name);
                    r.request_focus();
                    ok = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    ui.label(
                        RichText::new("Un prefab es un objeto reutilizable: enemigo, moneda, puerta…")
                            .small()
                            .color(theme::dim()),
                    );
                }
                Dialog::CloseDirty { rel, .. } => {
                    ui.heading("Cambios sin guardar");
                    ui.label(format!("{rel} tiene cambios sin guardar."));
                }
                Dialog::Export { zip } => {
                    ui.heading("Exportar el juego");
                    ui.label(
                        "Prepara una carpeta con el juego listo para jugar en otro ordenador. \
                         Python va incluido: no hace falta instalar nada.",
                    );
                    ui.label(
                        RichText::new(format!("Se crea junto al proyecto: {}", short_path(&export_dest)))
                            .small()
                            .color(theme::dim()),
                    );
                    ui.checkbox(zip, "Crear también un .zip (para entregarlo o enviarlo)");
                }
                Dialog::Exported { folder, zip } => {
                    ui.heading("Juego exportado");
                    ui.label(format!("Está en {}", folder.display()));
                    if let Some(zip) = zip {
                        ui.label(format!("Y en un solo archivo: {}", zip.display()));
                    }
                    ui.label(
                        RichText::new(if cfg!(windows) {
                            "Para jugar, abre el .exe de esa carpeta. Si la copias, cópiala entera."
                        } else {
                            "Para jugar, ejecuta el .sh de esa carpeta. Si la copias, cópiala entera."
                        })
                        .small()
                        .color(theme::dim()),
                    );
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let label = match dialog {
                    Dialog::Rename { .. } => "Renombrar",
                    Dialog::Delete { .. } => "Mover a la papelera",
                    Dialog::NewPrefab { .. } => "Crear",
                    Dialog::CloseDirty { .. } => "Guardar y cerrar",
                    Dialog::Export { .. } => "Exportar",
                    Dialog::Exported { .. } => "Abrir la carpeta",
                };
                ok |= ui.button(label).clicked();
                if matches!(dialog, Dialog::CloseDirty { .. }) {
                    alt = ui.button("Cerrar sin guardar").clicked();
                }
                let close = if matches!(dialog, Dialog::Exported { .. }) {
                    "Cerrar"
                } else {
                    "Cancelar"
                };
                cancel = ui.button(close).clicked();
            });
        });
        if cancel || (modal.should_close() && !ok && !alt) {
            self.dialog = None;
            return;
        }
        if !ok && !alt {
            return;
        }
        let dialog = self.dialog.take().expect("hay diálogo");
        match dialog {
            Dialog::Rename { rel, name } => match self.rename(&rel, &name) {
                Ok(msg) => self.status.ok(msg),
                Err(e) => {
                    self.status.error(e);
                    self.dialog = Some(Dialog::Rename { rel, name });
                }
            },
            Dialog::Delete { rel, unlink, .. } => {
                let result = tree::move_to_trash(&self.root, &rel);
                match result {
                    Ok(mut msg) => {
                        self.code.close(&rel, true);
                        self.sprites.close(&rel, true);
                        self.maps.close(&rel, true);
                        if unlink {
                            let updated = tree::unlink_references(&self.root, &rel);
                            if updated > 0 {
                                self.maps.reload_changed(&self.root);
                                self.code.reload_changed(&self.root);
                                msg = format!(
                                    "{rel} movido a .papelera y desvinculado automáticamente en {updated} archivo(s)"
                                );
                            }
                        }
                        self.refresh();
                        self.status.ok(msg);
                    }
                    Err(e) => self.status.error(e),
                }
            }
            Dialog::NewPrefab { name } => match self.create_prefab(&name) {
                Ok(msg) => self.status.ok(msg),
                Err(e) => {
                    self.status.error(e);
                    self.dialog = Some(Dialog::NewPrefab { name });
                }
            },
            Dialog::Export { zip } => self.export(zip, api, checker),
            Dialog::Exported { folder, .. } => {
                if let Err(e) = open_folder(&folder) {
                    self.status.error(e);
                }
            }
            Dialog::CloseDirty { tab, rel } => {
                if ok {
                    // Guardar ese archivo: pasar a él y guardar el actual.
                    let saved = match tab {
                        Tab::Code => self
                            .code
                            .open(&self.root, &rel)
                            .and_then(|()| self.code.save_current(&self.root)),
                        Tab::Sprites => self
                            .sprites
                            .open(&self.root, &rel)
                            .and_then(|()| self.sprites.save_current(&self.root)),
                        Tab::Maps => self
                            .maps
                            .open(&self.root, &rel)
                            .and_then(|()| self.maps.save_current(&self.root)),
                    };
                    if let Err(e) = saved {
                        self.status.error(e);
                        return;
                    }
                }
                self.close_file(tab, &rel, true);
            }
        }
    }

    fn close_file(&mut self, tab: Tab, rel: &str, force: bool) {
        let closed = match tab {
            Tab::Code => self.code.close(rel, force),
            Tab::Sprites => self.sprites.close(rel, force),
            Tab::Maps => self.maps.close(rel, force),
        };
        if !closed {
            self.dialog = Some(Dialog::CloseDirty {
                tab,
                rel: rel.to_owned(),
            });
        }
    }

    /// Pestañas de los archivos abiertos en el editor actual.
    fn file_tabs(&mut self, ui: &mut egui::Ui) {
        let (files, current) = match self.tab {
            Tab::Code => (self.code.open_files(), self.code.current()),
            Tab::Sprites => (self.sprites.open_files(), self.sprites.current()),
            Tab::Maps => (self.maps.open_files(), self.maps.current()),
        };
        let current = current.map(str::to_owned);
        if files.is_empty() {
            return;
        }
        let mut select = None;
        let mut close = None;
        egui::Panel::top("pestanas_archivos")
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::symmetric(6, 0)),
            )
            .show(ui, |ui| {
                ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        for (rel, dirty) in &files {
                            let active = current.as_deref() == Some(rel.as_str());
                            let (icon, color) = tree::file_icon(rel);
                            let name = rel.rsplit('/').next().unwrap_or(rel);
                            let fill = if active { theme::panel() } else { theme::bg() };
                            egui::Frame::new()
                                .fill(fill)
                                .corner_radius(egui::CornerRadius {
                                    nw: 6,
                                    ne: 6,
                                    sw: 0,
                                    se: 0,
                                })
                                .inner_margin(egui::Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    if active {
                                        let r = ui.max_rect();
                                        ui.painter().hline(
                                            r.x_range(),
                                            r.top() - 4.0,
                                            egui::Stroke::new(2.0, theme::accent()),
                                        );
                                    }
                                    icons::show(ui, icon, color);
                                    let text = RichText::new(name).color(if active {
                                        theme::text()
                                    } else {
                                        theme::dim()
                                    });
                                    let r = ui
                                        .add(egui::Label::new(text).sense(egui::Sense::click()))
                                        .on_hover_text(rel);
                                    if r.clicked() {
                                        select = Some(rel.clone());
                                    }
                                    if r.middle_clicked() {
                                        close = Some(rel.clone());
                                    }
                                    let mark = if *dirty { "●" } else { "×" };
                                    let x = ui.add(
                                        egui::Label::new(RichText::new(mark).color(if *dirty {
                                            theme::warning()
                                        } else {
                                            theme::dim()
                                        }))
                                        .sense(egui::Sense::click()),
                                    );
                                    if x.on_hover_text("Cerrar").clicked() {
                                        close = Some(rel.clone());
                                    }
                                });
                        }
                    });
                });
            });
        if let Some(rel) = select {
            let result = match self.tab {
                Tab::Code => self.code.open(&self.root, &rel),
                Tab::Sprites => self.sprites.open(&self.root, &rel),
                Tab::Maps => self.maps.open(&self.root, &rel),
            };
            if let Err(e) = result {
                self.status.error(e);
            }
        }
        if let Some(rel) = close {
            self.close_file(self.tab, &rel, false);
        }
    }

    fn perf_panel(&mut self, ui: &mut egui::Ui) {
        if !self.show_perf {
            return;
        }
        let running = self.runner.is_running();
        let perf = self.runner.perf();
        egui::Panel::right("rendimiento")
            .frame(theme::hud_deck_frame())
            .resizable(true)
            .default_size(285.0)
            .size_range(220.0..=520.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    icons::show(ui, Icon::Chart, theme::accent());
                    ui.label(
                        RichText::new("RENDIMIENTO")
                            .small()
                            .strong()
                            .color(theme::text()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("Cerrar").clicked() {
                            self.show_perf = false;
                            self.runner.set_profiling(false);
                        }
                    });
                });
                ui.separator();
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| perf::show(ui, &perf, running));
            });
    }

    fn live_panel(&mut self, ui: &mut egui::Ui) {
        if !self.show_live {
            return;
        }
        let running = self.runner.is_running();
        let live_state = self.runner.live();
        let mut open_script = None;
        egui::Panel::right("inspector_vivo")
            .frame(theme::hud_deck_frame())
            .resizable(true)
            .default_size(295.0)
            .size_range(230.0..=520.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    icons::show(ui, Icon::Bolt, theme::cyan());
                    ui.label(
                        RichText::new("EN VIVO")
                            .small()
                            .strong()
                            .color(theme::text()),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("×").on_hover_text("Cerrar").clicked() {
                            self.show_live = false;
                            self.runner.set_inspecting(false);
                        }
                    });
                });
                ui.separator();
                open_script = live::show(ui, &live_state, running, &mut self.live_filter);
            });
        if let Some(spec) = open_script {
            let module = spec.split('.').next().unwrap_or(&spec);
            let rel = format!("scripts/{module}.py");
            if full(&self.root, &rel).exists() {
                self.open_file(&rel);
            }
        }
    }

    fn missions_panel(&mut self, ui: &mut egui::Ui) {
        if !self.missions.open || !self.missions.available() {
            return;
        }
        let root = self.root.clone();
        let mut open_rel = None;
        egui::Panel::right("misiones")
            .frame(theme::hud_deck_frame())
            .resizable(true)
            .default_size(315.0)
            .size_range(240.0..=520.0)
            .show(ui, |ui| {
                open_rel = self.missions.ui(ui, &root, &mut self.status);
            });
        if let Some(rel) = open_rel {
            self.open_file(&rel);
        }
    }

    fn console(&mut self, ui: &mut egui::Ui) {
        let problems = self.code.all_problems();
        let problem_count = problems.len();
        let mut jump: Option<((String, usize), bool)> = None;

        if !self.bottom_open {
            egui::Panel::bottom("consola")
                .frame(
                    egui::Frame::new()
                        .fill(theme::panel())
                        .stroke(egui::Stroke::new(1.0, theme::border()))
                        .corner_radius(egui::CornerRadius::same(10))
                        .outer_margin(egui::Margin::symmetric(5, 3))
                        .inner_margin(egui::Margin::symmetric(10, 4)),
                )
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui
                            .selectable_label(false, RichText::new("CONSOLA").small().strong())
                            .clicked()
                        {
                            self.bottom_open = true;
                            self.bottom_tab = BottomTab::Console;
                            self.unread_errors = 0;
                        }
                        if self.unread_errors > 0 {
                            ui.label(
                                RichText::new(format!("{} error(es)", self.unread_errors))
                                    .small()
                                    .strong()
                                    .color(theme::error()),
                            );
                        }
                        let prob_label = if problem_count > 0 {
                            format!("Problemas ({problem_count})")
                        } else {
                            "Problemas".to_owned()
                        };
                        if ui
                            .selectable_label(
                                false,
                                RichText::new(prob_label).small().color(if problem_count > 0 {
                                    theme::warning()
                                } else {
                                    theme::dim()
                                }),
                            )
                            .clicked()
                        {
                            self.bottom_open = true;
                            self.bottom_tab = BottomTab::Problems;
                        }
                        if ui
                            .selectable_label(false, RichText::new("Audio").small().color(theme::dim()))
                            .clicked()
                        {
                            self.bottom_open = true;
                            self.bottom_tab = BottomTab::Audio;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icons::button(ui, Icon::ChevronUp, "", ButtonStyle::Flat)
                                .on_hover_text("Mostrar panel inferior")
                                .clicked()
                            {
                                self.bottom_open = true;
                                self.unread_errors = 0;
                            }
                        });
                    });
                });
            return;
        }

        egui::Panel::bottom("consola")
            .frame(theme::hud_deck_frame())
            .resizable(true)
            .default_size(145.0)
            .size_range(75.0..=600.0)
            .show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            self.bottom_tab == BottomTab::Console,
                            RichText::new("CONSOLA").small().strong(),
                        )
                        .clicked()
                    {
                        self.bottom_tab = BottomTab::Console;
                        self.unread_errors = 0;
                    }
                    let prob_label = if problem_count > 0 {
                        format!("Problemas ({problem_count})")
                    } else {
                        "Problemas".to_owned()
                    };
                    if ui
                        .selectable_label(
                            self.bottom_tab == BottomTab::Problems,
                            RichText::new(prob_label).small().color(if problem_count > 0 {
                                theme::warning()
                            } else if self.bottom_tab == BottomTab::Problems {
                                theme::text()
                            } else {
                                theme::dim()
                            }),
                        )
                        .clicked()
                    {
                        self.bottom_tab = BottomTab::Problems;
                    }
                    let audio_label = if self.audio.current.is_some() {
                        "Audio ●"
                    } else {
                        "Audio"
                    };
                    if ui
                        .selectable_label(
                            self.bottom_tab == BottomTab::Audio,
                            RichText::new(audio_label).small().color(
                                if self.bottom_tab == BottomTab::Audio {
                                    theme::text()
                                } else {
                                    theme::dim()
                                },
                            ),
                        )
                        .clicked()
                    {
                        self.bottom_tab = BottomTab::Audio;
                    }
                    if self.bottom_tab == BottomTab::Console {
                        ui.label(
                            RichText::new("print() de tus scripts, mensajes del motor y errores")
                                .small()
                                .color(theme::dim()),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::button(ui, Icon::ChevronDown, "", ButtonStyle::Flat)
                            .on_hover_text("Minimizar panel inferior")
                            .clicked()
                        {
                            self.bottom_open = false;
                        }
                        if self.bottom_tab == BottomTab::Console
                            && ui.small_button("Limpiar").clicked()
                        {
                            self.runner.clear();
                            self.seen_lines = 0;
                            self.unread_errors = 0;
                        }
                    });
                });
                ui.add_space(2.0);
                match self.bottom_tab {
                    BottomTab::Console => {
                        ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for line in self.runner.lines() {
                                    let color = match line.kind {
                                        LineKind::Output => theme::text(),
                                        LineKind::Info => theme::dim(),
                                        LineKind::Warning => theme::warning(),
                                        LineKind::Error => theme::error(),
                                        LineKind::System => theme::accent(),
                                    };
                                    let text = RichText::new(&line.text)
                                        .monospace()
                                        .size(13.0)
                                        .color(color);
                                    match &line.location {
                                        Some(loc) => {
                                            if ui
                                                .link(text.underline())
                                                .on_hover_text("Abrir el archivo en esta línea")
                                                .clicked()
                                            {
                                                jump = Some((loc.clone(), line.from_check));
                                            }
                                        }
                                        None => {
                                            ui.label(text);
                                        }
                                    }
                                }
                            });
                    }
                    BottomTab::Problems => {
                        ScrollArea::vertical()
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if problems.is_empty() {
                                    ui.add_space(6.0);
                                    ui.label(
                                        RichText::new("Sin problemas detectados en los archivos abiertos.")
                                            .color(theme::ok()),
                                    );
                                } else {
                                    for p in &problems {
                                        let (icon, color) = match p.severity {
                                            Severity::Error => (Icon::Error, theme::error()),
                                            Severity::Warning => (Icon::Warning, theme::warning()),
                                        };
                                        ui.horizontal(|ui| {
                                            icons::show(ui, icon, color);
                                            let label = format!("{}:{} · {}", p.rel, p.line, p.message);
                                            if ui
                                                .link(RichText::new(label).color(color))
                                                .on_hover_text("Ir a esta línea")
                                                .clicked()
                                            {
                                                jump = Some(((p.rel.clone(), p.line), true));
                                            }
                                        });
                                    }
                                }
                            });
                    }
                    BottomTab::Audio => {
                        let root = self.root.clone();
                        self.audio.player_ui(ui, &root, &mut self.status);
                    }
                }
            });
        if let Some(((path, line), from_check)) = jump {
            let rel = self.project_path(&path);
            self.tab = Tab::Code;
            let result = if from_check || !rel.ends_with(".py") {
                self.code.goto(&self.root, &rel, line)
            } else {
                self.code.show_error(&self.root, &rel, line)
            };
            if let Err(e) = result {
                self.status.error(e);
            }
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("estado")
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    match self.status.current() {
                        Some((text, true)) => {
                            icons::show(ui, Icon::Error, theme::error());
                            ui.label(RichText::new(text).color(theme::error()));
                        }
                        Some((text, false)) => {
                            icons::show(ui, Icon::Check, theme::ok());
                            ui.label(RichText::new(text).color(theme::ok()));
                        }
                        None => {
                            ui.label(RichText::new(short_path(&self.root)).color(theme::dim()));
                        }
                    }
                    let dirty = self.dirty_files().len();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.agent.status_button(ui);
                        if dirty > 0 {
                            ui.label(
                                RichText::new(format!("{dirty} archivo(s) sin guardar · Ctrl+S"))
                                    .color(theme::warning()),
                            );
                        }
                    });
                });
            });
    }

    /// Ventana de cambios del agente y lo que se pida en ella.
    fn agent_window(&mut self, ctx: &egui::Context) {
        let dirty = self.dirty_files();
        match self.agent.window(ctx, &dirty) {
            Some(AgentAction::Open(rel)) => self.open_file(&rel),
            Some(AgentAction::Undo(id)) => {
                match journal::undo(&self.root, id) {
                    Ok(msg) => {
                        self.runner
                            .system(format!("Deshecho el cambio {id} del agente: {msg}"));
                        self.status.ok(format!("Deshecho: {msg}"));
                    }
                    Err(e) => self.status.error(e),
                }
                self.refresh();
                self.agent.poll(&self.root);
                self.code.reload_changed(&self.root);
                self.sprites.reload_changed(&self.root);
                self.maps.reload_changed(&self.root);
            }
            None => {}
        }
    }

    /// Archivos soltados sobre la ventana: se copian a la carpeta que toca.
    fn dropped_files(&mut self, ctx: &egui::Context) {
        let (dropped, hovering) =
            ctx.input(|i| (i.raw.dropped_files.clone(), !i.raw.hovered_files.is_empty()));
        if hovering {
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                Id::unique("soltar"),
            ));
            let rect = ctx.content_rect();
            painter.rect_filled(rect, 0.0, Color32::from_black_alpha(160));
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Suelta para copiar al proyecto\n(imágenes → imagenes/, sonidos → sonidos/, scripts → scripts/)",
                egui::FontId::proportional(20.0),
                Color32::WHITE,
            );
        }
        let mut last = None;
        for file in dropped {
            let path = file.path().to_path_buf();
            let name = path
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let Some(folder) = tree::folder_for(&name) else {
                self.status
                    .error(format!("{name}: el motor no usa ese tipo de archivo"));
                continue;
            };
            let rel = format!("{folder}/{name}");
            let dest = full(&self.root, &rel);
            if dest.exists() {
                self.status.error(format!("{rel} ya existe en el proyecto"));
                continue;
            }
            let copied = std::fs::create_dir_all(dest.parent().unwrap_or(&self.root))
                .and_then(|()| std::fs::copy(&path, &dest));
            match copied {
                Ok(_) => {
                    self.status.ok(format!("Añadido {rel}"));
                    last = Some(rel);
                }
                Err(e) => self.status.error(format!("no se pudo copiar {name}: {e}")),
            }
        }
        if let Some(rel) = last {
            self.refresh();
            if !rel.ends_with(".wav") && !rel.ends_with(".ogg") {
                self.open_file(&rel);
            }
        }
    }
}

/// Ruta para mostrar: la carpeta personal se abrevia como `~`.
fn short_path(path: &Path) -> String {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    match home.and_then(|h| path.strip_prefix(h).ok().map(Path::to_path_buf)) {
        Some(rest) => Path::new("~").join(rest).display().to_string(),
        None => path.display().to_string(),
    }
}

/// Cambia la escena inicial en `proyecto.json`.
fn set_start_scene(root: &Path, rel: &str) -> Result<String, String> {
    let path = root.join("proyecto.json");
    let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut value: Value =
        serde_json::from_str(&text).map_err(|e| format!("proyecto.json: {e}"))?;
    let Some(map) = value.as_object_mut() else {
        return Err("proyecto.json no es un objeto".to_owned());
    };
    map.insert("escena".to_owned(), Value::String(rel.to_owned()));
    std::fs::write(&path, json_fmt::to_pretty(&value)).map_err(|e| e.to_string())?;
    Ok(format!("{rel} es ahora la escena inicial del juego"))
}

impl IdeApp {
    fn shortcuts(&mut self, ctx: &egui::Context) {
        let (pause, step) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::F6),
                i.consume_key(Modifiers::NONE, Key::F10),
            )
        });
        if let Some(ws) = &mut self.ws
            && ws.runner.is_running()
        {
            if pause {
                ws.runner.toggle_pause();
            }
            if step {
                ws.runner.step();
            }
        }
        let (run, stop, save, tab, zoom_in, zoom_out, zoom_reset, toggle_menu) =
            ctx.input_mut(|i| {
                let tab = [
                    (Key::Num1, Tab::Code),
                    (Key::Num2, Tab::Sprites),
                    (Key::Num3, Tab::Maps),
                ]
                .into_iter()
                .find(|(k, _)| i.consume_key(Modifiers::COMMAND, *k))
                .map(|(_, t)| t);
                (
                    i.consume_key(Modifiers::NONE, Key::F5),
                    i.consume_key(Modifiers::SHIFT, Key::F5),
                    i.consume_key(Modifiers::COMMAND, Key::S),
                    tab,
                    i.consume_key(Modifiers::COMMAND, Key::Plus)
                        || i.consume_key(Modifiers::COMMAND, Key::Equals),
                    i.consume_key(Modifiers::COMMAND, Key::Minus),
                    i.consume_key(Modifiers::COMMAND, Key::Num0),
                    i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::M),
                )
            });
        if toggle_menu {
            self.config.menu_bar = !self.config.menu_bar;
            self.config.save();
        }
        if zoom_in || zoom_out || zoom_reset {
            let next = if zoom_reset {
                15.0
            } else if zoom_in {
                (theme::code_size() + 1.5).clamp(11.0, 28.0)
            } else {
                (theme::code_size() - 1.5).clamp(11.0, 28.0)
            };
            theme::set_code_size(next);
            self.config.code_size = next;
            self.config.save();
            if let Some(ws) = &mut self.ws {
                ws.status.ok(format!("Tamaño de código: {:.0} px", next));
            }
        }
        let Some(ws) = &mut self.ws else {
            return;
        };
        if run {
            ws.run(None, &self.api, self.checker.as_ref());
        }
        if stop {
            ws.runner.stop();
        }
        if save {
            ws.save_current();
        }
        if let Some(t) = tab {
            ws.split_view = false;
            ws.tab = t;
        }
    }

    /// Barra de menús clásica opcional (`Ctrl+Shift+M` o botón Menú).
    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        if !self.config.menu_bar || self.ws.is_none() {
            return;
        }
        let mut go_home = false;
        let mut toggle_menu_off = false;
        let mut reopen_tour = false;
        let mut open_shortcuts = false;
        let mut change_zoom: Option<f32> = None;

        egui::Panel::top("barra_menu_clasica")
            .frame(
                egui::Frame::new()
                    .fill(theme::bg())
                    .stroke(egui::Stroke::new(1.0, theme::border()))
                    .inner_margin(egui::Margin::symmetric(10, 2)),
            )
            .show(ui, |ui| {
                let Some(ws) = &mut self.ws else {
                    return;
                };
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button("Archivo", |ui| {
                        if ui.button("Volver a proyectos / Nuevo juego…").clicked() {
                            go_home = true;
                            ui.close();
                        }
                        if ui.button("Guardar todo  (Ctrl+S)").clicked() {
                            ws.save_current();
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Ajustes del juego (proyecto.json)…").clicked() {
                            if let Err(e) = ws.settings.open(&ws.root) {
                                ws.status.error(e);
                            }
                            ui.close();
                        }
                        if ui.button("Exportar juego…").clicked() {
                            ws.dialog = Some(Dialog::Export { zip: true });
                            ui.close();
                        }
                    });
                    ui.menu_button("Escena", |ui| {
                        if ui.button("Nueva escena…").clicked() {
                            ws.split_view = false;
                            ws.tab = Tab::Maps;
                            ws.maps.ask_new_scene(&ws.files);
                            ui.close();
                        }
                        if ui.button("Probar escena actual").clicked() {
                            let scene = ws.maps.current().map(str::to_owned);
                            ws.run(scene, &self.api, self.checker.as_ref());
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .checkbox(&mut ws.split_view, "Vista dividida (Escena + Código)")
                            .clicked()
                        {
                            ui.close();
                        }
                    });
                    ui.menu_button("Objetos", |ui| {
                        if ui.button("Nuevo prefab (objeto reutilizable)…").clicked() {
                            ws.dialog = Some(Dialog::NewPrefab {
                                name: String::new(),
                            });
                            ui.close();
                        }
                        if ui.button("Nuevo script Python…").clicked() {
                            ws.split_view = false;
                            ws.tab = Tab::Code;
                            ws.code.ask_new_script();
                            ui.close();
                        }
                        if ui.button("Nuevo sprite / imagen…").clicked() {
                            ws.split_view = false;
                            ws.tab = Tab::Sprites;
                            ws.sprites.ask_new_image();
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Nuevo sonido 8-bit…").clicked() {
                            ws.audio.open_synth();
                            ui.close();
                        }
                    });
                    ui.menu_button("Herramientas", |ui| {
                        if ui.button("Escena  (Ctrl+3)").clicked() {
                            ws.split_view = false;
                            ws.tab = Tab::Maps;
                            ui.close();
                        }
                        if ui.button("Código  (Ctrl+1)").clicked() {
                            ws.split_view = false;
                            ws.tab = Tab::Code;
                            ui.close();
                        }
                        if ui.button("Sprites  (Ctrl+2)").clicked() {
                            ws.split_view = false;
                            ws.tab = Tab::Sprites;
                            ui.close();
                        }
                        ui.separator();
                        if ui
                            .checkbox(&mut ws.show_live, "Inspector en vivo")
                            .clicked()
                        {
                            ws.runner.set_inspecting(ws.show_live);
                            ui.close();
                        }
                        if ui
                            .checkbox(&mut ws.show_perf, "Monitor de rendimiento")
                            .clicked()
                        {
                            ws.runner.set_profiling(ws.show_perf);
                            ui.close();
                        }
                        if ui
                            .checkbox(&mut ws.bottom_open, "Panel inferior (Consola / Problemas)")
                            .clicked()
                        {
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Aumentar fuente código  (Ctrl++)").clicked() {
                            change_zoom = Some((theme::code_size() + 1.5).clamp(11.0, 28.0));
                            ui.close();
                        }
                        if ui.button("Reducir fuente código  (Ctrl+-)").clicked() {
                            change_zoom = Some((theme::code_size() - 1.5).clamp(11.0, 28.0));
                            ui.close();
                        }
                        if ui.button("Restablecer fuente  (Ctrl+0)").clicked() {
                            change_zoom = Some(theme::CODE_SIZE);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Ocultar barra de menús  (Ctrl+Shift+M)").clicked() {
                            toggle_menu_off = true;
                            ui.close();
                        }
                    });
                    ui.menu_button("Pruebas", |ui| {
                        if ui.button("Ejecutar juego  (F5)").clicked() {
                            ws.run(None, &self.api, self.checker.as_ref());
                            ui.close();
                        }
                        if ui
                            .add_enabled(ws.runner.is_running(), egui::Button::new("Detener  (Mayús+F5)"))
                            .clicked()
                        {
                            ws.runner.stop();
                            ui.close();
                        }
                        if ui
                            .add_enabled(ws.runner.is_running(), egui::Button::new("Pausa / Seguir  (F6)"))
                            .clicked()
                        {
                            ws.runner.toggle_pause();
                            ui.close();
                        }
                        if ui
                            .add_enabled(ws.runner.is_paused(), egui::Button::new("Avanzar un paso  (F10)"))
                            .clicked()
                        {
                            ws.runner.step();
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("Revisar errores del proyecto").clicked() {
                            let ok = ws.save_and_check(
                                &self.api,
                                self.checker.as_ref(),
                                "revisar",
                                "Revisión",
                            );
                            if ok {
                                ws.status.ok("Proyecto sin errores — listo para jugar");
                            }
                            ws.bottom_open = true;
                            ws.bottom_tab = BottomTab::Console;
                            ui.close();
                        }
                    });
                    ui.menu_button("Ayuda", |ui| {
                        if ws.missions.available()
                            && ui.button("Mostrar / ocultar Guía del proyecto").clicked()
                        {
                            ws.missions.open = !ws.missions.open;
                            ui.close();
                        }
                        if ui.button("Ver primeros pasos").clicked() {
                            reopen_tour = true;
                            ui.close();
                        }
                        if ui.button("Atajos de teclado…").clicked() {
                            open_shortcuts = true;
                            ui.close();
                        }
                    });
                });
            });

        if let Some(next) = change_zoom {
            theme::set_code_size(next);
            self.config.code_size = next;
            self.config.save();
        }
        if toggle_menu_off {
            self.config.menu_bar = false;
            self.config.save();
        }
        if reopen_tour {
            self.config.tour_done = false;
        }
        if open_shortcuts {
            self.show_shortcuts = true;
        }
        if go_home {
            let ctx = ui.ctx().clone();
            self.leave(&ctx, Leave::Home);
        }
    }

    fn shortcuts_window(&mut self, ctx: &egui::Context) {
        if !self.show_shortcuts {
            return;
        }
        let mut open = self.show_shortcuts;
        egui::Window::new("Atajos de teclado · Py-Rust Engine")
            .id(Id::unique("atajos_teclado"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_width(420.0)
            .show(ctx, |ui| {
                egui::Grid::new("atajos_grid")
                    .num_columns(2)
                    .spacing([16.0, 6.0])
                    .show(ui, |ui| {
                        for (k, desc) in [
                            ("F5", "Guardar todo, revisar y ejecutar el juego"),
                            ("Mayús+F5", "Detener el juego"),
                            ("F6 / F10", "Pausar y avanzar cuadro a cuadro"),
                            ("F2 (en juego)", "Mostrar/ocultar hitboxes y sensores"),
                            ("Ctrl+S", "Guardar todo (y recargar en vivo)"),
                            ("Ctrl+1 / 2 / 3", "Cambiar entre Código, Sprites y Escena"),
                            ("Ctrl+Shift+M", "Mostrar u ocultar la barra de menús clásica"),
                            ("Ctrl++ / Ctrl+- / Ctrl+0", "Agrandar, reducir o restablecer letra del código"),
                            ("V / B / R / G / E / I", "Herramientas de Escena: Mover, Pincel, Rect, Relleno, Borrar, Muestra"),
                            ("H / C", "Gizmos de Escena: Hitboxes y encuadre de Cámara"),
                            ("Ctrl+D / Supr", "Duplicar o quitar objeto seleccionado"),
                            ("Doble clic en objeto", "Abrir o crear su script Python"),
                        ] {
                            ui.label(RichText::new(k).monospace().strong().color(theme::accent()));
                            ui.label(desc);
                            ui.end_row();
                        }
                    });
            });
        self.show_shortcuts = open;
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let mut go_home = false;
        let top_resp = egui::Panel::top("barra")
            .frame(
                egui::Frame::new()
                    .fill(theme::panel())
                    .stroke(egui::Stroke::new(1.0, theme::border()))
                    .corner_radius(egui::CornerRadius::same(10))
                    .outer_margin(egui::Margin {
                        left: 5,
                        right: 5,
                        top: 5,
                        bottom: 3,
                    })
                    .inner_margin(egui::Margin::symmetric(10, 6)),
            )
            .show(ui, |ui| {
                let Some(ws) = &mut self.ws else {
                    return;
                };
                ui.horizontal(|ui| {
                    if icons::brand_badge(ui)
                        .on_hover_text("Volver a la bienvenida (otros proyectos)")
                        .clicked()
                    {
                        go_home = true;
                    }
                    ui.add_space(2.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new(if ws.files.title.is_empty() {
                                "(sin título)"
                            } else {
                                &ws.files.title
                            })
                            .size(15.0)
                            .strong()
                            .color(theme::text()),
                        );
                        ui.label(
                            RichText::new("PY-RUST ENGINE")
                                .size(9.5)
                                .strong()
                                .color(theme::accent().gamma_multiply(0.85)),
                        );
                    });
                    ui.add_space(12.0);

                    // Riel segmentado de modos (estilo HUD de estudio de videojuegos).
                    theme::pill_frame().show(ui, |ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        for (tab, icon, label, key) in [
                            (Tab::Maps, Icon::Map, "Escena", "Ctrl+3"),
                            (Tab::Code, Icon::Code, "Código", "Ctrl+1"),
                            (Tab::Sprites, Icon::Sprite, "Sprites", "Ctrl+2"),
                        ] {
                            let active = !ws.split_view && ws.tab == tab;
                            if icons::tab_button(ui, icon, label, active)
                                .on_hover_text(key)
                                .clicked()
                            {
                                ws.split_view = false;
                                ws.tab = tab;
                            }
                        }
                        if icons::tab_button(ui, Icon::Split, "Dividido", ws.split_view)
                            .on_hover_text(
                                "Vista dividida: Escena a la izquierda y Código a la derecha",
                            )
                            .clicked()
                        {
                            ws.split_view = !ws.split_view;
                        }
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Cápsula derecha: utilidades del proyecto, menú opcional y tema.
                        theme::pill_frame().show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            theme_toggle(ui, &mut self.config);
                            let menu_style = if self.config.menu_bar {
                                ButtonStyle::Selected
                            } else {
                                ButtonStyle::Flat
                            };
                            if icons::button(ui, Icon::Menu, "", menu_style)
                                .on_hover_text("Mostrar u ocultar barra de menús clásica (Ctrl+Shift+M)")
                                .clicked()
                            {
                                self.config.menu_bar = !self.config.menu_bar;
                                self.config.save();
                            }
                            if icons::button(ui, Icon::Settings, "", ButtonStyle::Flat)
                                .on_hover_text("Ajustes del juego (proyecto.json)")
                                .clicked()
                                && let Err(e) = ws.settings.open(&ws.root)
                            {
                                ws.status.error(e);
                            }
                            if ws.exporting.is_some() {
                                ui.spinner();
                                ui.label(RichText::new("Exportando…").color(theme::dim()));
                            } else if icons::button(ui, Icon::Export, "Exportar", ButtonStyle::Flat)
                                .on_hover_text(
                                    "El juego listo para jugar en otro ordenador, con Python incluido",
                                )
                                .clicked()
                            {
                                ws.dialog = Some(Dialog::Export { zip: true });
                            }
                            if icons::button(ui, Icon::Save, "", ButtonStyle::Flat)
                                .on_hover_text("Guardar todo (Ctrl+S)")
                                .clicked()
                            {
                                ws.save_current();
                            }
                        });

                        ui.add_space(4.0);

                        // Cápsula de transporte Arcade (Ejecutar / En marcha).
                        if ws.runner.is_running() {
                            theme::pill_frame().show(ui, |ui| {
                                ui.spacing_mut().item_spacing.x = 4.0;
                                if icons::button(
                                    ui,
                                    Icon::Stop,
                                    "Detener",
                                    ButtonStyle::Primary(theme::error()),
                                )
                                .on_hover_text("Mayús+F5")
                                .clicked()
                                {
                                    ws.runner.stop();
                                }
                                if icons::button(
                                    ui,
                                    Icon::Restart,
                                    "Reiniciar",
                                    ButtonStyle::Normal,
                                )
                                .on_hover_text("F5: guarda todo y vuelve a empezar")
                                .clicked()
                                {
                                    ws.run(None, &self.api, self.checker.as_ref());
                                }
                                if ws.runner.is_paused() {
                                    if icons::button(ui, Icon::Step, "", ButtonStyle::Normal)
                                        .on_hover_text("Avanzar un paso (F10)")
                                        .clicked()
                                    {
                                        ws.runner.step();
                                    }
                                    if icons::button(ui, Icon::Play, "Seguir", ButtonStyle::Normal)
                                        .on_hover_text("F6")
                                        .clicked()
                                    {
                                        ws.runner.toggle_pause();
                                    }
                                    ui.label(
                                        RichText::new("EN PAUSA")
                                            .small()
                                            .strong()
                                            .color(theme::warning()),
                                    );
                                } else {
                                    if icons::button(ui, Icon::Pause, "Pausa", ButtonStyle::Normal)
                                        .on_hover_text("F6: congela el juego (también los scripts)")
                                        .clicked()
                                    {
                                        ws.runner.toggle_pause();
                                    }
                                    ui.label(
                                        RichText::new("EN MARCHA")
                                            .small()
                                            .strong()
                                            .color(theme::ok()),
                                    );
                                    icons::pulse_dot(ui, theme::ok());
                                }
                                let hb_on = ws.runner.debug_hitboxes();
                                let hb_style = if hb_on {
                                    ButtonStyle::Selected
                                } else {
                                    ButtonStyle::Flat
                                };
                                if icons::button(ui, Icon::Eye, "", hb_style)
                                    .on_hover_text(
                                        "Mostrar/ocultar hitboxes y sensores en el juego (F2)",
                                    )
                                    .clicked()
                                {
                                    ws.runner.set_debug_hitboxes(!hb_on);
                                }
                            });
                        } else if icons::play_button(ui, Icon::Play, "Ejecutar", theme::ok())
                            .on_hover_text("F5: guarda todo, revisa y ejecuta el juego")
                            .clicked()
                        {
                            ws.run(None, &self.api, self.checker.as_ref());
                        }

                        ui.add_space(4.0);

                        // Cápsula de herramientas del estudio (Audio 8-bit, En vivo, Perf, Guía).
                        theme::pill_frame().show(ui, |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if ws.missions.available() {
                                let m_style = if ws.missions.open {
                                    ButtonStyle::Selected
                                } else {
                                    ButtonStyle::Flat
                                };
                                if icons::button(ui, Icon::Book, "Guía", m_style)
                                    .on_hover_text("Mostrar u ocultar la guía y retos del proyecto")
                                    .clicked()
                                {
                                    ws.missions.open = !ws.missions.open;
                                }
                            }
                            let live_style = if ws.show_live {
                                ButtonStyle::Selected
                            } else {
                                ButtonStyle::Flat
                            };
                            if icons::button(ui, Icon::Bolt, "", live_style)
                                .on_hover_text(
                                    "Inspector en vivo: variables Python y entidades en tiempo real",
                                )
                                .clicked()
                            {
                                ws.show_live = !ws.show_live;
                                ws.runner.set_inspecting(ws.show_live);
                            }
                            let perf_style = if ws.show_perf {
                                ButtonStyle::Selected
                            } else {
                                ButtonStyle::Flat
                            };
                            if icons::button(ui, Icon::Chart, "", perf_style)
                                .on_hover_text(
                                    "Rendimiento: FPS y cuánto tarda cada parte del juego",
                                )
                                .clicked()
                            {
                                ws.show_perf = !ws.show_perf;
                                ws.runner.set_profiling(ws.show_perf);
                            }
                            if icons::button(ui, Icon::Sound, "", ButtonStyle::Flat)
                                .on_hover_text(
                                    "Estudio de sonidos 8-bit: crea efectos .wav sin salir del IDE",
                                )
                                .clicked()
                            {
                                ws.audio.open_synth();
                            }
                        });
                    });
                });
            });
        // Línea luminosa sutil en la base del deck HUD superior.
        let r = top_resp.response.rect;
        ui.painter().hline(
            (r.left() + 24.0)..=(r.right() - 24.0),
            r.bottom() - 3.5,
            egui::Stroke::new(1.2, theme::accent().gamma_multiply(0.35)),
        );
        if go_home {
            let ctx = ui.ctx().clone();
            self.leave(&ctx, Leave::Home);
        }
    }
}

impl eframe::App for IdeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frame += 1;
        if let Some(ws) = &mut self.ws {
            ws.tick();
            ws.watch_console();
        }
        self.shortcuts(&ctx);
        if let Some(ws) = &mut self.ws {
            if self.autorun && self.frame >= 3 {
                self.autorun = false;
                ws.run(None, &self.api, self.checker.as_ref());
            }
            if let Some(scene) = ws.maps.run_request.take() {
                ws.run(Some(scene), &self.api, self.checker.as_ref());
            }
            // Mientras el juego corre, revisar a menudo si terminó o hay datos en vivo.
            if ws.runner.is_running() || ws.runner.task_running() {
                ctx.request_repaint_after(Duration::from_millis(250));
            } else {
                ctx.request_repaint_after(Duration::from_secs(1));
            }
        }

        if self.ws.is_none() {
            self.welcome(ui);
        } else {
            self.menu_bar(ui);
            self.top_bar(ui);
            if let Some(ws) = &mut self.ws {
                ws.status_bar(ui);
                ws.console(ui);
                ws.tree_panel(ui);
                ws.perf_panel(ui);
                ws.live_panel(ui);
                ws.missions_panel(ui);
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(theme::panel())
                            .stroke(egui::Stroke::new(1.0, theme::border()))
                            .corner_radius(egui::CornerRadius::same(10))
                            .outer_margin(egui::Margin::same(5))
                            .inner_margin(egui::Margin::same(4)),
                    )
                    .show(ui, |ui| {
                        let root = ws.root.clone();
                        if ws.split_view && ui.available_width() >= 760.0 {
                            let half = (ui.available_width() * 0.5).max(320.0);
                            egui::Panel::left("vista_dividida_mapa")
                                .resizable(true)
                                .default_size(half)
                                .size_range(280.0..=(ui.available_width() - 280.0).max(300.0))
                                .frame(egui::Frame::NONE)
                                .show(ui, |ui| {
                                    ws.maps.ui(ui, &root, &ws.files, &mut ws.status);
                                });
                            egui::CentralPanel::no_frame().show(ui, |ui| {
                                ws.code.ui(ui, &root, &ws.files, &mut ws.status);
                            });
                        } else {
                            ws.file_tabs(ui);
                            match ws.tab {
                                Tab::Code => ws.code.ui(ui, &root, &ws.files, &mut ws.status),
                                Tab::Sprites => ws.sprites.ui(ui, &root, &ws.files, &mut ws.status),
                                Tab::Maps => ws.maps.ui(ui, &root, &ws.files, &mut ws.status),
                            }
                        }
                    });
                ws.handle_cross_tab_requests();
                ws.dialogs(&ctx, &self.api, self.checker.as_ref());
                ws.agent_window(&ctx);
                let root = ws.root.clone();
                if ws.settings.ui(&ctx, &root, &ws.files, &mut ws.status) {
                    ws.refresh();
                }
                if ws.audio.synth_window(&ctx, &root, &mut ws.status).is_some() {
                    ws.refresh();
                }
                ws.dropped_files(&ctx);
                ws.status.paint_toasts(&ctx);
            }
            self.shortcuts_window(&ctx);
            self.tour(&ctx);
        }
        self.leave_dialog(&ctx);
        self.capture(&ctx);
    }

    fn persist_egui_memory(&self) -> bool {
        // Recordar paneles y carpetas abiertas, salvo en las capturas de prueba.
        self.capture.is_none()
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Some(ws) = &mut self.ws {
            ws.runner.stop();
        }
    }
}

/// Abre una carpeta en el explorador de archivos del sistema.
fn open_folder(path: &Path) -> Result<(), String> {
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(path)
        .spawn()
        .map(drop)
        .map_err(|e| format!("no se pudo abrir {}: {e}", path.display()))
}
