//! Mensaje de estado de la barra inferior ("Guardado", errores...).

use std::time::{Duration, Instant};

/// El último mensaje para el usuario.
#[derive(Debug, Default)]
pub struct Status {
    message: Option<(String, bool, Instant)>,
}

impl Status {
    /// Mensaje normal.
    pub fn ok(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), false, Instant::now()));
    }

    /// Mensaje de error.
    pub fn error(&mut self, text: impl Into<String>) {
        self.message = Some((text.into(), true, Instant::now()));
    }

    /// Aplica un resultado: el texto de `Ok` o el error.
    pub fn report(&mut self, result: Result<String, String>) {
        match result {
            Ok(t) => self.ok(t),
            Err(e) => self.error(e),
        }
    }

    /// El mensaje si es reciente (8 s; los errores, 20 s): (texto, ¿es error?).
    pub fn current(&self) -> Option<(&str, bool)> {
        let (text, error, at) = self.message.as_ref()?;
        let ttl = Duration::from_secs(if *error { 20 } else { 8 });
        (at.elapsed() < ttl).then_some((text.as_str(), *error))
    }
}
