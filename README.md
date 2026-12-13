# Motor

Motor de videojuegos propio para proyectos personales y docencia.
Núcleo en **Rust**, renderizado con **wgpu** (Vulkan / DirectX 12 / Metal / WebGPU) y, más adelante, scripting en **Python**.

Diseño y roadmap completos: [docs/documento-de-diseno.md](docs/documento-de-diseno.md).

| Plataformas (Etapa 2) | Nivel 3: «La noche» |
|---|---|
| ![Plataformas](docs/img/plataformas.png) | ![Plataformas de noche](docs/img/plataformas_noche.png) |

| Pong | Breakout | 50 000 sprites a ~600 FPS |
|---|---|---|
| ![Pong](docs/img/pong.png) | ![Breakout](docs/img/breakout.png) | ![Sprites](docs/img/sprites.jpg) |

## Estado

### Etapa 2 — Núcleo del runtime ✅

- **ECS** con [`hecs`](https://docs.rs/hecs): `ctx.world` guarda las entidades y sus componentes (`Transform`, `SpriteRenderer`, `SpriteAnimator`, `Collider`, `Tags`...). El motor anima y dibuja los sprites solo.
- **Jerarquía padre-hijo** (`Parent`) con transformaciones locales/globales e **interpolación** automática entre pasos fijos.
- **Física 2D** con [`rapier2d`](https://rapier.rs): cuerpos dinámicos, fijos y cinemáticos, **controlador de personaje** (suelo, paredes, techo), **sensores** (`ctx.physics.overlapping`), rayos y colisiones de tilemap fusionadas en pocos rectángulos.
- **Escenas y prefabs en JSON**: niveles dibujados con caracteres (`"####..o..^^"`) y una leyenda, prefabs reutilizables con herencia y overrides, y **componentes propios** del juego (`ctx.components.register::<Patrulla>("patrulla")`). Los errores dicen qué falla y dónde (fila, columna, componente).
- **Assets con caché y recarga en caliente** (`notify`): guarda una imagen, un sonido, un prefab o un nivel con el juego abierto y el cambio aparece al instante.
- **Audio** con [`kira`](https://docs.rs/kira): efectos con volumen y tono, música en bucle; si no hay tarjeta de sonido, el juego sigue en silencio.
- **Tilemaps** con recorte a lo visible.
- **Generador de assets** (`tools/generar_assets`): todo el *pixel art* y los sonidos del ejemplo están hechos con código, sin recursos de terceros.

### Etapa 1 — Render 2D ✅

- **Dibujo inmediato** desde el juego: `ctx.draw.rect`, `circle`, `line`, `rect_outline`, `sprite` y `text`.
- **Batching**: las órdenes se ordenan por capa y se agrupan por textura. Formas y texto comparten un atlas interno, así que Pong o Breakout completos se dibujan en **2 llamadas a la GPU**.
- **Cámara 2D** con zoom y tres modos de escalado: píxeles de ventana, resolución virtual (`Camera2D::fit`) y alto fijo.
- **Dos espacios**: mundo (Y hacia arriba, sigue a la cámara) y pantalla (píxeles, para la interfaz).
- **Texturas** PNG (desde archivo, desde memoria o generadas por código), filtro suave o *pixel art*.
- **Hojas de sprites y animaciones** por cuadros (`SpriteSheet`, `Animation`).
- **Texto** con fuentes TrueType/OpenType (`fontdue`), nítido a cualquier zoom, con acentos y alineación.
- **Matemáticas**: `Vec2` (glam) y `Rect` con intersección y penetración mínima para colisiones.
- **Capturas de pantalla**: `ctx.screenshot("ruta.png")` o automáticas con `MOTOR_SCREENSHOT`.
- Rendimiento medido en una RTX 4050 portátil (release): 50 000 sprites animados a ~600 FPS y 100 000 a ~260 FPS.

### Etapa 0 — Fundaciones ✅

- Ventana multiplataforma (`winit`) y GPU (`wgpu`).
- Bucle de juego con **paso fijo** + interpolación (`fixed_update` / `update` / `render`).
- Input de teclado y ratón (`key_down`, `key_pressed`, `key_released`, ejes virtuales, rueda).
- Contador de FPS, vsync conmutable en tiempo real y logging configurable con `RUST_LOG`.
- CI en GitHub Actions (formato, clippy y tests en Windows y Linux).

## Requisitos

| Herramienta | Windows | Linux |
|---|---|---|
| Rust (stable, ≥ 1.95) | `winget install Rustlang.Rustup` | <https://rustup.rs> |
| Compilador de C++ / enlazador | Visual Studio Build Tools con «Desarrollo para el escritorio con C++» | `build-essential` |
| Audio | — | `libasound2-dev` y `pkg-config` |

## Ejemplos

```powershell
cargo run -p plataformas                # ←/→ y Espacio, R reinicia, M música
cargo run -p pong                       # W/S, 2 = dos jugadores, P = pausa
cargo run -p breakout                   # ratón o A/D, Espacio lanza, F3 depuración, M demo
cargo run -p sprites --release          # ↑/↓ cambia la cantidad, V vsync
cargo run -p hola_ventana               # Etapa 0
```

En el juego de plataformas, `PLATAFORMAS_NIVEL=2` empieza en otro nivel y `PLATAFORMAS_DEMO=1` hace que juegue solo. Prueba la recarga en caliente: abre `examples/plataformas/assets/niveles/nivel1.json` con el juego en marcha, añade unas monedas (`o`) y guarda.

Los gráficos y sonidos se pueden regenerar (o modificar y regenerar) con:

```powershell
cargo run -p generar_assets
```

Pruebas y calidad:

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
```

Captura automática (se guarda y el juego se cierra, útil para pruebas y documentación):

```powershell
$env:MOTOR_SCREENSHOT = "captura.png"; $env:MOTOR_SCREENSHOT_FRAME = "120"; cargo run -p pong
```

## Tu primer juego

```rust
use motor::prelude::*;

struct MiJuego {
    pos: Vec2,
}

impl Game for MiJuego {
    fn fixed_update(&mut self, ctx: &mut Context) {
        // Física y lógica: siempre con el mismo dt.
        let dir = vec2(
            ctx.input.axis(KeyCode::KeyA, KeyCode::KeyD),
            ctx.input.axis(KeyCode::KeyS, KeyCode::KeyW),
        );
        self.pos += dir.normalize_or_zero() * 300.0 * ctx.time.fixed_delta_secs();
    }

    fn update(&mut self, ctx: &mut Context) {
        // Input "de un cuadro", cámara, UI...
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.exit();
        }
    }

    fn render(&mut self, ctx: &mut Context, _alpha: f32) {
        ctx.draw.circle(self.pos, 30.0, Color::srgb_u8(255, 200, 80));
        ctx.draw.text(Text::new("¡Hola, Motor!").at(vec2(0.0, 200.0)).size(48.0));
    }
}

fn main() -> Result<(), RunError> {
    let config = AppConfig::new("Mi juego").with_camera(Camera2D::fit(800.0, 600.0));
    run(config, MiJuego { pos: Vec2::ZERO })
}
```

## Niveles en JSON

Un nivel es un archivo como este (`assets/niveles/mi_nivel.json`):

```json
{
  "nombre": "Mi nivel",
  "fondo": "#7ec8ff",
  "tilemap": {
    "imagen": "imagenes/tiles.png",
    "tile": [16, 16],
    "leyenda": {
      "#": { "tile": 0, "solido": true },
      "o": { "prefab": "moneda" },
      "P": { "prefab": "jugador" }
    },
    "filas": [
      "..........",
      ".P...o.o..",
      "##########"
    ]
  },
  "entidades": [
    { "prefab": "babosa", "posicion": [120, 24] }
  ],
  "propiedades": { "siguiente": "niveles/nivel2.json" }
}
```

Y un prefab (`assets/prefabs/moneda.json`) describe una entidad con sus componentes:

```json
{
  "componentes": {
    "sprite": { "imagen": "imagenes/moneda.png", "cuadro": [12, 12] },
    "animador": { "animaciones": { "girar": { "desde": 0, "cuadros": 6, "fps": 10 } } },
    "colisionador": { "forma": "circulo", "radio": 5, "sensor": true },
    "etiquetas": ["moneda"]
  }
}
```

En el código: `let escena = ctx.load_scene("niveles/mi_nivel.json")?;` y `escena.get("jugador")` para encontrar entidades por nombre.

Componentes del motor: `sprite`, `animador`, `colisionador` (`caja`, `circulo`, `capsula`; `sensor`), `cuerpo` (`dinamico`, `fijo`, `cinematico`), `personaje` y `etiquetas`. Un prefab puede basarse en otro (`"prefab": "moneda"`) y cambiar solo algunos campos, y tener `hijos`.

## Estructura

```
crates/
  motor/          fachada: `use motor::prelude::*`
  motor_core/     tiempo, paso fijo, FPS, color, Vec2/Rect, logging (sin GPU: 100 % testeable)
  motor_render/   wgpu: cámara, lista de dibujo, batching, texturas, texto, hojas de sprites, capturas
  motor_scene/    ECS (hecs), transformaciones y jerarquía, física (rapier2d), tilemaps, escenas y prefabs JSON
  motor_audio/    sonido y música (kira)
  motor_runtime/  ventana, bucle de juego, input, assets con recarga en caliente, `Context` y trait `Game`
examples/
  hola_ventana/   Etapa 0
  pong/           Etapa 1: formas, texto, resolución virtual
  breakout/       Etapa 1: colisiones, partículas, capas, depuración visual
  sprites/        Etapa 1: texturas, animación y prueba de rendimiento
  plataformas/    Etapa 2: 3 niveles JSON, física, enemigos, audio, parallax, recarga en caliente
tools/
  generar_assets/ pixel art (PNG) y sonidos (WAV) del ejemplo, generados por código
docs/
  documento-de-diseno.md
```

## Siguiente: Etapa 3 — Scripting en Python

Lógica de juego en Python (PyO3) con recarga en caliente de scripts y una API sencilla pensada para alumnos.
