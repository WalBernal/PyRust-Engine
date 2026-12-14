//! Revisar scripts sin ejecutarlos (para el IDE): errores de sintaxis y sangría.

use pyo3::prelude::*;

/// Un error encontrado al compilar un script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyntaxIssue {
    /// Línea (desde 1).
    pub line: usize,
    /// Columna (desde 1; 0 si Python no la sabe).
    pub column: usize,
    /// Explicación en español (si se conoce la traducción).
    pub message: String,
}

/// Compila `source` como si fuera el archivo `filename`, **sin ejecutarlo**.
///
/// Devuelve `Ok(None)` si está bien, `Ok(Some(error))` si Python no lo
/// entiende, y `Err` si no se pudo arrancar Python.
pub fn check_syntax(source: &str, filename: &str) -> Result<Option<SyntaxIssue>, String> {
    crate::init_python().map_err(|e| e.to_string())?;
    Python::attach(|py| {
        let result = py
            .import("motor")?
            .call_method1("_check_source", (source, filename))?;
        if result.is_none() {
            return Ok(None);
        }
        let (line, column, message): (usize, usize, String) = result.extract()?;
        Ok(Some(SyntaxIssue {
            line,
            column,
            message,
        }))
    })
    .map_err(|e: PyErr| e.to_string())
}
