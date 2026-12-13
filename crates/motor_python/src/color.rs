//! Colores desde Python: `"#ff8800"`, `"rojo"`/`"red"`, `(255, 136, 0)` o
//! `(1.0, 0.5, 0.0)`.

use motor_core::Color;
use pyo3::exceptions::{PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyString};

use crate::vec2::describe;

/// Colores con nombre (en español y en inglés).
const NAMED: &[(&str, &str, &str)] = &[
    ("blanco", "white", "#ffffff"),
    ("negro", "black", "#000000"),
    ("gris", "gray", "#808080"),
    ("rojo", "red", "#e53935"),
    ("verde", "green", "#43a047"),
    ("azul", "blue", "#1e88e5"),
    ("amarillo", "yellow", "#fdd835"),
    ("naranja", "orange", "#fb8c00"),
    ("morado", "purple", "#8e24aa"),
    ("rosa", "pink", "#f06292"),
    ("cian", "cyan", "#00bcd4"),
    ("marron", "brown", "#795548"),
    ("transparente", "transparent", "#00000000"),
];

/// Un color recibido desde Python.
#[derive(Debug, Clone, Copy)]
pub struct PyColor(pub Color);

/// Interpreta un texto: `#rrggbb`, `#rrggbbaa` o un nombre.
pub(crate) fn parse_color_str(s: &str) -> Option<Color> {
    let lower = s.trim().to_lowercase();
    let hex = NAMED
        .iter()
        .find(|(es, en, _)| *es == lower || *en == lower)
        .map_or(lower.as_str(), |(_, _, hex)| hex);
    Color::from_hex(hex)
}

impl<'py> FromPyObject<'_, 'py> for PyColor {
    type Error = PyErr;

    fn extract(obj: Borrowed<'_, 'py, PyAny>) -> PyResult<Self> {
        if let Ok(s) = obj.cast::<PyString>() {
            let s = s.to_str()?;
            return parse_color_str(s).map(PyColor).ok_or_else(|| {
                PyValueError::new_err(format!(
                    "color no válido: '{s}'. Usa \"#rrggbb\", un nombre (\"rojo\", \"azul\"...) o (r, g, b)"
                ))
            });
        }
        if let Ok(items) = obj.extract::<Vec<Bound<'py, PyAny>>>()
            && (items.len() == 3 || items.len() == 4)
        {
            // Enteros: 0..255. Decimales: 0..1.
            let all_ints = items
                .iter()
                .all(|i| i.is_instance_of::<pyo3::types::PyInt>());
            let mut c = [1.0f32; 4];
            for (slot, item) in c.iter_mut().zip(&items) {
                let v: f64 = item.extract()?;
                *slot = if all_ints { v / 255.0 } else { v }.clamp(0.0, 1.0) as f32;
            }
            return Ok(PyColor(Color::srgb(c[0], c[1], c[2]).with_alpha(c[3])));
        }
        Err(PyTypeError::new_err(format!(
            "se esperaba un color (\"#rrggbb\", \"rojo\" o (r, g, b)), pero llegó {}",
            describe(&obj)
        )))
    }
}

/// Color en texto `#rrggbb` (o `#rrggbbaa` si es transparente).
pub(crate) fn to_hex(c: Color) -> String {
    let [r, g, b, a] = c.to_srgba_u8();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}
