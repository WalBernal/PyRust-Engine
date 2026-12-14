//! IDE del motor (prototipo): una sola ventana para hacer el juego entero.
//!
//! - **Código**: editor de Python con resaltado, números de línea, sangría
//!   automática y salto a la línea de un error.
//! - **Sprites**: editor de *pixel art* con paleta, herramientas, hojas de
//!   cuadros y vista previa animada.
//! - **Mapas**: pinta el tilemap de una escena con su leyenda (tiles y prefabs).
//! - **Ejecutar** (F5): guarda todo y lanza el juego con `motor run`. Mientras
//!   corre, cada vez que guardas el juego se actualiza (recarga en caliente).
//!
//! La idea es la de las "consolas de fantasía" (todo en un sitio), pero para
//! juegos de cualquier resolución y con el motor completo detrás.

mod app;
mod code;
mod highlight;
mod history;
mod json_fmt;
mod maps;
mod pixels;
mod project;
mod runner;
mod sprites;
mod status;
mod theme;
mod tilemap;

use std::path::PathBuf;

/// Qué abrir.
#[derive(Debug, Clone)]
pub struct IdeOptions {
    /// Carpeta del proyecto (con `proyecto.json`).
    pub project: PathBuf,
    /// Archivo a abrir al empezar (relativo al proyecto), si se quiere.
    pub open: Option<String>,
    /// Ejecutable `motor` con el que se lanza el juego (`motor run`).
    pub motor_exe: PathBuf,
}

/// Abre la ventana del IDE y no vuelve hasta que se cierra.
pub fn run_ide(mut options: IdeOptions) -> Result<(), String> {
    options.project = std::path::absolute(&options.project).map_err(|e| e.to_string())?;
    let title = project::ProjectFiles::scan(&options.project).title;
    let native = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(if title.is_empty() {
                "Motor IDE".to_owned()
            } else {
                format!("{title} — Motor IDE")
            })
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Motor IDE",
        native,
        Box::new(move |cc| Ok(Box::new(app::IdeApp::new(cc, options)))),
    )
    .map_err(|e| format!("no se pudo abrir la ventana del IDE: {e}"))
}
