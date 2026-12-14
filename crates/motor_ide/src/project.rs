//! Archivos del proyecto abierto.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// Lo que hay en la carpeta del proyecto, con rutas relativas (`scripts/a.py`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ProjectFiles {
    /// Título de `proyecto.json`.
    pub title: String,
    /// Escena inicial de `proyecto.json`.
    pub start_scene: String,
    /// `scripts/**/*.py`
    pub scripts: Vec<String>,
    /// `imagenes/**/*.png`
    pub images: Vec<String>,
    /// `escenas/**/*.json`
    pub scenes: Vec<String>,
    /// Nombres de los prefabs (`prefabs/limo.json` → `limo`).
    pub prefabs: Vec<String>,
    /// Modo aula: módulos de Python que se pueden importar (`None`: todos).
    pub allowed_modules: Option<Vec<String>>,
}

impl ProjectFiles {
    /// Lee la carpeta del proyecto.
    pub fn scan(root: &Path) -> Self {
        let config: Value = std::fs::read_to_string(root.join("proyecto.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        let text = |k: &str| {
            config
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned()
        };
        Self {
            title: text("titulo"),
            start_scene: text("escena"),
            scripts: list(root, "scripts", "py"),
            images: list(root, "imagenes", "png"),
            scenes: list(root, "escenas", "json"),
            prefabs: list(root, "prefabs", "json")
                .into_iter()
                .map(|p| {
                    p.trim_start_matches("prefabs/")
                        .trim_end_matches(".json")
                        .to_owned()
                })
                .collect(),
            allowed_modules: config
                .pointer("/aula/modulos")
                .and_then(Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                }),
        }
    }
}

/// Archivos con extensión `ext` dentro de `root/dir` (recursivo), ordenados.
pub fn list(root: &Path, dir: &str, ext: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut pending = vec![root.join(dir)];
    while let Some(d) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let path = e.path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case(ext))
                && let Some(rel) = relative(root, &path)
            {
                out.push(rel);
            }
        }
    }
    out.sort();
    out
}

/// Ruta relativa a `root` con `/` como separador.
pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let rel = path.strip_prefix(root).ok()?;
    Some(
        rel.components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/"),
    )
}

/// Ruta completa de un archivo del proyecto.
pub fn full(root: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(root.to_path_buf(), |p, part| p.join(part))
}

/// Tamaño de cuadro con el que se usa una imagen, buscando en prefabs y escenas
/// (`"cuadro"` de un sprite o `"tile"` de un tilemap).
pub fn frame_size_for(root: &Path, image: &str) -> Option<[u32; 2]> {
    let files = list(root, "prefabs", "json")
        .into_iter()
        .chain(list(root, "escenas", "json"));
    for rel in files {
        let Ok(text) = std::fs::read_to_string(full(root, &rel)) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if let Some(size) = find_frame(&value, image) {
            return Some(size);
        }
    }
    None
}

fn find_frame(value: &Value, image: &str) -> Option<[u32; 2]> {
    match value {
        Value::Object(map) => {
            if map.get("imagen").and_then(Value::as_str) == Some(image)
                && let Some(size) = map.get("cuadro").or_else(|| map.get("tile")).and_then(pair)
            {
                return Some(size);
            }
            map.values().find_map(|v| find_frame(v, image))
        }
        Value::Array(items) => items.iter().find_map(|v| find_frame(v, image)),
        _ => None,
    }
}

fn pair(v: &Value) -> Option<[u32; 2]> {
    let a = v.as_array()?;
    Some([a.first()?.as_u64()? as u32, a.get(1)?.as_u64()? as u32])
}

/// Cómo dibujar un prefab en el editor de mapas.
#[derive(Debug, Clone, PartialEq)]
pub enum PrefabLook {
    /// Un trozo de imagen: (imagen, cuadro o imagen entera).
    Image {
        /// Ruta de la imagen.
        image: String,
        /// Tamaño del primer cuadro (si es una hoja).
        frame: Option<[u32; 2]>,
    },
    /// Una forma de color (`sprite` sin imagen).
    Color([u8; 4]),
    /// No tiene sprite.
    Nothing,
}

/// Lee el sprite de un prefab (sigue `"prefab": "base"` si hace falta).
pub fn prefab_look(root: &Path, name: &str) -> PrefabLook {
    let mut name = name.to_owned();
    for _ in 0..8 {
        let Some(value) = std::fs::read_to_string(full(root, &format!("prefabs/{name}.json")))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        else {
            return PrefabLook::Nothing;
        };
        if let Some(sprite) = value.pointer("/componentes/sprite") {
            if let Some(image) = sprite.get("imagen").and_then(Value::as_str) {
                return PrefabLook::Image {
                    image: image.to_owned(),
                    frame: sprite.get("cuadro").and_then(pair),
                };
            }
            let color = sprite
                .get("color")
                .and_then(Value::as_str)
                .and_then(parse_hex)
                .unwrap_or([255, 255, 255, 255]);
            return PrefabLook::Color(color);
        }
        match value.get("prefab").and_then(Value::as_str) {
            Some(base) => name = base.to_owned(),
            None => return PrefabLook::Nothing,
        }
    }
    PrefabLook::Nothing
}

/// `#rrggbb` o `#rrggbbaa`.
pub fn parse_hex(s: &str) -> Option<[u8; 4]> {
    let h = s.strip_prefix('#')?;
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    match h.len() {
        6 => Some([byte(0)?, byte(2)?, byte(4)?, 255]),
        8 => Some([byte(0)?, byte(2)?, byte(4)?, byte(6)?]),
        _ => None,
    }
}

/// `[r, g, b, a]` → `#rrggbb` (o `#rrggbbaa` si no es opaco).
pub fn to_hex(c: [u8; 4]) -> String {
    if c[3] == 255 {
        format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
    } else {
        format!("#{:02x}{:02x}{:02x}{:02x}", c[0], c[1], c[2], c[3])
    }
}

/// Nombre de clase de Python a partir de un nombre de archivo: `enemigo_rapido` → `EnemigoRapido`.
pub fn class_name(file_stem: &str) -> String {
    file_stem
        .split(['_', '-', ' '])
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            c.next()
                .map(|f| f.to_uppercase().chain(c).collect::<String>())
                .unwrap_or_default()
        })
        .collect()
}

/// ¿Sirve como nombre de archivo de script/imagen/escena? (letras, números y `_`).
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
        && !name.starts_with(|c: char| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lee_el_proyecto() {
        let root = std::env::temp_dir()
            .join("motor_ide_pruebas")
            .join("proyecto");
        let _ = std::fs::remove_dir_all(&root);
        for (rel, text) in [
            (
                "proyecto.json",
                r#"{ "titulo": "Prueba", "escena": "escenas/a.json" }"#,
            ),
            ("scripts/b.py", ""),
            ("scripts/sub/a.py", ""),
            ("imagenes/heroe.png", ""),
            (
                "escenas/a.json",
                r#"{ "tilemap": { "imagen": "imagenes/t.png", "tile": [8, 8] } }"#,
            ),
            (
                "prefabs/base.json",
                r##"{ "componentes": { "sprite": { "color": "#ff0000", "tamano": [8, 8] } } }"##,
            ),
            ("prefabs/hijo.json", r#"{ "prefab": "base" }"#),
            (
                "prefabs/heroe.json",
                r#"{ "componentes": { "sprite": { "imagen": "imagenes/heroe.png", "cuadro": [16, 24] } } }"#,
            ),
        ] {
            let path = full(&root, rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let files = ProjectFiles::scan(&root);
        assert_eq!(files.title, "Prueba");
        assert_eq!(files.start_scene, "escenas/a.json");
        assert_eq!(files.scripts, ["scripts/b.py", "scripts/sub/a.py"]);
        assert_eq!(files.prefabs, ["base", "heroe", "hijo"]);
        assert_eq!(frame_size_for(&root, "imagenes/heroe.png"), Some([16, 24]));
        assert_eq!(frame_size_for(&root, "imagenes/t.png"), Some([8, 8]));
        assert_eq!(frame_size_for(&root, "imagenes/otra.png"), None);
        assert_eq!(
            prefab_look(&root, "hijo"),
            PrefabLook::Color([255, 0, 0, 255])
        );
        assert_eq!(
            prefab_look(&root, "heroe"),
            PrefabLook::Image {
                image: "imagenes/heroe.png".to_owned(),
                frame: Some([16, 24])
            }
        );
        assert_eq!(prefab_look(&root, "no_existe"), PrefabLook::Nothing);
    }

    #[test]
    fn nombres() {
        assert_eq!(class_name("enemigo_rapido"), "EnemigoRapido");
        assert_eq!(class_name("jugador"), "Jugador");
        assert!(valid_name("nivel_2"));
        assert!(!valid_name("2nivel"));
        assert!(!valid_name("a b"));
        assert!(!valid_name(""));
        assert_eq!(parse_hex("#ff8000"), Some([255, 128, 0, 255]));
        assert_eq!(to_hex([255, 128, 0, 255]), "#ff8000");
        assert_eq!(to_hex([1, 2, 3, 4]), "#01020304");
    }
}
