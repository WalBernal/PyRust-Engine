//! Preferencias del IDE que se recuerdan entre sesiones: proyectos recientes y
//! tema. Se guardan en `%APPDATA%\motor\ide.json` (Windows) o
//! `~/.config/motor/ide.json` (Linux).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// Cuántos proyectos recientes se recuerdan.
const MAX_RECENT: usize = 10;

/// Preferencias del IDE.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// Proyectos abiertos hace poco (el primero, el último).
    pub recent: Vec<PathBuf>,
    /// Tema claro.
    pub light: bool,
    /// Ya se mostró la guía de la primera vez.
    pub tour_done: bool,
    /// Carpeta donde se crean los proyectos nuevos (la última elegida).
    pub projects_dir: Option<PathBuf>,
    /// Tamaño de fuente del editor de código (`Ctrl+` / `Ctrl-`).
    pub code_size: f32,
    /// Mostrar barra de menús clásica opcional (`Archivo`, `Escena`, `Objetos`...).
    pub menu_bar: bool,
    /// Dónde se guarda (`None` = no se guarda, en las pruebas).
    path: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            recent: Vec::new(),
            light: false,
            tour_done: false,
            projects_dir: None,
            code_size: 15.0,
            menu_bar: false,
            path: None,
        }
    }
}

/// Archivo de configuración del usuario.
pub fn default_path() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
    }?;
    Some(base.join("motor").join("ide.json"))
}

impl Config {
    /// Lee la configuración de `path` (o la de por defecto si no existe).
    pub fn load(path: Option<PathBuf>) -> Self {
        let value: Value = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        let recent = value
            .get("recientes")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default();
        Self {
            recent,
            light: value.get("tema").and_then(Value::as_str) == Some("claro"),
            tour_done: value
                .get("guia_vista")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            projects_dir: value
                .get("carpeta_proyectos")
                .and_then(Value::as_str)
                .map(PathBuf::from),
            code_size: value
                .get("tamano_codigo")
                .and_then(Value::as_f64)
                .map_or(15.0, |v| (v as f32).clamp(10.0, 28.0)),
            menu_bar: value
                .get("barra_menu")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            path,
        }
    }

    /// Guarda (si tiene ruta). Los errores se ignoran: no es grave perderlo.
    pub fn save(&self) {
        let Some(path) = &self.path else {
            return;
        };
        let value = json!({
            "recientes": self.recent.iter().map(|p| p.to_string_lossy()).collect::<Vec<_>>(),
            "tema": if self.light { "claro" } else { "oscuro" },
            "guia_vista": self.tour_done,
            "carpeta_proyectos": self.projects_dir.as_ref().map(|p| p.to_string_lossy()),
            "tamano_codigo": self.code_size,
            "barra_menu": self.menu_bar,
        });
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(
            path,
            serde_json::to_string_pretty(&value).unwrap_or_default(),
        );
    }

    /// Apunta `project` como el más reciente.
    pub fn add_recent(&mut self, project: &Path) {
        self.recent.retain(|p| p != project);
        self.recent.insert(0, project.to_path_buf());
        self.recent.truncate(MAX_RECENT);
        self.save();
    }

    /// Quita los recientes que ya no existen.
    pub fn existing_recent(&self) -> Vec<PathBuf> {
        self.recent
            .iter()
            .filter(|p| p.join("proyecto.json").is_file())
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recuerda_recientes_y_tema() {
        let dir = std::env::temp_dir()
            .join("motor_ide_pruebas")
            .join(format!("config-{}", std::process::id()));
        let path = dir.join("ide.json");
        let mut c = Config::load(Some(path.clone()));
        assert!(c.recent.is_empty() && !c.light && !c.menu_bar);
        c.light = true;
        c.menu_bar = true;
        for i in 0..12 {
            c.add_recent(Path::new(&format!("/juegos/{i}")));
        }
        c.add_recent(Path::new("/juegos/5"));
        let c = Config::load(Some(path));
        assert!(c.light);
        assert!(c.menu_bar);
        assert_eq!(c.recent.len(), MAX_RECENT);
        assert_eq!(c.recent[0], PathBuf::from("/juegos/5"));
        assert_eq!(c.recent[1], PathBuf::from("/juegos/11"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
