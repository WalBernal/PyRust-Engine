//! La ventana del IDE: pestañas, consola, ejecutar el juego.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Color32, Id, Key, Layout, Modifiers, RichText, ScrollArea};

use crate::IdeOptions;
use crate::code::CodeTab;
use crate::maps::MapTab;
use crate::project::{self, ProjectFiles};
use crate::runner::{GameRunner, LineKind};
use crate::sprites::SpriteTab;
use crate::status::Status;
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Code,
    Sprites,
    Maps,
}

/// Captura automática (para pruebas y documentación): `MOTOR_SCREENSHOT`.
struct Capture {
    path: PathBuf,
    frame: u64,
    done: Arc<AtomicBool>,
    requested: bool,
}

/// El IDE.
pub struct IdeApp {
    root: PathBuf,
    files: ProjectFiles,
    tab: Tab,
    code: CodeTab,
    sprites: SpriteTab,
    maps: MapTab,
    runner: GameRunner,
    status: Status,
    seen_lines: usize,
    last_tick: Instant,
    quit_dialog: bool,
    allow_close: bool,
    capture: Option<Capture>,
    /// `MOTOR_IDE_EJECUTAR`: lanzar el juego al abrir (para pruebas).
    autorun: bool,
    frame: u64,
}

impl IdeApp {
    /// Crea el IDE para el proyecto de `options`.
    pub fn new(cc: &eframe::CreationContext<'_>, options: IdeOptions) -> Self {
        theme::apply(&cc.egui_ctx);
        let root = options.project;
        let files = ProjectFiles::scan(&root);
        let mut runner = GameRunner::new(options.motor_exe);
        let ctx = cc.egui_ctx.clone();
        runner.set_repaint(move || ctx.request_repaint());
        runner.system(format!(
            "Proyecto «{}» abierto. F5 ejecuta el juego; al guardar, el juego en marcha se actualiza.",
            if files.title.is_empty() { "sin título" } else { &files.title }
        ));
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
            root,
            files,
            tab: Tab::Code,
            code: CodeTab::default(),
            sprites: SpriteTab::default(),
            maps: MapTab::default(),
            runner,
            status: Status::default(),
            seen_lines: 0,
            last_tick: Instant::now(),
            quit_dialog: false,
            allow_close: false,
            capture,
            autorun: std::env::var_os("MOTOR_IDE_EJECUTAR").is_some(),
            frame: 0,
        };
        match options.open {
            Some(rel) => app.open_file(&rel),
            None => {
                // Empezar con algo abierto: el primer script, imagen y escena.
                if let Some(first) = app.files.scripts.first().cloned() {
                    let _ = app.code.open(&app.root, &first);
                }
                if let Some(first) = app.files.images.first().cloned() {
                    let _ = app.sprites.open(&app.root, &first);
                }
                let scene = Some(app.files.start_scene.clone())
                    .filter(|s| app.files.scenes.contains(s))
                    .or_else(|| app.files.scenes.first().cloned());
                if let Some(scene) = scene {
                    let _ = app.maps.open(&app.root, &scene);
                }
            }
        }
        app
    }

    /// Abre un archivo del proyecto en la pestaña que le corresponde.
    fn open_file(&mut self, rel: &str) {
        let rel = rel.replace('\\', "/");
        let result = if rel.ends_with(".py") {
            self.tab = Tab::Code;
            self.code.open(&self.root, &rel)
        } else if rel.ends_with(".png") {
            self.tab = Tab::Sprites;
            self.sprites.open(&self.root, &rel)
        } else if rel.ends_with(".json") {
            self.tab = Tab::Maps;
            self.maps.open(&self.root, &rel)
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

    fn save_current(&mut self) {
        let result = match self.tab {
            Tab::Code => self.code.save_current(&self.root),
            Tab::Sprites => {
                let r = self.sprites.save_current(&self.root);
                self.maps.reload_changed(&self.root);
                r
            }
            Tab::Maps => self.maps.save_current(&self.root),
        };
        self.status.report(result);
    }

    fn run(&mut self, scene: Option<String>) {
        match self.save_all() {
            Ok(0) => {}
            Ok(n) => self
                .status
                .ok(format!("Guardados {n} archivo(s) antes de ejecutar")),
            Err(e) => {
                self.status.error(e);
                return;
            }
        }
        if let Err(e) = self.runner.start(&self.root, scene.as_deref()) {
            self.status.error(e);
        }
    }

    /// Tareas periódicas: releer la carpeta y lo que cambió fuera del IDE.
    fn tick(&mut self) {
        self.runner.poll();
        if self.last_tick.elapsed() < Duration::from_secs(1) {
            return;
        }
        self.last_tick = Instant::now();
        self.files = ProjectFiles::scan(&self.root);
        self.code.reload_changed(&self.root);
        self.sprites.reload_changed(&self.root);
        self.maps.reload_changed(&self.root);
    }

    /// Mira las líneas nuevas de la consola en busca de errores.
    fn watch_console(&mut self) {
        let count = self.runner.line_count();
        if count == self.seen_lines {
            return;
        }
        let lines = self.runner.lines();
        for line in lines.iter().skip(self.seen_lines.min(lines.len())) {
            if line.kind == LineKind::Error
                && let Some((path, number)) = &line.location
            {
                let rel = self.project_path(path);
                self.code.mark_error(&rel, *number);
                self.status.error(format!(
                    "Error en {rel}, línea {number}: haz clic en la consola para ir allí"
                ));
            }
        }
        self.seen_lines = count;
    }

    /// Ruta relativa al proyecto (si era absoluta y está dentro).
    fn project_path(&self, path: &str) -> String {
        let p = std::path::Path::new(path);
        if p.is_absolute() {
            project::relative(&self.root, p).unwrap_or_else(|| path.to_owned())
        } else {
            path.to_owned()
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let (run, stop, save, tab) = ctx.input_mut(|i| {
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
            )
        });
        if run {
            self.run(None);
        }
        if stop {
            self.runner.stop();
        }
        if save {
            self.save_current();
        }
        if let Some(t) = tab {
            self.tab = t;
        }
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("barra")
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(12, 8)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("◆ MOTOR")
                            .strong()
                            .size(18.0)
                            .color(theme::ACCENT),
                    );
                    ui.label(
                        RichText::new(if self.files.title.is_empty() {
                            "(sin título)"
                        } else {
                            &self.files.title
                        })
                        .size(16.0),
                    );
                    ui.add_space(24.0);
                    for (tab, label, key) in [
                        (Tab::Code, "📝 Código", "Ctrl+1"),
                        (Tab::Sprites, "🎨 Sprites", "Ctrl+2"),
                        (Tab::Maps, "🗺 Mapas", "Ctrl+3"),
                    ] {
                        let selected = self.tab == tab;
                        let text = RichText::new(label).size(16.0);
                        let text = if selected {
                            text.color(Color32::BLACK)
                        } else {
                            text
                        };
                        let button = egui::Button::new(text)
                            .fill(if selected {
                                theme::ACCENT
                            } else {
                                theme::PANEL
                            })
                            .min_size(egui::vec2(120.0, 32.0));
                        if ui.add(button).on_hover_text(key).clicked() {
                            self.tab = tab;
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.runner.is_running() {
                            let stop = egui::Button::new(RichText::new("⏹ Detener").size(16.0))
                                .min_size(egui::vec2(110.0, 32.0));
                            if ui.add(stop).on_hover_text("Mayús+F5").clicked() {
                                self.runner.stop();
                            }
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("⟲ Reiniciar").size(16.0))
                                        .min_size(egui::vec2(110.0, 32.0)),
                                )
                                .on_hover_text("F5: guarda todo y vuelve a empezar")
                                .clicked()
                            {
                                self.run(None);
                            }
                            ui.label(RichText::new("● en marcha").color(theme::OK));
                        } else {
                            let run = egui::Button::new(
                                RichText::new("▶ Ejecutar").size(16.0).color(Color32::BLACK),
                            )
                            .fill(theme::OK)
                            .min_size(egui::vec2(130.0, 32.0));
                            if ui
                                .add(run)
                                .on_hover_text("F5: guarda todo y ejecuta el juego")
                                .clicked()
                            {
                                self.run(None);
                            }
                        }
                    });
                });
            });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("estado")
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    match self.status.current() {
                        Some((text, true)) => {
                            ui.label(RichText::new(format!("⚠ {text}")).color(theme::ERROR));
                        }
                        Some((text, false)) => {
                            ui.label(RichText::new(format!("✔ {text}")).color(theme::OK));
                        }
                        None => {
                            ui.label(
                                RichText::new(self.root.display().to_string()).color(theme::DIM),
                            );
                        }
                    }
                    let dirty = self.dirty_files().len();
                    if dirty > 0 {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{dirty} archivo(s) sin guardar"))
                                    .color(theme::WARNING),
                            );
                        });
                    }
                });
            });
    }

    fn console(&mut self, ui: &mut egui::Ui) {
        let mut jump = None;
        egui::Panel::bottom("consola")
            .resizable(true)
            .default_size(140.0)
            .size_range(60.0..=600.0)
            .show(ui, |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Consola").strong());
                    ui.label(
                        RichText::new("print() de tus scripts, mensajes del motor y errores")
                            .small()
                            .color(theme::DIM),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Limpiar").clicked() {
                            self.runner.clear();
                            self.seen_lines = 0;
                        }
                    });
                });
                ScrollArea::vertical()
                    .stick_to_bottom(true)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for line in self.runner.lines() {
                            let color = match line.kind {
                                LineKind::Output => theme::TEXT,
                                LineKind::Info => theme::DIM,
                                LineKind::Warning => theme::WARNING,
                                LineKind::Error => theme::ERROR,
                                LineKind::System => theme::ACCENT,
                            };
                            let text = RichText::new(&line.text)
                                .monospace()
                                .size(13.0)
                                .color(color);
                            match &line.location {
                                Some(loc) => {
                                    if ui
                                        .link(text.underline())
                                        .on_hover_text("Abrir el script en esta línea")
                                        .clicked()
                                    {
                                        jump = Some(loc.clone());
                                    }
                                }
                                None => {
                                    ui.label(text);
                                }
                            }
                        }
                    });
            });
        if let Some((path, line)) = jump {
            let rel = self.project_path(&path);
            self.tab = Tab::Code;
            if let Err(e) = self.code.show_error(&self.root, &rel, line) {
                self.status.error(e);
            }
        }
    }

    fn quit_dialog(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            if self.dirty_files().is_empty() {
                self.allow_close = true;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.quit_dialog = true;
            }
        }
        if !self.quit_dialog {
            return;
        }
        let dirty = self.dirty_files();
        let mut choice = None;
        egui::Modal::new(Id::unique("salir")).show(ctx, |ui| {
            ui.heading("Hay cambios sin guardar");
            for f in &dirty {
                ui.label(format!("• {f}"));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("💾 Guardar y salir").clicked() {
                    choice = Some(1);
                }
                if ui.button("Salir sin guardar").clicked() {
                    choice = Some(2);
                }
                if ui.button("Cancelar").clicked() {
                    choice = Some(0);
                }
            });
        });
        match choice {
            Some(1) => match self.save_all() {
                Ok(_) => self.close(ctx),
                Err(e) => {
                    self.status.error(e);
                    self.quit_dialog = false;
                }
            },
            Some(2) => self.close(ctx),
            Some(_) => self.quit_dialog = false,
            None => {}
        }
    }

    fn close(&mut self, ctx: &egui::Context) {
        self.quit_dialog = false;
        self.allow_close = true;
        self.runner.stop();
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    fn capture(&mut self, ctx: &egui::Context) {
        let Some(cap) = &mut self.capture else {
            return;
        };
        ctx.request_repaint();
        if cap.done.load(Ordering::Relaxed) {
            self.capture = None;
            self.close(ctx);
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
}

impl eframe::App for IdeApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.frame += 1;
        self.tick();
        self.watch_console();
        self.shortcuts(&ctx);
        if self.autorun && self.frame >= 3 {
            self.autorun = false;
            self.run(None);
        }
        if let Some(scene) = self.maps.run_request.take() {
            self.run(Some(scene));
        }
        // Mientras el juego corre, revisar a menudo si terminó.
        if self.runner.is_running() {
            ctx.request_repaint_after(Duration::from_millis(500));
        } else {
            ctx.request_repaint_after(Duration::from_secs(1));
        }

        self.top_bar(ui);
        self.status_bar(ui);
        self.console(ui);
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let root = self.root.clone();
            match self.tab {
                Tab::Code => self.code.ui(ui, &root, &self.files, &mut self.status),
                Tab::Sprites => self.sprites.ui(ui, &root, &self.files, &mut self.status),
                Tab::Maps => self.maps.ui(ui, &root, &self.files, &mut self.status),
            }
        });
        self.quit_dialog(&ctx);
        self.capture(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.runner.stop();
    }
}
