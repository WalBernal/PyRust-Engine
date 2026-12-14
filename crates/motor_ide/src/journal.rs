//! Registro de los cambios que hace un agente (el servidor MCP) en el proyecto.
//!
//! Antes de escribir un archivo, el agente guarda aquí cómo estaba. El IDE lee
//! el registro para mostrar en vivo qué cambió y permite deshacer cada cambio.
//!
//! Todo vive en `.motor/cambios/` dentro del proyecto (oculto en el árbol):
//! `registro.json` con la lista, un archivo `<id>.antes` por cambio y, al
//! deshacer, `<id>.deshecho` con lo que había en ese momento.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::project::full;

/// Carpeta del registro, relativa al proyecto.
pub const DIR: &str = ".motor/cambios";

/// Cambios que se conservan (los más antiguos se olvidan).
const MAX: usize = 100;

/// Un cambio del agente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    /// Número del cambio (creciente).
    pub id: u64,
    /// Cuándo se hizo (segundos desde 1970).
    pub time: u64,
    /// Archivo cambiado (relativo al proyecto).
    pub file: String,
    /// Qué se hizo, en pocas palabras.
    pub summary: String,
    /// ¿Existía el archivo antes? (si no, deshacer lo borra).
    pub existed: bool,
    /// ¿Ya se deshizo?
    pub undone: bool,
}

fn dir(root: &Path) -> PathBuf {
    full(root, DIR)
}

fn index_path(root: &Path) -> PathBuf {
    dir(root).join("registro.json")
}

fn before_path(root: &Path, id: u64) -> PathBuf {
    dir(root).join(format!("{id}.antes"))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn parse(v: &Value) -> Option<Change> {
    Some(Change {
        id: v.get("id")?.as_u64()?,
        time: v.get("hora").and_then(Value::as_u64).unwrap_or(0),
        file: v.get("archivo")?.as_str()?.to_owned(),
        summary: v
            .get("resumen")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        existed: v.get("existia").and_then(Value::as_bool).unwrap_or(true),
        undone: v.get("deshecho").and_then(Value::as_bool).unwrap_or(false),
    })
}

fn to_value(c: &Change) -> Value {
    json!({
        "id": c.id,
        "hora": c.time,
        "archivo": c.file,
        "resumen": c.summary,
        "existia": c.existed,
        "deshecho": c.undone,
    })
}

/// Todos los cambios registrados, del más antiguo al más reciente.
pub fn list(root: &Path) -> Vec<Change> {
    std::fs::read_to_string(index_path(root))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| {
            v.get("cambios")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(parse).collect())
        })
        .unwrap_or_default()
}

fn save(root: &Path, changes: &[Change]) -> Result<(), String> {
    let path = index_path(root);
    std::fs::create_dir_all(dir(root)).map_err(|e| e.to_string())?;
    let value = json!({ "cambios": changes.iter().map(to_value).collect::<Vec<_>>() });
    let text = serde_json::to_string_pretty(&value).map_err(|e| e.to_string())?;
    // Primero a un temporal: quien lea el registro nunca lo ve a medias.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

/// Momento de la última modificación del registro (para ver si hay novedades
/// sin leerlo entero).
pub fn stamp(root: &Path) -> Option<SystemTime> {
    std::fs::metadata(index_path(root))
        .and_then(|m| m.modified())
        .ok()
}

/// Apunta que se va a cambiar `rel` (guarda cómo está ahora). Se llama
/// **antes** de escribir el archivo. Devuelve el número del cambio.
pub fn record(root: &Path, rel: &str, summary: &str) -> Result<u64, String> {
    let mut changes = list(root);
    let id = changes.last().map_or(1, |c| c.id + 1);
    let current = full(root, rel);
    let existed = current.is_file();
    std::fs::create_dir_all(dir(root)).map_err(|e| e.to_string())?;
    if existed {
        std::fs::copy(&current, before_path(root, id))
            .map_err(|e| format!("no se pudo guardar una copia de {rel}: {e}"))?;
    }
    changes.push(Change {
        id,
        time: now(),
        file: rel.to_owned(),
        summary: summary.to_owned(),
        existed,
        undone: false,
    });
    if changes.len() > MAX {
        for old in changes.drain(..changes.len() - MAX) {
            let _ = std::fs::remove_file(before_path(root, old.id));
            let _ = std::fs::remove_file(dir(root).join(format!("{}.deshecho", old.id)));
        }
    }
    save(root, &changes)?;
    Ok(id)
}

/// Deja `change.file` como estaba antes del cambio `id`. Los cambios
/// posteriores al mismo archivo también quedan deshechos. Devuelve una
/// explicación de lo que se hizo.
pub fn undo(root: &Path, id: u64) -> Result<String, String> {
    let mut changes = list(root);
    let change = changes
        .iter()
        .find(|c| c.id == id)
        .cloned()
        .ok_or_else(|| format!("no hay ningún cambio número {id}"))?;
    if change.undone {
        return Err(format!("el cambio {id} ya estaba deshecho"));
    }
    let path = full(root, &change.file);
    // Por si acaso: cómo estaba justo antes de deshacer.
    if path.is_file() {
        let _ = std::fs::copy(&path, dir(root).join(format!("{id}.deshecho")));
    }
    if change.existed {
        let before = std::fs::read(before_path(root, id))
            .map_err(|e| format!("falta la copia del cambio {id}: {e}"))?;
        std::fs::write(&path, before).map_err(|e| format!("{}: {e}", change.file))?;
    } else if path.is_file() {
        std::fs::remove_file(&path).map_err(|e| format!("{}: {e}", change.file))?;
    }
    let mut later = 0;
    for c in &mut changes {
        if c.file == change.file && c.id >= id && !c.undone {
            c.undone = true;
            later += usize::from(c.id > id);
        }
    }
    save(root, &changes)?;
    let what = if change.existed {
        format!(
            "{} vuelve a estar como antes de «{}»",
            change.file, change.summary
        )
    } else {
        format!(
            "{} se borró (lo había creado «{}»)",
            change.file, change.summary
        )
    };
    Ok(if later > 0 {
        format!("{what}; también se deshicieron {later} cambio(s) posteriores al mismo archivo")
    } else {
        what
    })
}

/// El último cambio que todavía no se ha deshecho.
pub fn last_active(root: &Path) -> Option<Change> {
    list(root).into_iter().rev().find(|c| !c.undone)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registrar_y_deshacer() {
        let root = std::env::temp_dir()
            .join("motor_ide_pruebas")
            .join(format!("registro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("scripts")).unwrap();
        let file = root.join("scripts").join("a.py");
        std::fs::write(&file, "v1").unwrap();

        let a = record(&root, "scripts/a.py", "primera versión").unwrap();
        std::fs::write(&file, "v2").unwrap();
        let b = record(&root, "scripts/a.py", "segunda versión").unwrap();
        std::fs::write(&file, "v3").unwrap();
        let c = record(&root, "scripts/b.py", "script nuevo").unwrap();
        std::fs::write(root.join("scripts").join("b.py"), "nuevo").unwrap();
        assert_eq!((a, b, c), (1, 2, 3));
        assert!(stamp(&root).is_some());

        // Deshacer un archivo creado lo borra.
        undo(&root, c).unwrap();
        assert!(!root.join("scripts").join("b.py").exists());
        assert_eq!(last_active(&root).unwrap().id, b);

        // Deshacer el primero también deshace el segundo (mismo archivo).
        let msg = undo(&root, a).unwrap();
        assert!(msg.contains("1 cambio(s) posteriores"), "{msg}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "v1");
        assert!(list(&root).iter().all(|c| c.undone));
        assert!(undo(&root, a).is_err());
        assert!(last_active(&root).is_none());
        let _ = std::fs::remove_dir_all(root);
    }
}
