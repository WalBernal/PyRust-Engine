//! Vigilante de bucles infinitos: si los scripts tardan demasiado en un
//! cuadro (un `while` que nunca termina), se interrumpen con un error que
//! señala la línea, en lugar de dejar la ventana congelada.
//!
//! Un hilo mira cuánto lleva la llamada en curso; al pasarse del límite pide a
//! Python que interrumpa el hilo principal (`_thread.interrupt_main`), y el
//! manejador de `motor.py` lanza `ScriptTimeout` dentro del script.

use std::sync::LazyLock;
use std::sync::Once;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use pyo3::prelude::*;

static EPOCH: LazyLock<Instant> = LazyLock::new(Instant::now);
/// Cuándo empezó la llamada en curso (ms desde `EPOCH`; 0 = ninguna).
static STARTED: AtomicU64 = AtomicU64::new(0);
/// Límite en ms (0 = sin vigilante).
static LIMIT: AtomicU64 = AtomicU64::new(0);
/// Ya se pidió la interrupción de esta llamada.
static FIRED: AtomicBool = AtomicBool::new(false);
static THREAD: Once = Once::new();

fn now_ms() -> u64 {
    u64::try_from(EPOCH.elapsed().as_millis())
        .unwrap_or(u64::MAX)
        .max(1)
}

/// ¿Hay scripts ejecutándose ahora (dentro de una llamada vigilada)?
pub(crate) fn scripts_running() -> bool {
    STARTED.load(Ordering::SeqCst) != 0
}

/// Activa el vigilante con ese límite. Solo funciona si Python arrancó en
/// este hilo (el principal del juego); si no, no hace nada.
pub(crate) fn configure(py: Python<'_>, seconds: f32) -> PyResult<()> {
    let installed: bool = py
        .import("motor")?
        .call_method1("_install_time_limit", (seconds,))?
        .extract()?;
    if !installed {
        LIMIT.store(0, Ordering::SeqCst);
        return Ok(());
    }
    LIMIT.store((seconds * 1000.0).max(50.0) as u64, Ordering::SeqCst);
    THREAD.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("vigilante-scripts".to_owned())
            .spawn(watch_loop);
    });
    Ok(())
}

fn watch_loop() {
    loop {
        std::thread::sleep(Duration::from_millis(20));
        let started = STARTED.load(Ordering::SeqCst);
        let limit = LIMIT.load(Ordering::SeqCst);
        if started == 0 || limit == 0 || now_ms().saturating_sub(started) < limit {
            continue;
        }
        if FIRED.swap(true, Ordering::SeqCst) {
            continue;
        }
        Python::attach(|py| {
            if let Err(e) = py
                .import("motor")
                .and_then(|m| m.call_method0("_interrupt"))
            {
                log::warn!("no se pudo interrumpir el script: {e}");
            }
        });
    }
}

/// Marca una llamada vigilada mientras vive.
pub(crate) struct Watch;

impl Watch {
    pub(crate) fn start() -> Self {
        FIRED.store(false, Ordering::SeqCst);
        STARTED.store(now_ms(), Ordering::SeqCst);
        Watch
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        STARTED.store(0, Ordering::SeqCst);
    }
}
