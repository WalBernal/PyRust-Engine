//! IDE del motor: una sola ventana para hacer el juego entero.
//!
//! - **Bienvenida**: proyectos recientes y crear uno nuevo desde la plantilla.
//! - **Proyecto**: árbol con todos los archivos (crear, renombrar, borrar,
//!   arrastrar archivos desde fuera).
//! - **Código**: editor de Python (y JSON) que marca los errores mientras se
//!   escribe, completa la API del motor, busca y reemplaza y salta a las
//!   definiciones.
//! - **Sprites**: editor de *pixel art* con paleta, herramientas, hojas de
//!   cuadros y vista previa animada.
//! - **Mapas**: pinta el tilemap de una escena con su leyenda (tiles y prefabs).
//! - **Ejecutar** (F5): guarda todo, revisa el proyecto y lanza el juego con
//!   `motor run`. Mientras corre, cada vez que guardas el juego se actualiza.
//!
//! La idea es la de las "consolas de fantasía" (todo en un sitio), pero para
//! juegos de cualquier resolución y con el motor completo detrás.

mod agent;
pub mod api;
mod app;
mod audio_studio;
pub mod check;
mod code;
mod config;
mod dnd;
mod highlight;
mod history;
mod icons;
mod inspector;
pub mod journal;
pub mod json_fmt;
mod live;
mod maps;
mod missions;
mod perf;
mod pixels;
pub mod project;
mod recipes;
mod runner;
mod settings;
mod sprite_templates;
mod sprites;
mod status;
mod theme;
pub mod tilemap;
mod tree;
#[cfg(test)]
mod ui_tests;

use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use check::SyntaxChecker;

/// Crea un proyecto nuevo en una carpeta desde una plantilla (su `id`).
pub type ProjectCreator = Arc<dyn Fn(&Path, &str) -> Result<(), String> + Send + Sync>;

/// Una plantilla para empezar un proyecto (la elige la bienvenida).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateInfo {
    /// Nombre corto que recibe [`ProjectCreator`].
    pub id: String,
    /// Nombre para mostrar.
    pub title: String,
    /// Qué trae, en una línea.
    pub summary: String,
}

/// Qué abrir y con qué herramientas.
#[derive(Clone)]
pub struct IdeOptions {
    /// Carpeta del proyecto (con `proyecto.json`); `None` muestra la bienvenida.
    pub project: Option<PathBuf>,
    /// Archivo a abrir al empezar (relativo al proyecto), si se quiere.
    pub open: Option<String>,
    /// Ejecutable `motor` con el que se lanza el juego (`motor run`).
    pub motor_exe: PathBuf,
    /// Contenido de `motor.pyi` (la API para completar y revisar nombres).
    pub api_stub: String,
    /// Revisa la sintaxis de un script sin ejecutarlo.
    pub syntax_checker: Option<SyntaxChecker>,
    /// Crea proyectos nuevos desde la bienvenida.
    pub create_project: Option<ProjectCreator>,
    /// Plantillas para los proyectos nuevos (la primera es la de por defecto).
    pub templates: Vec<TemplateInfo>,
    /// Proyectos de ejemplo para abrir desde la bienvenida (los del paquete para clase).
    pub examples: Vec<PathBuf>,
    /// Archivo de preferencias (`None`: `MOTOR_IDE_CONFIG` o el del usuario).
    pub config_path: Option<PathBuf>,
}

/// Abre la ventana del IDE y no vuelve hasta que se cierra.
pub fn run_ide(mut options: IdeOptions) -> Result<(), String> {
    if let Some(p) = &options.project {
        options.project = Some(std::path::absolute(p).map_err(|e| e.to_string())?);
    }
    let native = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Py-Rust Engine")
            .with_icon(icons::window_icon())
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        // Las capturas de prueba siempre salen con el mismo tamaño.
        persist_window: std::env::var_os("MOTOR_SCREENSHOT").is_none(),
        ..Default::default()
    };
    eframe::run_native(
        "Py-Rust Engine",
        native,
        Box::new(move |cc| Ok(Box::new(app::IdeApp::new(cc, options)))),
    )
    .map_err(|e| format!("no se pudo abrir la ventana del IDE: {e}"))
}
