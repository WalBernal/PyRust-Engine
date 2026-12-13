//! Estado del teclado y el ratón.
//!
//! Hay tres preguntas distintas que un juego le hace al input:
//!
//! - **¿Está pulsada?** ([`Input::key_down`]): verdadera mientras se mantiene.
//!   Ideal para moverse.
//! - **¿Se acaba de pulsar?** ([`Input::key_pressed`]): verdadera solo en el
//!   cuadro en que se pulsó. Ideal para saltar o disparar.
//! - **¿Se acaba de soltar?** ([`Input::key_released`]).
//!
//! Importante: `key_pressed` y `key_released` duran **un cuadro**. Léelas en
//! `update`, no en `fixed_update` (que puede ejecutarse 0 veces en un cuadro y
//! perderse la pulsación). En `fixed_update` usa `key_down`.

use std::collections::HashSet;

pub use winit::event::MouseButton;
pub use winit::keyboard::KeyCode;

/// Estado del input en el cuadro actual.
#[derive(Debug, Default)]
pub struct Input {
    keys_down: HashSet<KeyCode>,
    keys_pressed: HashSet<KeyCode>,
    keys_released: HashSet<KeyCode>,
    buttons_down: HashSet<MouseButton>,
    buttons_pressed: HashSet<MouseButton>,
    buttons_released: HashSet<MouseButton>,
    mouse_position: (f32, f32),
    scroll: f32,
}

impl Input {
    /// ¿Está la tecla pulsada ahora mismo?
    pub fn key_down(&self, key: KeyCode) -> bool {
        self.keys_down.contains(&key)
    }

    /// ¿Se pulsó la tecla en este cuadro?
    pub fn key_pressed(&self, key: KeyCode) -> bool {
        self.keys_pressed.contains(&key)
    }

    /// ¿Se soltó la tecla en este cuadro?
    pub fn key_released(&self, key: KeyCode) -> bool {
        self.keys_released.contains(&key)
    }

    /// Eje virtual: -1 si solo `negative` está pulsada, +1 si solo `positive`, 0 si ninguna o ambas.
    ///
    /// ```ignore
    /// let x = ctx.input.axis(KeyCode::KeyA, KeyCode::KeyD);
    /// ```
    pub fn axis(&self, negative: KeyCode, positive: KeyCode) -> f32 {
        let neg = if self.key_down(negative) { 1.0 } else { 0.0 };
        let pos = if self.key_down(positive) { 1.0 } else { 0.0 };
        pos - neg
    }

    /// ¿Está el botón del ratón pulsado?
    pub fn mouse_down(&self, button: MouseButton) -> bool {
        self.buttons_down.contains(&button)
    }

    /// ¿Se pulsó el botón del ratón en este cuadro?
    pub fn mouse_pressed(&self, button: MouseButton) -> bool {
        self.buttons_pressed.contains(&button)
    }

    /// ¿Se soltó el botón del ratón en este cuadro?
    pub fn mouse_released(&self, button: MouseButton) -> bool {
        self.buttons_released.contains(&button)
    }

    /// Posición del cursor en píxeles físicos, desde la esquina superior izquierda.
    pub fn mouse_position(&self) -> (f32, f32) {
        self.mouse_position
    }

    /// Movimiento de la rueda en este cuadro, en "líneas" (positivo = hacia arriba).
    pub fn scroll_delta(&self) -> f32 {
        self.scroll
    }

    // --- Usado por el runtime (y por pruebas que simulan input) --------------

    /// Simula que se pulsa una tecla (el runtime lo llama con el teclado real).
    pub fn press_key(&mut self, key: KeyCode) {
        // `insert` devuelve false si ya estaba pulsada: así ignoramos la
        // autorrepetición del sistema operativo al mantener una tecla.
        if self.keys_down.insert(key) {
            self.keys_pressed.insert(key);
        }
    }

    /// Simula que se suelta una tecla.
    pub fn release_key(&mut self, key: KeyCode) {
        if self.keys_down.remove(&key) {
            self.keys_released.insert(key);
        }
    }

    /// Simula que se pulsa un botón del ratón.
    pub fn press_button(&mut self, button: MouseButton) {
        if self.buttons_down.insert(button) {
            self.buttons_pressed.insert(button);
        }
    }

    /// Simula que se suelta un botón del ratón.
    pub fn release_button(&mut self, button: MouseButton) {
        if self.buttons_down.remove(&button) {
            self.buttons_released.insert(button);
        }
    }

    /// Simula que el cursor se mueve a `(x, y)` (píxeles de la ventana).
    pub fn set_mouse_position(&mut self, x: f32, y: f32) {
        self.mouse_position = (x, y);
    }

    pub(crate) fn add_scroll(&mut self, lines: f32) {
        self.scroll += lines;
    }

    /// Suelta todo (por ejemplo, cuando la ventana pierde el foco y ya no
    /// recibiremos los eventos de "tecla soltada").
    pub(crate) fn release_all(&mut self) {
        self.keys_released.extend(self.keys_down.drain());
        self.buttons_released.extend(self.buttons_down.drain());
    }

    /// Limpia lo que solo dura un cuadro. Se llama al final de cada cuadro.
    pub(crate) fn end_frame(&mut self) {
        self.keys_pressed.clear();
        self.keys_released.clear();
        self.buttons_pressed.clear();
        self.buttons_released.clear();
        self.scroll = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulsar_dura_un_cuadro_y_mantener_sigue_activo() {
        let mut input = Input::default();
        input.press_key(KeyCode::Space);
        assert!(input.key_pressed(KeyCode::Space));
        assert!(input.key_down(KeyCode::Space));

        input.end_frame();
        assert!(!input.key_pressed(KeyCode::Space));
        assert!(input.key_down(KeyCode::Space));
    }

    #[test]
    fn autorrepeticion_no_genera_nuevas_pulsaciones() {
        let mut input = Input::default();
        input.press_key(KeyCode::KeyA);
        input.end_frame();
        input.press_key(KeyCode::KeyA); // repetición del sistema operativo
        assert!(!input.key_pressed(KeyCode::KeyA));
    }

    #[test]
    fn soltar_tecla() {
        let mut input = Input::default();
        input.press_key(KeyCode::KeyW);
        input.end_frame();
        input.release_key(KeyCode::KeyW);
        assert!(input.key_released(KeyCode::KeyW));
        assert!(!input.key_down(KeyCode::KeyW));
    }

    #[test]
    fn eje_virtual() {
        let mut input = Input::default();
        assert_eq!(input.axis(KeyCode::KeyA, KeyCode::KeyD), 0.0);
        input.press_key(KeyCode::KeyD);
        assert_eq!(input.axis(KeyCode::KeyA, KeyCode::KeyD), 1.0);
        input.press_key(KeyCode::KeyA);
        assert_eq!(input.axis(KeyCode::KeyA, KeyCode::KeyD), 0.0);
        input.release_key(KeyCode::KeyD);
        assert_eq!(input.axis(KeyCode::KeyA, KeyCode::KeyD), -1.0);
    }

    #[test]
    fn perder_el_foco_suelta_todo() {
        let mut input = Input::default();
        input.press_key(KeyCode::ShiftLeft);
        input.press_button(MouseButton::Left);
        input.end_frame();
        input.release_all();
        assert!(!input.key_down(KeyCode::ShiftLeft));
        assert!(input.key_released(KeyCode::ShiftLeft));
        assert!(!input.mouse_down(MouseButton::Left));
        assert!(input.mouse_released(MouseButton::Left));
    }

    #[test]
    fn scroll_se_reinicia_cada_cuadro() {
        let mut input = Input::default();
        input.add_scroll(1.0);
        input.add_scroll(2.0);
        assert_eq!(input.scroll_delta(), 3.0);
        input.end_frame();
        assert_eq!(input.scroll_delta(), 0.0);
    }
}
