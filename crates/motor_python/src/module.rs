//! Módulo nativo `_motor`: lo que el módulo `motor` de Python reexporta.

use pyo3::prelude::*;

use crate::api::{AudioApi, CameraApi, DrawApi, GameApi, InputApi, SceneApi, TimeApi};
use crate::entity::PyEntity;
use crate::vec2::PyVec2;

/// Nombres y valores de las teclas (para crear la clase `Key`).
#[pyfunction]
fn _key_names() -> Vec<(String, String)> {
    crate::keys::key_names()
}

/// ¿Se están ejecutando scripts en una llamada vigilada? (Para el vigilante
/// de bucles infinitos.)
#[pyfunction]
fn _scripts_running() -> bool {
    crate::watchdog::scripts_running()
}

/// Registra clases, objetos globales y funciones en el módulo.
pub(crate) fn init(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PyVec2>()?;
    m.add_class::<PyEntity>()?;
    m.add("Input", InputApi)?;
    m.add("Draw", DrawApi)?;
    m.add("Camera", CameraApi)?;
    m.add("Scene", SceneApi)?;
    m.add("Time", TimeApi)?;
    m.add("Audio", AudioApi)?;
    m.add("Game", GameApi)?;
    m.add_function(wrap_pyfunction!(_key_names, m)?)?;
    m.add_function(wrap_pyfunction!(_scripts_running, m)?)?;
    Ok(())
}
