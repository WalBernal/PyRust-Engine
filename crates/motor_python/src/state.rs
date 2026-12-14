//! Estado compartido entre el motor y las funciones que llama Python.
//!
//! Las funciones de Python (`Input.key_down`, `entity.position`...) necesitan
//! el [`Context`] del cuadro actual. El motor lo presta solo mientras llama a
//! los scripts: [`enter`] lo coloca en una variable de hilo "con ámbito"
//! (`scoped-tls`) y [`with_ctx`] lo usa. Fuera de ese ámbito (por ejemplo, al
//! importar un módulo) las funciones devuelven un error claro en vez de fallar.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;

use motor_core::math::Rect;
use motor_runtime::Context;
use motor_scene::Entity;
use pyo3::exceptions::PyRuntimeError;
use pyo3::prelude::*;
use scoped_tls_hkt::scoped_thread_local;
use serde_json::{Map, Value};

scoped_thread_local!(static mut CTX: Context);

/// Presta `ctx` a las funciones de Python mientras se ejecuta `f`.
pub(crate) fn enter<R>(ctx: &mut Context, f: impl FnOnce() -> R) -> R {
    CTX.set(ctx, f)
}

/// Usa el contexto prestado. Error de Python si no hay ninguno.
pub(crate) fn with_ctx<R>(f: impl FnOnce(&mut Context) -> R) -> PyResult<R> {
    if !CTX.is_set() {
        return Err(PyRuntimeError::new_err(
            "el motor no está disponible aquí: usa estas funciones dentro de los métodos \
             del script (on_start, on_update...), no al importar el módulo",
        ));
    }
    Ok(CTX.with(f))
}

/// Componente: script indicado en JSON (`"script": "jugador.Jugador"`),
/// aún sin crear.
#[derive(Debug, Clone)]
pub(crate) struct ScriptSpec {
    /// `"modulo.Clase"` o solo `"modulo"`.
    pub class: String,
    /// Valores iniciales de los campos del script.
    pub fields: Map<String, Value>,
}

/// Métodos que define un script (para no llamar a los que no existen).
pub(crate) mod hooks {
    pub const START: u32 = 1;
    pub const UPDATE: u32 = 1 << 1;
    pub const FIXED_UPDATE: u32 = 1 << 2;
    pub const COLLISION: u32 = 1 << 3;
    pub const COLLISION_END: u32 = 1 << 4;
    pub const DESTROY: u32 = 1 << 5;
}

/// Componente: instancia de Python de un script.
pub(crate) struct ScriptInstance {
    pub obj: Py<PyAny>,
    pub hooks: u32,
    pub started: bool,
    /// Nombre de la clase (para el profiler).
    pub class_name: Arc<str>,
}

/// Componente: entidades que tocaba en el paso anterior (para detectar
/// el principio y el final de cada colisión).
#[derive(Debug, Default)]
pub(crate) struct Contacts(pub Vec<Entity>);

/// Componente: marcada para destruir al final de la fase actual.
#[derive(Debug)]
pub(crate) struct Doomed;

/// Seguimiento de la cámara.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Follow {
    pub entity: Entity,
    /// Rapidez con la que la cámara alcanza al objetivo (0 = al instante).
    pub speed: f32,
}

/// Información de la escena actual.
#[derive(Debug, Default, Clone)]
pub(crate) struct SceneInfo {
    pub path: Option<String>,
    pub name: String,
    pub properties: Map<String, Value>,
    pub bounds: Option<Rect>,
}

/// Estado que pueden modificar las funciones de Python.
#[derive(Debug, Default)]
pub(crate) struct Shared {
    /// Escena que se cargará al terminar el cuadro.
    pub pending_scene: Option<String>,
    /// Entidades a destruir al terminar la fase actual.
    pub doomed: Vec<Entity>,
    pub follow: Option<Follow>,
    pub camera_bounds: Option<Rect>,
    pub scene: SceneInfo,
    /// Pausa pedida por el juego (`Game.paused = True`).
    pub user_paused: bool,
    /// Carpeta del proyecto.
    pub root: PathBuf,
}

thread_local! {
    static SHARED: RefCell<Shared> = RefCell::new(Shared::default());
}

/// Accede al estado compartido.
pub(crate) fn shared<R>(f: impl FnOnce(&mut Shared) -> R) -> R {
    SHARED.with_borrow_mut(f)
}

/// Vacía el estado compartido (al empezar un juego nuevo).
pub(crate) fn reset_shared(root: PathBuf) {
    shared(|s| {
        *s = Shared {
            root,
            ..Shared::default()
        };
    });
}
