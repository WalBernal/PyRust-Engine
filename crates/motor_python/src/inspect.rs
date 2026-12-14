//! Mirar dentro de un juego en marcha sin ventana: para herramientas como el
//! servidor MCP (que un agente ejecute el juego y compruebe qué pasa) y para
//! pruebas.

use motor_runtime::{Context, KeyCode};
use motor_scene::{Entity, GlobalTransform, Name, Tags, Transform};
use pyo3::prelude::*;
use serde_json::{Map, Value};

use crate::state::ScriptInstance;

/// Lo que se sabe de una entidad en un momento del juego.
#[derive(Debug, Clone, PartialEq)]
pub struct EntityInfo {
    /// Identificador (cambia si la entidad se destruye y se crea otra).
    pub id: u64,
    /// Nombre (`"nombre"` en la escena), si tiene.
    pub name: Option<String>,
    /// Etiquetas.
    pub tags: Vec<String>,
    /// Posición en el mundo.
    pub position: [f32; 2],
    /// Rotación en grados.
    pub rotation: f32,
    /// Script (`modulo.Clase`), si tiene.
    pub script: Option<String>,
    /// Campos públicos del script (con sus valores actuales).
    pub fields: Map<String, Value>,
}

/// Teclas físicas para un nombre de tecla como los de Python (`"A"`,
/// `"SPACE"`, `"LEFT"`, `"DIGIT_1"`...).
pub fn key_codes(name: &str) -> Option<Vec<KeyCode>> {
    crate::keys::key_codes(name)
}

/// Desde ahora, `print()` no escribe en la salida estándar: las líneas se
/// guardan hasta que se recogen con [`take_prints`].
pub fn capture_prints() -> PyResult<()> {
    crate::init_python()?;
    Python::attach(|py| {
        py.import("motor")?.call_method0("_capture_prints")?;
        Ok(())
    })
}

/// Las líneas de `print()` desde la última vez (con [`capture_prints`] activo).
pub fn take_prints() -> Vec<String> {
    Python::attach(|py| {
        py.import("motor")
            .and_then(|m| m.call_method0("_take_prints"))
            .and_then(|r| r.extract())
            .unwrap_or_default()
    })
}

/// Todas las entidades del mundo con nombre, etiquetas o script (las demás,
/// como los tiles, no interesan para saber qué pasa en el juego).
pub fn entities(ctx: &Context) -> Vec<EntityInfo> {
    let mut out = Vec::new();
    let mut scripts = Vec::new();
    Python::attach(|py| {
        for (entity, transform) in ctx.world.query::<(Entity, &Transform)>().iter() {
            let name = ctx.world.get::<&Name>(entity).ok().map(|n| n.0.clone());
            let tags = ctx
                .world
                .get::<&Tags>(entity)
                .map(|t| t.0.clone())
                .unwrap_or_default();
            let script = ctx
                .world
                .get::<&ScriptInstance>(entity)
                .ok()
                .map(|s| s.obj.clone_ref(py));
            if name.is_none() && tags.is_empty() && script.is_none() {
                continue;
            }
            let global = ctx
                .world
                .get::<&GlobalTransform>(entity)
                .map(|g| g.0)
                .unwrap_or(*transform);
            scripts.push(script);
            out.push(EntityInfo {
                id: entity.to_bits().get(),
                name,
                tags,
                position: [global.position.x, global.position.y],
                rotation: global.rotation.to_degrees(),
                script: None,
                fields: Map::new(),
            });
        }
        let Ok(motor) = py.import("motor") else {
            return;
        };
        for (info, obj) in out.iter_mut().zip(scripts) {
            let Some(obj) = obj else { continue };
            if let Ok((class, fields)) = motor
                .call_method1("_script_info", (obj,))
                .and_then(|r| r.extract::<(String, String)>())
            {
                info.script = Some(class);
                info.fields = serde_json::from_str(&fields).unwrap_or_default();
            }
        }
    });
    out.sort_by_key(|e| e.id);
    out
}
