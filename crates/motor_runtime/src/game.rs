//! El trait [`Game`]: lo que implementa cada juego.

use crate::context::Context;

/// Un juego. Todos los métodos son opcionales.
///
/// Orden de llamada en cada cuadro:
///
/// 1. `fixed_update` — 0, 1 o varias veces, siempre con el mismo paso de tiempo
///    (`ctx.time.fixed_delta_secs()`). Pon aquí la física y la lógica que debe
///    ser determinista.
/// 2. `update` — exactamente una vez, con el tiempo variable del cuadro
///    (`ctx.time.delta_secs()`). Pon aquí el input "de un cuadro"
///    (`key_pressed`), la cámara y la UI.
/// 3. `render` — una vez. `alpha` (0..1) indica cuánto se ha avanzado hacia el
///    siguiente paso fijo, para interpolar posiciones y que el movimiento se
///    vea suave aunque la lógica corra a 60 Hz y la pantalla a 144 Hz.
pub trait Game {
    /// Se llama una vez, cuando la ventana y la GPU ya están listas.
    fn start(&mut self, _ctx: &mut Context) {}

    /// Paso de lógica de duración fija.
    fn fixed_update(&mut self, _ctx: &mut Context) {}

    /// Lógica de cada cuadro.
    fn update(&mut self, _ctx: &mut Context) {}

    /// Preparar el dibujo del cuadro.
    fn render(&mut self, _ctx: &mut Context, _alpha: f32) {}

    /// Se llama una vez, justo antes de cerrar.
    fn shutdown(&mut self, _ctx: &mut Context) {}
}
