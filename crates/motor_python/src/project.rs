//! Proyecto de juego en Python: una carpeta con `proyecto.json`, escenas,
//! prefabs, scripts e imágenes.
//!
//! ```json
//! {
//!   "titulo": "Mi juego",
//!   "ventana": [1280, 720],
//!   "escena": "escenas/principal.json",
//!   "camara": { "alto": 360 },
//!   "pixel_art": true,
//!   "gravedad": [0, 0]
//! }
//! ```

use std::fmt;
use std::path::{Path, PathBuf};

use motor_render::Camera2D;
use motor_runtime::{AppConfig, RunError};
use serde::Deserialize;

use crate::host::PythonGame;

/// Nombre del archivo de configuración del proyecto.
pub const PROJECT_FILE: &str = "proyecto.json";

/// Configuración de un proyecto (`proyecto.json`).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Project {
    /// Título de la ventana.
    #[serde(rename = "titulo", default = "default_title")]
    pub title: String,
    /// Tamaño inicial de la ventana.
    #[serde(rename = "ventana", default = "default_window")]
    pub window: [u32; 2],
    /// Escena con la que empieza el juego.
    #[serde(rename = "escena")]
    pub scene: String,
    /// Qué parte del mundo se ve.
    #[serde(rename = "camara", default)]
    pub camera: Option<CameraDef>,
    /// Imágenes nítidas (sin suavizar) y cámara ajustada a los píxeles.
    #[serde(default)]
    pub pixel_art: bool,
    /// Gravedad en unidades por segundo² (por defecto `[0, -980]`).
    #[serde(rename = "gravedad", default = "default_gravity")]
    pub gravity: [f32; 2],
    /// Unidades del mundo que equivalen a "un metro" para la física.
    #[serde(rename = "unidad_fisica", default = "default_unit")]
    pub physics_unit: f32,
    /// Color de fondo por defecto (`"#rrggbb"`).
    #[serde(rename = "fondo", default)]
    pub background: Option<String>,
    /// Sincronización vertical.
    #[serde(default = "yes")]
    pub vsync: bool,
    /// Cómo ayuda un asistente de IA conectado al proyecto (`motor mcp`).
    #[serde(rename = "asistente", default)]
    pub assistant: AssistantMode,
    /// Modo aula: límites para los scripts de los alumnos.
    #[serde(rename = "aula", default)]
    pub classroom: Option<Classroom>,
    /// Carpeta del proyecto (no se lee del JSON).
    #[serde(skip)]
    pub root: PathBuf,
}

/// Cómo ayuda un asistente de IA (`"asistente"` en `proyecto.json`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum AssistantMode {
    /// Puede leer, cambiar y ejecutar todo el proyecto.
    #[default]
    #[serde(rename = "libre")]
    Free,
    /// Modo docente: explica y da pistas, pero no cambia archivos.
    #[serde(rename = "pistas")]
    Hints,
}

/// Modo aula (`"aula"` en `proyecto.json`):
///
/// ```json
/// "aula": { "tiempo_maximo": 1, "modulos": ["math", "random"] }
/// ```
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Classroom {
    /// Segundos que pueden tardar los scripts en un cuadro antes de cortarlos
    /// (un bucle infinito). Sin modo aula, el límite es de 5 s.
    #[serde(rename = "tiempo_maximo", default = "default_classroom_limit")]
    pub time_limit: f32,
    /// Módulos de Python que se pueden importar (además de `motor` y los
    /// scripts del proyecto). Sin la lista, todos.
    #[serde(rename = "modulos", default)]
    pub modules: Option<Vec<String>>,
}

fn default_classroom_limit() -> f32 {
    2.0
}

impl Project {
    /// Segundos que pueden tardar los scripts en un cuadro.
    pub fn time_limit(&self) -> f32 {
        self.classroom
            .as_ref()
            .map_or(5.0, |c| c.time_limit.max(0.05))
    }
}

/// Cámara del proyecto: `{ "alto": 360 }` (siempre se ven 360 unidades de
/// alto) o `{ "ancho": 640, "alto": 360 }` (siempre se ve al menos ese área).
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CameraDef {
    /// Ancho visible en unidades del mundo.
    #[serde(rename = "ancho", default)]
    pub width: Option<f32>,
    /// Alto visible en unidades del mundo.
    #[serde(rename = "alto", default)]
    pub height: Option<f32>,
    /// Acercamiento inicial.
    #[serde(default)]
    pub zoom: Option<f32>,
}

fn default_title() -> String {
    "Juego".to_owned()
}

fn default_window() -> [u32; 2] {
    [1280, 720]
}

fn default_gravity() -> [f32; 2] {
    [0.0, -980.0]
}

fn default_unit() -> f32 {
    32.0
}

fn yes() -> bool {
    true
}

/// Error al leer un proyecto.
#[derive(Debug)]
pub enum ProjectError {
    /// No existe `proyecto.json` en la carpeta.
    NotFound(PathBuf),
    /// No se pudo leer el archivo.
    Io(PathBuf, std::io::Error),
    /// El JSON no es válido.
    Invalid(PathBuf, String),
}

impl fmt::Display for ProjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(dir) => write!(
                f,
                "{} no es un proyecto: falta {PROJECT_FILE} (créalo con `motor new`)",
                dir.display()
            ),
            Self::Io(path, e) => write!(f, "no se pudo leer {}: {e}", path.display()),
            Self::Invalid(path, e) => write!(f, "{}: {e}", path.display()),
        }
    }
}

impl std::error::Error for ProjectError {}

impl Project {
    /// Lee `proyecto.json` de una carpeta.
    pub fn load(dir: impl AsRef<Path>) -> Result<Self, ProjectError> {
        let dir = std::path::absolute(dir.as_ref()).unwrap_or_else(|_| dir.as_ref().to_owned());
        let file = dir.join(PROJECT_FILE);
        if !file.is_file() {
            return Err(ProjectError::NotFound(dir));
        }
        let text = std::fs::read_to_string(&file).map_err(|e| ProjectError::Io(file.clone(), e))?;
        Self::from_json(&text, &dir).map_err(|e| ProjectError::Invalid(file, e))
    }

    /// Lee la configuración desde texto JSON; `root` es la carpeta del proyecto.
    pub fn from_json(text: &str, root: &Path) -> Result<Self, String> {
        let mut project: Project = serde_json::from_str(text).map_err(|e| e.to_string())?;
        project.root = root.to_owned();
        Ok(project)
    }

    /// Configuración de la ventana y el bucle.
    pub fn app_config(&self, hot_reload: bool) -> AppConfig {
        let mut camera = match self.camera {
            Some(CameraDef {
                width: Some(w),
                height: Some(h),
                ..
            }) => Camera2D::fit(w, h),
            Some(CameraDef {
                height: Some(h), ..
            }) => Camera2D::fixed_height(h),
            Some(CameraDef { width: Some(w), .. }) => {
                let [ww, wh] = self.window;
                Camera2D::fit(w, w * wh as f32 / ww.max(1) as f32)
            }
            _ => Camera2D::default(),
        };
        if let Some(z) = self.camera.and_then(|c| c.zoom) {
            camera.zoom = z;
        }
        AppConfig::new(self.title.clone())
            .with_size(self.window[0], self.window[1])
            .with_vsync(self.vsync)
            .with_camera(camera)
            .with_assets(self.root.clone())
            .with_hot_reload(hot_reload)
    }
}

/// Abre la ventana y ejecuta el proyecto hasta que se cierre.
pub fn run_project(project: Project, hot_reload: bool) -> Result<(), RunError> {
    let config = project.app_config(hot_reload);
    run_project_with(project, config)
}

/// Como [`run_project`], con una configuración ya preparada (por ejemplo,
/// `project.app_config(true).with_profile(true)` para medir el rendimiento).
pub fn run_project_with(project: Project, config: AppConfig) -> Result<(), RunError> {
    // Python se arranca ya, antes de que el motor empiece a leer órdenes del
    // IDE por la entrada estándar: al arrancar, Python consulta esa entrada y,
    // en Windows, esa consulta espera a que termine una lectura en marcha (con
    // el IDE, nunca). Si falla, el error se muestra al empezar el juego.
    let _ = crate::init_python();
    motor_runtime::run(config, PythonGame::new(project))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_la_configuracion() {
        let p = Project::from_json(
            r#"{ "titulo": "X", "escena": "a.json", "camara": { "alto": 240 }, "gravedad": [0, 0] }"#,
            Path::new("."),
        )
        .unwrap();
        assert_eq!(p.title, "X");
        assert_eq!(p.gravity, [0.0, 0.0]);
        assert_eq!(p.window, [1280, 720]);
        assert_eq!(p.assistant, AssistantMode::Free);
        let hints = Project::from_json(
            r#"{ "escena": "a.json", "asistente": "pistas" }"#,
            Path::new("."),
        );
        assert_eq!(hints.unwrap().assistant, AssistantMode::Hints);
        let config = p.app_config(true);
        assert_eq!(
            config.camera.scaling,
            motor_render::Scaling::FixedHeight(240.0)
        );

        let err = Project::from_json(r#"{ "escena": "a.json", "titulos": "X" }"#, Path::new("."))
            .unwrap_err();
        assert!(err.contains("titulos"), "{err}");
        let err = Project::from_json(r#"{ "titulo": "X" }"#, Path::new(".")).unwrap_err();
        assert!(err.contains("escena"), "{err}");
    }
}
