//! Etapa 0 — «Hola, ventana».
//!
//! Abre una ventana cuyo color de fondo cambia de tono con el tiempo y muestra
//! los FPS en el título. Sirve para comprobar el bucle de juego:
//!
//! - El tono avanza en `fixed_update` (60 veces por segundo, siempre igual).
//! - `render` interpola entre el paso anterior y el actual para que el cambio
//!   se vea suave aunque la pantalla vaya a 144 Hz o más.
//!
//! Controles:
//!
//! | Tecla               | Acción                                    |
//! |---------------------|-------------------------------------------|
//! | Espacio             | Pausar / reanudar la animación del color  |
//! | Clic izquierdo      | Elegir el tono con la posición horizontal |
//! | Flecha arriba/abajo | Más / menos brillo                        |
//! | V                   | Activar / desactivar vsync                |
//! | Esc                 | Salir                                     |

use motor::prelude::*;

/// Grados de tono que avanza el color por segundo.
const HUE_SPEED: f32 = 30.0;

struct HolaVentana {
    /// Tono en el paso fijo anterior y en el actual (sin acotar a 0..360 para
    /// que la interpolación no "salte" al dar la vuelta).
    prev_hue: f32,
    hue: f32,
    brightness: f32,
    animating: bool,
    fixed_steps: u64,
}

impl Game for HolaVentana {
    fn start(&mut self, _ctx: &mut Context) {
        log::info!(
            "Controles: Espacio = pausar color · Clic = elegir tono · ↑/↓ = brillo · V = vsync · Esc = salir"
        );
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        self.fixed_steps += 1;
        self.prev_hue = self.hue;
        if self.animating {
            self.hue += HUE_SPEED * ctx.time.fixed_delta_secs();
        }
    }

    fn update(&mut self, ctx: &mut Context) {
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.exit();
            return;
        }
        if ctx.input.key_pressed(KeyCode::Space) {
            self.animating = !self.animating;
            log::info!(
                "animación {}",
                if self.animating {
                    "reanudada"
                } else {
                    "pausada"
                }
            );
        }
        if ctx.input.mouse_down(MouseButton::Left) {
            let (x, _) = ctx.input.mouse_position();
            let width = ctx.window_size().0.max(1) as f32;
            self.hue = x / width * 360.0;
            self.prev_hue = self.hue;
        }
        let brightness_dir = ctx.input.axis(KeyCode::ArrowDown, KeyCode::ArrowUp);
        self.brightness =
            (self.brightness + brightness_dir * 0.6 * ctx.time.delta_secs()).clamp(0.05, 1.0);

        if ctx.input.key_pressed(KeyCode::KeyV) {
            let vsync = !ctx.vsync();
            ctx.set_vsync(vsync);
        }
    }

    fn render(&mut self, ctx: &mut Context, alpha: f32) {
        let hue = self.prev_hue + (self.hue - self.prev_hue) * alpha;
        ctx.clear_color = Color::hsv(hue, 0.55, self.brightness);
    }

    fn shutdown(&mut self, ctx: &mut Context) {
        log::info!(
            "¡Adiós! {:.1} s de juego, {} pasos fijos ({:.1} por segundo)",
            ctx.time.elapsed_secs(),
            self.fixed_steps,
            self.fixed_steps as f64 / ctx.time.elapsed_secs().max(f64::EPSILON)
        );
    }
}

fn main() -> Result<(), RunError> {
    let config = AppConfig::new("Motor — Hola, ventana").with_size(960, 540);
    let game = HolaVentana {
        prev_hue: 220.0,
        hue: 220.0,
        brightness: 0.35,
        animating: true,
        fixed_steps: 0,
    };
    run(config, game)
}
