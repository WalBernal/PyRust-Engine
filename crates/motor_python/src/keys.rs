//! Nombres de teclas y botones para Python (`Key.A`, `Key.SPACE`, `"left"`...).
//!
//! En Python las teclas son textos: `Key.SPACE == "SPACE"`. Así un alumno
//! puede escribir `Input.key_down("a")` o `Input.key_down(Key.A)`. Un nombre
//! puede corresponder a varias teclas físicas (`SHIFT` = cualquiera de los dos).

use motor_runtime::{KeyCode, MouseButton};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;

/// Nombres "especiales" (además de letras, números y F1..F12).
const SPECIAL: &[(&str, &[KeyCode])] = &[
    ("SPACE", &[KeyCode::Space]),
    ("ENTER", &[KeyCode::Enter, KeyCode::NumpadEnter]),
    ("ESCAPE", &[KeyCode::Escape]),
    ("TAB", &[KeyCode::Tab]),
    ("BACKSPACE", &[KeyCode::Backspace]),
    ("DELETE", &[KeyCode::Delete]),
    ("SHIFT", &[KeyCode::ShiftLeft, KeyCode::ShiftRight]),
    ("CTRL", &[KeyCode::ControlLeft, KeyCode::ControlRight]),
    ("ALT", &[KeyCode::AltLeft, KeyCode::AltRight]),
    ("UP", &[KeyCode::ArrowUp]),
    ("DOWN", &[KeyCode::ArrowDown]),
    ("LEFT", &[KeyCode::ArrowLeft]),
    ("RIGHT", &[KeyCode::ArrowRight]),
];

const LETTERS: [KeyCode; 26] = [
    KeyCode::KeyA,
    KeyCode::KeyB,
    KeyCode::KeyC,
    KeyCode::KeyD,
    KeyCode::KeyE,
    KeyCode::KeyF,
    KeyCode::KeyG,
    KeyCode::KeyH,
    KeyCode::KeyI,
    KeyCode::KeyJ,
    KeyCode::KeyK,
    KeyCode::KeyL,
    KeyCode::KeyM,
    KeyCode::KeyN,
    KeyCode::KeyO,
    KeyCode::KeyP,
    KeyCode::KeyQ,
    KeyCode::KeyR,
    KeyCode::KeyS,
    KeyCode::KeyT,
    KeyCode::KeyU,
    KeyCode::KeyV,
    KeyCode::KeyW,
    KeyCode::KeyX,
    KeyCode::KeyY,
    KeyCode::KeyZ,
];

const DIGITS: [(KeyCode, KeyCode); 10] = [
    (KeyCode::Digit0, KeyCode::Numpad0),
    (KeyCode::Digit1, KeyCode::Numpad1),
    (KeyCode::Digit2, KeyCode::Numpad2),
    (KeyCode::Digit3, KeyCode::Numpad3),
    (KeyCode::Digit4, KeyCode::Numpad4),
    (KeyCode::Digit5, KeyCode::Numpad5),
    (KeyCode::Digit6, KeyCode::Numpad6),
    (KeyCode::Digit7, KeyCode::Numpad7),
    (KeyCode::Digit8, KeyCode::Numpad8),
    (KeyCode::Digit9, KeyCode::Numpad9),
];

const FUNCTION: [KeyCode; 12] = [
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
    KeyCode::F10,
    KeyCode::F11,
    KeyCode::F12,
];

/// Teclas físicas que corresponden a un nombre (sin distinguir mayúsculas).
pub(crate) fn key_codes(name: &str) -> Option<Vec<KeyCode>> {
    let upper = name.trim().to_uppercase();
    if let Some((_, codes)) = SPECIAL.iter().find(|(n, _)| *n == upper) {
        return Some(codes.to_vec());
    }
    let mut chars = upper.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_uppercase() {
            return Some(vec![LETTERS[(c as u8 - b'A') as usize]]);
        }
        if let Some(d) = c.to_digit(10) {
            let (top, pad) = DIGITS[d as usize];
            return Some(vec![top, pad]);
        }
    }
    if let Some(d) = upper
        .strip_prefix("DIGIT")
        .and_then(|d| d.trim_start_matches('_').parse::<usize>().ok())
        && d < 10
    {
        let (top, pad) = DIGITS[d];
        return Some(vec![top, pad]);
    }
    if let Some(n) = upper
        .strip_prefix('F')
        .and_then(|n| n.parse::<usize>().ok())
        && (1..=12).contains(&n)
    {
        return Some(vec![FUNCTION[n - 1]]);
    }
    None
}

/// Como [`key_codes`], con un error amable si el nombre no existe.
pub(crate) fn key_codes_or_err(name: &str) -> PyResult<Vec<KeyCode>> {
    key_codes(name).ok_or_else(|| {
        PyValueError::new_err(format!(
            "tecla desconocida: '{name}'. Usa Key.A ... Key.Z, Key.SPACE, Key.UP, Key.DIGIT_1..."
        ))
    })
}

/// Todos los nombres de teclas, para crear la clase `Key` de Python.
pub(crate) fn key_names() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for c in 'A'..='Z' {
        out.push((c.to_string(), c.to_string()));
    }
    for d in 0..10 {
        out.push((format!("DIGIT_{d}"), d.to_string()));
    }
    for f in 1..=12 {
        out.push((format!("F{f}"), format!("F{f}")));
    }
    for (name, _) in SPECIAL {
        out.push(((*name).to_owned(), (*name).to_owned()));
    }
    out
}

/// Botón del ratón por nombre.
pub(crate) fn mouse_button(name: &str) -> PyResult<MouseButton> {
    match name.trim().to_uppercase().as_str() {
        "LEFT" => Ok(MouseButton::Left),
        "RIGHT" => Ok(MouseButton::Right),
        "MIDDLE" => Ok(MouseButton::Middle),
        _ => Err(PyValueError::new_err(format!(
            "botón desconocido: '{name}'. Usa Mouse.LEFT, Mouse.RIGHT o Mouse.MIDDLE"
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres_de_teclas() {
        assert_eq!(key_codes("a"), Some(vec![KeyCode::KeyA]));
        assert_eq!(key_codes("Space"), Some(vec![KeyCode::Space]));
        assert_eq!(
            key_codes("7"),
            Some(vec![KeyCode::Digit7, KeyCode::Numpad7])
        );
        assert_eq!(key_codes("DIGIT_7"), key_codes("7"));
        assert_eq!(key_codes("f5"), Some(vec![KeyCode::F5]));
        assert_eq!(key_codes("F13"), None);
        assert_eq!(key_codes("volar"), None);
        assert_eq!(key_codes("shift").map(|v| v.len()), Some(2));
        for (_, value) in key_names() {
            assert!(key_codes(&value).is_some(), "{value}");
        }
    }
}
