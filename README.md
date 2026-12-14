# Motor

Motor de videojuegos propio para proyectos personales y docencia.
Núcleo en **Rust**, renderizado con **wgpu** (Vulkan / DirectX 12 / Metal / WebGPU) y juegos escritos en **Python**.

Diseño y roadmap completos: [docs/documento-de-diseno.md](docs/documento-de-diseno.md).

| Plantilla «interfaz» (Etapa 7): menú con `UI` | Plantilla «enemigos»: guardias que patrullan y te ven |
|---|---|
| ![Plantilla interfaz](docs/img/plantilla_interfaz.png) | ![Plantilla enemigos](docs/img/plantilla_enemigos.png) |

| IDE: bienvenida (Etapa 5) | Código: error marcado antes de ejecutar | Mapas, tema claro |
|---|---|---|
| ![IDE: bienvenida](docs/img/ide_bienvenida.png) | ![IDE: código](docs/img/ide_codigo.png) | ![IDE: tema claro](docs/img/ide_claro.png) |

| IDE: mapas | IDE: sprites |
|---|---|
| ![IDE: mapas](docs/img/ide_mapas.png) | ![IDE: sprites](docs/img/ide_sprites.png) |

| Mazmorra (Etapa 3, solo Python) | Fin de la partida |
|---|---|
| ![Mazmorra](docs/img/mazmorra.png) | ![Mazmorra: victoria](docs/img/mazmorra_victoria.png) |

| Plataformas (Etapa 2) | Nivel 3: «La noche» |
|---|---|
| ![Plataformas](docs/img/plataformas.png) | ![Plataformas de noche](docs/img/plataformas_noche.png) |

| Pong | Breakout | 50 000 sprites a ~700 FPS |
|---|---|---|
| ![Pong](docs/img/pong.png) | ![Breakout](docs/img/breakout.png) | ![Sprites](docs/img/sprites.jpg) |

## Estado

### Etapa 8 — Optimización ✅

- **Profiler propio por zonas**: **F3** en cualquier juego muestra los FPS y lo que tarda cada parte del cuadro (lógica, física, cada clase de script con sus entidades, dibujo, GPU), con contadores de entidades, cuadriláteros y llamadas de dibujo. `motor run mi_juego --perfil` da el resumen de toda la partida al cerrar. Compilado con `--features tracy`, las mismas zonas se ven en el visor [Tracy](https://github.com/wolfpld/tracy).
- **Panel «Rendimiento» en el IDE** (botón de la gráfica): FPS, gráfica del último minuto y las zonas del juego en marcha.
- **`motor bench`**: cuatro escenarios reproducibles (`sprites`, `entidades`, `scripts`, `fisica`) con tabla o JSON para comparar versiones.
- **Más rápido**: 50 000 entidades con sprite pasan de 104 a 655 FPS y 50 000 sprites de `ctx.draw`, de 589 a 728 FPS. Los cambios: transformaciones sin `HashMap`, descartar lo que queda fuera de cámara y ordenar sin mover las instancias. La meta del diseño (50 000 sprites a 60 FPS) se cumple con mucho margen. El paralelismo (rayon, física de rapier en varios hilos) se midió y se descartó porque iba más lento.
- **`medir_rendimiento`** (MCP): el agente ve qué parte y qué script tardan más, con pistas.
- **Arreglo**: con el IDE, el juego podía quedarse congelado al arrancar. Python, al iniciarse, esperaba a que terminara la lectura de órdenes del IDE, que no termina nunca. Ahora Python arranca antes.

![Panel de rendimiento del IDE](docs/img/ide_rendimiento.png)

Detalles, método y números por parte del cuadro: [docs/rendimiento.md](docs/rendimiento.md).

### Etapa 7 — Exportación y clase ✅

- **Exportar** (botón del IDE o `motor export mi_juego [--zip]`): una carpeta con el juego, un ejecutable sin consola (`Mi juego.exe`, o `Mi juego.sh` en Linux) y **Python incluido**, para jugar en otro ordenador sin instalar nada. Tarda unos segundos; el Python ocupa unos 18 MB.
- **Paquete para clase** (`motor empaquetar Motor-aula --ejemplos examples --zip`): el IDE (`Motor IDE.exe`), el comando `motor` y Python en una carpeta para copiar a cada ordenador. Los ejemplos aparecen en la bienvenida. El flujo «Paquete para clase» de GitHub Actions lo genera para Windows y Linux. Ver [En clase](#en-clase).
- **Interfaz del juego** (`UI`): `button`, `menu` (ratón y teclado), `bar` (vida, tiempo), `panel` y `label`, en píxeles de la ventana y de modo inmediato, como `Draw`.
- **Guardar partidas** (`Save`): `Save.store("progreso", datos)` y `Save.load("progreso", defecto)` guardan JSON en `partidas/`.
- **Modo aula** (`"aula"` en `proyecto.json`): un tiempo máximo por cuadro para los scripts (un bucle infinito se detiene con la línea y una pista, en vez de colgar el juego) y una lista de módulos de Python permitidos. Sin modo aula, el límite es de 5 s.
- **Plantillas por tema** en «Nuevo juego» y en `motor new --plantilla <tema>`: `movimiento`, `colisiones`, `estados`, `enemigos`, `interfaz` y `guardado`, cada una con una `GUIA.md` (qué se aprende, cómo funciona, qué probar y retos). Una prueba automática crea y ejecuta todas.
- El hito de la etapa, el primer taller con alumnos, queda para el aula.

### Etapa 6 — IA y herramientas ✅

- **`motor mcp mi_juego`** es un servidor [MCP](https://modelcontextprotocol.io) (`crates/motor_mcp`): cualquier agente de IA compatible (Claude Code, Gemini CLI, Antigravity, Claude Desktop...) puede trabajar en el juego con las mismas operaciones que el IDE. Ver [Usar un asistente de IA](#usar-un-asistente-de-ia).
- **`ejecutar_juego`** simula el juego **sin ventana** (pulsando teclas si se pide) y devuelve los errores con archivo, línea y pista, lo que escribe `print()`, las posiciones de las entidades que se siguen y el estado final (con los campos de cada script). Así el agente comprueba sus cambios. `captura` devuelve una imagen del juego.
- Herramientas de escena: `ver_escena` (mapa con filas y columnas numeradas), `pintar_mapa`, `editar_leyenda`, `colocar_entidad`, `editar_entidad` y `quitar_entidad`. Cada cambio se revisa al guardarlo, como en el IDE.
- **El IDE muestra en vivo lo que hace el agente**: lo anuncia en la consola, recarga el archivo y, en «Cambios del agente» (abajo a la derecha), permite abrir o **deshacer** cada cambio.
- **Modo docente**: con `"asistente": "pistas"` en `proyecto.json`, el agente solo puede leer, revisar y ejecutar, y recibe la instrucción de explicar y dar pistas en vez de escribir la solución.
- Los proyectos nuevos traen `AGENTS.md` (y `CLAUDE.md`) con las reglas del proyecto y `.mcp.json` para que Claude Code encuentre el servidor solo. En el repositorio, [`llms.txt`](llms.txt) resume el motor para los modelos.
- Hito comprobado en una prueba automática (`crates/motor_cli/tests/mcp.rs`): un agente crea un enemigo que patrulla entre dos puntos, lo coloca, lo ejecuta y verifica que va y vuelve.

### Etapa 5 — IDE v2 ✅

- **Bienvenida**: proyectos recientes, «Abrir carpeta…» y «Nuevo juego» (con la plantilla). `motor ide` sin argumentos la muestra; el IDE recuerda el tema, los recientes y el tamaño de la ventana.
- **Interfaz**: iconos propios dibujados por el IDE, tema claro y oscuro, árbol del proyecto (crear, renombrar, borrar a `.papelera/`, vista previa de imágenes, arrastrar imágenes y sonidos desde fuera), pestañas de archivos abiertos y una guía la primera vez. Al renombrar, se actualizan las referencias en escenas y prefabs.
- **Código que funciona antes de ejecutarlo**: la sintaxis se revisa mientras se escribe (con `compile()` de Python, sin ejecutar nada) y también los nombres de la API (`Input.vectr` → «¿Quisiste decir 'vector'?»). Al pulsar ▶ Ejecutar se revisan todos los scripts, escenas y prefabs; si hay errores, el juego no se lanza y el editor salta al primero.
- **Editor**: autocompletado de la API `motor` (Ctrl+Espacio) con su ayuda, buscar y reemplazar (Ctrl+F / Ctrl+H), comentar líneas (Ctrl+/) e ir a la definición (F12 o Ctrl+clic).
- **Escenas**: herramienta «Mover entidades» (V) para seleccionar, arrastrar (Ctrl ajusta a la celda), duplicar y borrar entidades, con un inspector de componentes. Los prefabs tienen su propio panel con vista previa y botones para añadir componentes.
- **Pausa y paso**: F6 pausa o continúa el juego y F10 avanza un cuadro. El IDE se lo pide al juego por su entrada estándar (`MOTOR_CONTROL=1`).
- **Pruebas de la interfaz** con [`egui_kittest`](https://docs.rs/egui_kittest): crean un proyecto desde la bienvenida, escriben código, autocompletan, guardan y editan entidades como lo haría una persona.

### Etapa 4 — IDE propio (prototipo) ✅

- **`motor ide mi_juego`** abre el IDE (`crates/motor_ide`, hecho con [egui](https://www.egui.rs)): una sola ventana para programar, dibujar y montar escenas, sin depender de VS Code. Si la carpeta no existe, crea el proyecto.
- **Código**: editor de Python con resaltado, números de línea, sangría automática y plantilla para scripts nuevos.
- **Sprites**: dibujo píxel a píxel (lápiz, goma, relleno, cuentagotas, línea, rectángulos) con una paleta propia de 32 colores, zoom, cuadrícula de la hoja de sprites, vista previa animada y deshacer/rehacer.
- **Mapas**: pinta el tilemap de cada escena (pincel, relleno, goma) y edita la leyenda: qué tile dibuja cada letra, si es sólida y qué prefab crea. Los prefabs se ven con su sprite.
- **▶ Ejecutar (F5)**: guarda todo y abre el juego. Su salida aparece en la consola del IDE y, al guardar, el juego en marcha se actualiza. Un error de Python marca la línea en rojo, y un clic en la consola lleva a ella.
- La plantilla de `motor new` usa ahora un mapa con imágenes (tiles, jugador y monedas animadas), listo para editar en el IDE.

### Etapa 3 — Scripting en Python ✅

- **Comando `motor`** (`crates/motor_cli`): `motor new mi_juego` crea un proyecto listo para jugar y `motor run mi_juego` lo ejecuta. Python va incrustado con [PyO3](https://pyo3.rs).
- **Clase `Script`** con eventos `on_start`, `on_update(dt)`, `on_fixed_update(dt)`, `on_collision(otra)`, `on_collision_end(otra)` y `on_destroy`. Los campos de clase (`velocidad = 140`) se pueden cambiar desde la escena o al crear la entidad.
- **API pensada para alumnos**: `Input`, `Draw`, `Camera`, `Scene`, `Time`, `Audio`, `Game`, `Vec2` y `Entity`. Ángulos en grados, colores como `"rojo"`, `"#ff8800"` o `(255, 136, 0)`, y vectores también como tuplas `(x, y)`.
- **Recarga en caliente**: guarda un `.py` con el juego abierto y el código cambia **sin perder el estado** (posiciones, vidas...). Las escenas y los prefabs también se recargan; F5 reinicia la escena.
- **Errores amables**: un error pausa el juego (no lo cierra) y muestra el archivo, la línea, el código y una pista en español (por ejemplo «¿Quisiste decir 'velocidad'?»). Al corregir y guardar, el juego sigue.
- **Autocompletado**: `motor run` escribe `typings/motor.pyi` con tipos y documentación en español, y la plantilla configura VS Code para usarlo.
- **Hito**: [`examples/mazmorra`](examples/mazmorra): juego de vista cenital con 2 niveles, disparos, enemigos, gemas, puertas y pociones, escrito **solo en Python**.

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
| Python 3 (probado con 3.13), para los juegos en Python | `winget install Python.Python.3.13` | `python3-dev` |

`motor` usa la misma versión de Python con la que se compiló, y esa versión debe estar instalada (en Windows, en el `PATH`) para ejecutarlo. Para compilar con otro Python, define `PYO3_PYTHON` con la ruta de su ejecutable. Los juegos exportados y el paquete para clase llevan su propio Python: allí no hace falta.

## Tu primer juego en Python

```powershell
cargo install --path crates/motor_cli   # instala el comando `motor` (una vez)
motor ide mi_juego                      # crea el proyecto y abre el IDE
```

En el IDE, pulsa **▶ Ejecutar** (F5) y edita `scripts/jugador.py` con el juego abierto: cada vez que guardas (Ctrl+S), el juego cambia.

| Atajo | Acción |
|---|---|
| F5 / Mayús+F5 | Ejecutar / detener el juego |
| F6 / F10 | Pausar o continuar / avanzar un cuadro |
| Ctrl+S | Guardar todo |
| Ctrl+1 / 2 / 3 | Pestaña Código / Sprites / Mapas |
| Ctrl+Espacio | Autocompletar |
| Ctrl+F / Ctrl+H | Buscar / reemplazar |
| Ctrl+/ | Comentar o descomentar líneas |
| F12 o Ctrl+clic | Ir a la definición |
| B, E, G, I, L, R | Sprites: lápiz, goma, relleno, cuentagotas, línea, rectángulo |
| V | Mapas: mover entidades (Supr las borra) |
| Ctrl+Z / Ctrl+Y | Deshacer / rehacer (sprites y mapas) |
| F3 (en la ventana del juego) | Panel de rendimiento: FPS y lo que tarda cada parte |

Sin el IDE también se puede: `motor new mi_juego` crea el proyecto, `motor run mi_juego` lo ejecuta y cualquier editor sirve (VS Code tiene autocompletado gracias a `typings/`).

```python
from motor import Input, Script


class Jugador(Script):
    velocidad = 140.0

    def on_update(self, dt):
        self.velocity = Input.vector() * self.velocidad   # WASD o flechas

    def on_collision(self, otra):
        if otra.has_tag("moneda"):
            otra.destroy()
```

Un proyecto tiene `proyecto.json` (título, ventana, cámara, gravedad), `escenas/`, `prefabs/`, `scripts/`, `imagenes/` y `sonidos/`. En la escena, un script se asigna como componente: `"script": "jugador.Jugador"`, o `{"clase": "jugador.Jugador", "velocidad": 200}` para cambiar sus campos.

Otras opciones: `motor ide mi_juego scripts/jugador.py` (abre ese archivo), `motor new mi_juego --plantilla colisiones` (ver [En clase](#en-clase)), `motor run --escena escenas/otra.json`, `motor run --sin-recarga`, `motor export` y `motor stubs` (solo actualiza `typings/motor.pyi`). Sin instalarlo, también funciona `cargo run -p motor_cli -- ide mi_juego`.

Un menú y un récord guardado, con `UI` y `Save`:

```python
from motor import Game, Save, Scene, Script, UI


class Menu(Script):
    def on_update(self, dt):
        record = Save.load("record", 0)
        UI.label(f"Récord: {record}", (24, 24), anchor="top_left")
        eleccion = UI.menu(["Jugar", "Salir"], title=Game.title)   # ratón o flechas + Enter
        if eleccion == 0:
            Scene.load("escenas/nivel1.json")
        elif eleccion == 1:
            Game.quit()
```

## En clase

**Preparar los ordenadores** (sin instalar Python ni Rust en ellos):

```powershell
cargo build --release -p motor_cli
target/release/motor empaquetar Motor-aula --ejemplos examples --zip
```

Copia `Motor-aula` (o el zip) a cada ordenador y abre `Motor IDE.exe`. Los proyectos se guardan en `Documentos\Juegos Motor`. En Linux: `Motor.sh`, con la misma versión de Python que el ordenador que compiló (el paquete de GitHub Actions usa Ubuntu 24.04).

**Plantillas por tema**: en «Nuevo juego», elige una plantilla; el IDE abre su `GUIA.md`. También `motor new mi_juego --plantilla enemigos`.

| Plantilla | Qué se aprende |
|---|---|
| `basica` | Un personaje que recoge monedas (el punto de partida) |
| `movimiento` | Aceleración, frenado, correr y esquivar; qué es `dt` |
| `colisiones` | Llave, puerta y pinchos: `on_collision`, etiquetas y sensores |
| `estados` | Una máquina de estados: un limo que duerme, persigue y se cansa |
| `enemigos` | Patrullas, línea de visión con `Scene.raycast` y persecución |
| `interfaz` | Menú principal, marcador, pausa y pantallas de fin con `UI` |
| `guardado` | Récords que se guardan entre partidas con `Save` |

**Modo aula** en `proyecto.json`:

```json
"aula": { "tiempo_maximo": 2, "modulos": ["math", "random"] }
```

- `tiempo_maximo`: segundos que puede tardar un script en un cuadro antes de detenerse (por defecto, 2).
- `modulos`: los módulos de Python que se pueden importar (además de `motor` y los scripts del proyecto). Sin la lista, todos. El IDE avisa antes de ejecutar.
- Con `"asistente": "pistas"`, un asistente de IA explica en vez de escribir el código.

**Entregar un juego**: botón **Exportar** del IDE (marca «Crear también un .zip»). El zip se puede enviar: se descomprime y se abre el `.exe`.

## Usar un asistente de IA

`motor mcp <carpeta>` arranca un servidor MCP para ese proyecto (necesita el comando `motor` instalado con `cargo install --path crates/motor_cli`).

- **Claude Code**: los proyectos creados con `motor new` (o desde el IDE) ya traen `.mcp.json`. Abre Claude Code en la carpeta del juego y acepta el servidor `motor`. En un proyecto más antiguo: `claude mcp add motor -- motor mcp .`
- **Gemini CLI**: en `.gemini/settings.json` del proyecto, `{ "mcpServers": { "motor": { "command": "motor", "args": ["mcp", "."] } } }`.
- **Otros clientes** (Antigravity, Claude Desktop...): un servidor *stdio* con el comando `motor` y los argumentos `["mcp", "<ruta del proyecto>"]`.

Prueba a pedirle: «crea un enemigo que patrulle entre dos puntos y comprueba que funciona». Con el IDE abierto verás cada cambio al momento y podrás deshacerlo. Para una clase, pon `"asistente": "pistas"` en `proyecto.json`: el asistente explicará y dará pistas, pero no cambiará archivos.

| Herramienta | Qué hace |
|---|---|
| `info_proyecto`, `referencia_api`, `leer_archivo`, `ver_escena` | Conocer el proyecto, la API de Python y los formatos JSON |
| `revisar_proyecto` | La misma revisión que hace el IDE antes de ejecutar |
| `ejecutar_juego`, `captura` | Ejecutar sin ventana (con teclas simuladas) y ver una imagen |
| `medir_rendimiento` | Cuánto tarda cada parte del cuadro y cada script, con pistas |
| `escribir_archivo`, `crear_script`, `crear_escena` | Crear y cambiar archivos (se revisan al guardarlos) |
| `pintar_mapa`, `editar_leyenda`, `colocar_entidad`, `editar_entidad`, `quitar_entidad` | Editar escenas |
| `historial_cambios`, `deshacer_cambio` | Ver y deshacer los cambios del agente |

## Ejemplos

```powershell
cargo run -p motor_cli -- ide examples/mazmorra   # abre la mazmorra en el IDE
cargo run -p motor_cli -- run examples/mazmorra   # WASD, Espacio o clic dispara (Python)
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

También sirve con el IDE (`motor ide ...`). Con `MOTOR_IDE_EJECUTAR=1`, el IDE además lanza el juego al abrirse, y `MOTOR_IDE_CONFIG` usa otro archivo de preferencias (por defecto, `%APPDATA%\motor\ide.json`).

## Tu primer juego en Rust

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
  motor_python/   Python incrustado (PyO3): módulo `motor`, scripts, recarga, errores y stub `.pyi`
  motor_ide/      IDE (egui): código, sprites, mapas, consola, ejecución y cambios del agente
  motor_mcp/      servidor MCP para agentes de IA: herramientas, ejecución sin ventana, capturas
  motor_cli/      comando `motor` (new, ide, run, export, empaquetar, mcp, stubs) y plantillas de proyecto
                  (`plantilla/` la básica, `plantillas/<tema>/` lo que cambia cada tema)
examples/
  mazmorra/       Etapa 3: juego top-down solo en Python (proyecto de `motor`, no de Cargo)
  hola_ventana/   Etapa 0
  pong/           Etapa 1: formas, texto, resolución virtual
  breakout/       Etapa 1: colisiones, partículas, capas, depuración visual
  sprites/        Etapa 1: texturas, animación y prueba de rendimiento
  plataformas/    Etapa 2: 3 niveles JSON, física, enemigos, audio, parallax, recarga en caliente
tools/
  generar_assets/ pixel art (PNG) y sonidos (WAV) de los ejemplos, generados por código
docs/
  documento-de-diseno.md
llms.txt          resumen del motor para modelos de lenguaje
```

## Siguiente

- **Piloto en clase**: el primer taller con alumnos (hito de la Etapa 7) y ajustar plantillas, guías y mensajes según lo que pase.
- **Etapa 8 — Optimización** (continua): profiling, sistemas en paralelo, culling e instancing, con benchmarks reproducibles.
