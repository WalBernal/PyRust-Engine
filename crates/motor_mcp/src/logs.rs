//! Registro (`log`) que, además de escribir en la salida de errores, guarda
//! los mensajes para devolvérselos al agente.
//!
//! La salida estándar no se toca: en MCP es el canal de los mensajes JSON.

use std::io::Write;
use std::sync::Mutex;

use log::{Level, LevelFilter, Log, Metadata, Record};

static LINES: Mutex<Vec<(Level, String)>> = Mutex::new(Vec::new());

struct Capture;

impl Log for Capture {
    fn enabled(&self, meta: &Metadata<'_>) -> bool {
        // Del motor, lo informativo; de las bibliotecas, solo avisos y errores.
        if meta.target().starts_with("motor") {
            meta.level() <= Level::Info
        } else {
            meta.level() <= Level::Warn
        }
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let text = record.args().to_string();
        let _ = writeln!(
            std::io::stderr(),
            "[{} {}] {text}",
            record.level(),
            record.target()
        );
        if let Ok(mut lines) = LINES.lock() {
            lines.push((record.level(), text));
        }
    }

    fn flush(&self) {}
}

/// Instala el registro (si ya había otro, no hace nada).
pub fn install() {
    if log::set_boxed_logger(Box::new(Capture)).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
}

/// Mensajes desde la última llamada.
pub fn take() -> Vec<(Level, String)> {
    LINES
        .lock()
        .map(|mut l| std::mem::take(&mut *l))
        .unwrap_or_default()
}
