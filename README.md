# Motor

Motor de videojuegos propio para proyectos personales y docencia.
Núcleo en **Rust**, renderizado con **wgpu** (Vulkan / DirectX 12 / Metal / WebGPU) y, más adelante, scripting en **Python**.

Diseño y roadmap completos: [docs/documento-de-diseno.md](docs/documento-de-diseno.md).

## Estado: Etapa 0 — Fundaciones ✅

- Ventana multiplataforma (`winit`) y GPU (`wgpu`).
- Bucle de juego con **paso fijo** + interpolación (`fixed_update` / `update` / `render`).
- Input de teclado y ratón (`key_down`, `key_pressed`, `key_released`, ejes virtuales, rueda).
- Contador de FPS en el título, vsync conmutable en tiempo real.
- Logging configurable con `RUST_LOG`.
- CI en GitHub Actions (formato, clippy y tests en Windows y Linux).

## Requisitos

| Herramienta | Windows | Linux |
|---|---|---|
| Rust (stable, ≥ 1.95) | `winget install Rustlang.Rustup` | <https://rustup.rs> |
| Compilador de C++ / enlazador | Visual Studio Build Tools con «Desarrollo para el escritorio con C++» | `build-essential` |

## Primeros pasos

```powershell
cargo run -p hola_ventana            # ejemplo de la Etapa 0
cargo test --workspace               # pruebas
cargo clippy --workspace --all-targets
cargo run -p hola_ventana --release  # versión optimizada
```

Más detalle en la consola:

```powershell
$env:RUST_LOG = "debug"; cargo run -p hola_ventana
```

## Tu primer juego

```rust
use motor::prelude::*;

struct MiJuego { x: f32 }

impl Game for MiJuego {
    fn fixed_update(&mut self, ctx: &mut Context) {
        // Física y lógica: siempre con el mismo dt.
        self.x += ctx.input.axis(KeyCode::KeyA, KeyCode::KeyD) * 200.0 * ctx.time.fixed_delta_secs();
    }

    fn update(&mut self, ctx: &mut Context) {
        // Input "de un cuadro", cámara, UI...
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.exit();
        }
    }
}

fn main() -> Result<(), RunError> {
    run(AppConfig::new("Mi juego"), MiJuego { x: 0.0 })
}
```

## Estructura

```
crates/
  motor/          fachada: `use motor::prelude::*`
  motor_core/     tiempo, paso fijo, FPS, color, logging (sin GPU: 100 % testeable)
  motor_render/   wgpu: superficie, limpieza de pantalla (sprites en la Etapa 1)
  motor_runtime/  ventana, bucle de juego, input, trait `Game`
examples/
  hola_ventana/   Etapa 0
docs/
  documento-de-diseno.md
```

## Siguiente: Etapa 1 — Render 2D

Sprites con batching, texturas, cámara 2D, texto y debug draw. Hito: *Pong* y *Breakout*.
