//! Dónde está el Python que lleva dentro el motor, para copiarlo junto a un
//! juego exportado y que funcione en ordenadores sin Python.

use std::path::PathBuf;

use pyo3::prelude::*;

/// El intérprete de Python que usa este proceso.
#[derive(Debug, Clone)]
pub struct PythonRuntime {
    /// Versión (mayor, menor): `(3, 13)`.
    pub version: (u32, u32),
    /// La biblioteca compartida (`python313.dll`, `libpython3.13.so.1.0`).
    /// Vacía si Python va enlazado de forma estática.
    pub library: PathBuf,
    /// Carpeta de la biblioteca estándar (`.../Lib`, `/usr/lib/python3.13`).
    pub stdlib: PathBuf,
    /// Carpeta base de la instalación.
    pub prefix: PathBuf,
}

/// Pregunta a Python dónde está instalado.
pub fn python_runtime() -> Result<PythonRuntime, String> {
    crate::init_python().map_err(|e| e.to_string())?;
    Python::attach(|py| {
        let (major, minor, library, stdlib, prefix): (u32, u32, String, String, String) = py
            .import("motor")?
            .call_method0("_runtime_info")?
            .extract()?;
        Ok(PythonRuntime {
            version: (major, minor),
            library: PathBuf::from(library),
            stdlib: PathBuf::from(stdlib),
            prefix: PathBuf::from(prefix),
        })
    })
    .map_err(|e: PyErr| e.to_string())
}
