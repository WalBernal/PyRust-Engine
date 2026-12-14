# Motor — Documento de diseño (v0.1)

> Nombre en clave: **Motor**. Motor de videojuegos propio para proyectos personales y docencia.
> Núcleo en **Rust**, scripting en **Python**, ABI en **C** para extensiones, editor propio con integración de IA.

---

## 1. Visión

Un motor **pequeño, rápido y entendible** que:

1. Corra mis juegos personales (empezando por 2D, con la puerta abierta a 3D isométrico tipo ARPG).
2. Sirva para enseñar: un alumno debe poder hacer un juego completo **solo con Python**, sin tocar Rust.
3. Sea "amigable para IA": cualquier agente (Claude Code, Gemini/Antigravity, Cursor…) puede leer, crear y probar escenas y scripts mediante una API estándar (MCP).

## 2. Objetivos y no-objetivos

| Objetivos | No-objetivos (por ahora) |
|---|---|
| 2D sólido: sprites, tilemaps, texto, física, audio, UI | Competir con Unreal/Unity/Godot en funcionalidades |
| Scripting en Python con recarga en caliente | Consolas (Switch/PS/Xbox) |
| Editor visual (escena, jerarquía, inspector, assets) | Escribir un editor de código propio desde cero |
| Exportar a Windows y Linux (Web como meta posterior) | Multijugador en red (se evalúa en etapa 8+) |
| Código legible: el motor también es material didáctico | Gráficos AAA (ray tracing, GI, etc.) |

## 3. Principios de diseño

1. **Juegos primero, motor después.** Cada etapa termina con un juego jugable. Las funcionalidades se extraen de necesidades reales, no se inventan.
2. **Datos sobre herencia.** Arquitectura ECS (Entity-Component-System): datos en componentes, lógica en sistemas. Es más rápido (cache-friendly) y más fácil de serializar, inspeccionar y exponer a la IA.
3. **Rust donde importa el rendimiento, Python donde importa la iteración.** Render, física, audio, assets y bucles masivos en Rust. Lógica de juego, prototipos y clases en Python.
4. **Todo es serializable y legible.** Escenas y prefabs en texto (RON o JSON), aptos para git, diff y edición por IA.
5. **No reinventar lo que no enseña nada.** Se usan crates maduras (ventanas, GPU, física, audio). Lo propio es la arquitectura, el ECS de alto nivel, el pipeline, el editor y la API.

## 4. Arquitectura

```
┌──────────────────────────────────────────────────────────────┐
│  Editor (egui)          │  CLI `motor`       │  Servidor MCP │
│  escena · inspector ·   │  new/run/build/    │  (IA: Claude, │
│  assets · play/pause    │  export/test       │  Gemini, ...) │
├──────────────────────────────────────────────────────────────┤
│  Capa de scripting:  Python (PyO3)  ·  ABI en C (plugins)    │
├──────────────────────────────────────────────────────────────┤
│  Runtime: ECS · Escenas · Prefabs · Eventos · Tiempo · UI    │
├───────────┬───────────┬──────────┬───────────┬───────────────┤
│  Render   │  Física   │  Audio   │  Assets   │  Input        │
│  (wgpu)   │ (rapier)  │  (kira)  │ hot-reload│  (winit/gilrs)│
├───────────┴───────────┴──────────┴───────────┴───────────────┤
│  Plataforma: ventana, hilos, archivos, logging, profiling    │
└──────────────────────────────────────────────────────────────┘
```

### 4.1 Organización del código (Cargo workspace)

```
motor/
├─ crates/
│  ├─ motor_core/      # tipos base, math (glam), tiempo, logging, eventos
│  ├─ motor_ecs/       # mundo, entidades, componentes, sistemas, scheduler
│  ├─ motor_render/    # wgpu: sprites, batching, cámaras, texto, debug draw
│  ├─ motor_physics/   # envoltorio sobre rapier2d/3d
│  ├─ motor_audio/     # envoltorio sobre kira
│  ├─ motor_assets/    # carga, handles, caché, hot-reload, empaquetado
│  ├─ motor_scene/     # escenas/prefabs serializables, reflexión
│  ├─ motor_python/    # bindings PyO3, stubs .pyi, recarga de scripts
│  ├─ motor_ffi/       # API estable en C (cbindgen) para plugins/otros lenguajes
│  ├─ motor_runtime/   # une todo: el ejecutable del juego
│  ├─ motor_editor/    # editor visual (egui + viewport wgpu)
│  ├─ motor_mcp/       # servidor MCP para agentes de IA
│  └─ motor_cli/       # comando `motor`
├─ examples/           # pong, breakout, plataformas, top-down, ...
├─ templates/          # plantillas de proyecto para alumnos
└─ docs/
```

### 4.2 Stack tecnológico propuesto

| Área | Elección | Motivo |
|---|---|---|
| Ventana / eventos | `winit` | Estándar de facto en Rust, multiplataforma |
| GPU | `wgpu` | Una API → Vulkan, DX12, Metal y WebGPU |
| Matemática | `glam` | Rápida, SIMD, simple |
| ECS | Propio (didáctico) o `hecs` / `bevy_ecs` | Ver decisión D2 |
| Física | `rapier2d` / `rapier3d` | Madura, determinista opcional |
| Audio | `kira` | Pensada para juegos (mezcla, tweens) |
| Texto | `fontdue` + atlas propio | Rasterizado rápido; los glifos se agrupan con los sprites. `glyphon` se descartó porque va una versión de wgpu por detrás |
| Gamepad | `gilrs` | Multiplataforma |
| Serialización | `serde` + RON/JSON | Legible y versionable |
| Python | `PyO3` | Bindings maduros, buen soporte de tipos |
| ABI en C | `cbindgen` | Cabeceras `.h` automáticas |
| Editor UI | `egui` (+ `egui_dock`) | Modo inmediato, rápido de iterar |
| Profiling | `tracy` (`tracing-tracy`) | Ver cuadro por cuadro dónde se va el tiempo |

## 5. Decisiones abiertas

| # | Decisión | Opciones | Recomendación inicial |
|---|---|---|---|
| D1 | ¿2D o 3D primero? | 2D / 3D | **2D.** 3D multiplica el trabajo ×3–5 (materiales, sombras, animación esquelética, culling). |
| D2 | ECS propio o librería | Propio / `hecs` / `bevy_ecs` | Empezar con **`hecs`**; escribir un ECS propio como módulo didáctico en paralelo y reemplazar si vale la pena. |
| D3 | Lenguaje de scripting | Python / Lua / Rhai / WASM | **Python** por la docencia. Costo: exportar a Web es difícil y las llamadas Python↔Rust son caras (ver §6.3). |
| D4 | ¿Para qué C? | Núcleo / solo ABI | **Solo ABI** para plugins y bindings. Mantener el núcleo en un solo lenguaje reduce mucho la complejidad. |
| D5 | Formato de escenas | RON / JSON | ✅ **JSON** (decidido en la Etapa 2): lo entienden la IA, los editores y cualquier lenguaje; claves en español. |
| D6 | Editor de código | Propio / VS Code | **VS Code** (y forks: Antigravity, Cursor) vía extensión; el editor propio solo para escenas. |

## 6. Scripting en Python

### 6.1 Experiencia objetivo para el alumno

```python
# scripts/jugador.py
from motor import Script, Input, Key, Scene, Vec2

class Jugador(Script):
    velocidad: float = 200.0          # se puede cambiar desde la escena (y en el futuro, el inspector)

    def on_start(self):
        self.vida = 3

    def on_update(self, dt: float):
        dir = Vec2(Input.axis(Key.A, Key.D), Input.axis(Key.S, Key.W))
        self.position += dir.normalized() * self.velocidad * dt
        # (o, con física: self.velocity = Input.vector() * self.velocidad)

    def on_collision(self, otro):
        if otro.has_tag("enemigo"):
            self.vida -= 1
            if self.vida <= 0:
                Scene.load("escenas/game_over.json")
```

Así funciona desde la Etapa 3 (ver `examples/mazmorra` y la plantilla de `motor new`).

### 6.2 Características

- **Hot reload:** se guarda el `.py` y el juego se actualiza sin reiniciar (conservando el estado cuando sea posible).
- **Stubs `.pyi` generados** desde Rust → autocompletado y tipos en VS Code/Antigravity, y contexto preciso para la IA.
- **Errores amigables:** traza de Python con el archivo y línea del alumno, sin ruido de Rust; el juego se pausa en lugar de cerrarse.
- **Modo "aula":** límites de tiempo por script y lista de módulos permitidos *(pendiente)*.

### 6.3 Regla de rendimiento

Cruzar la frontera Python↔Rust cuesta (~cientos de ns por llamada). Por eso:

- Python decide **qué** hacer (lógica, estados, eventos); Rust hace **el trabajo masivo** (mover 10 000 partículas, física, render).
- APIs por lotes: `query(Posicion, Velocidad)` devuelve vistas/arrays (NumPy opcional) en lugar de una llamada por entidad.
- Si un script se vuelve cuello de botella, se reescribe como sistema en Rust con la misma interfaz.

## 7. Editor

> **Cambio de rumbo (Etapa 4):** el editor es un **IDE propio** donde se programa, se dibujan los sprites y se montan las escenas, sin depender de VS Code o Antigravity. La v1 (prototipo) ya existe (`motor ide`, ver Etapa 4). La lista siguiente es la meta a largo plazo.

Ventana única con paneles acoplables (egui_dock):

- **Viewport** con gizmos (mover/rotar/escalar), grid y cámara libre.
- **Jerarquía** de entidades y **Inspector** de componentes (generado por reflexión; los campos de scripts Python también aparecen).
- **Navegador de assets** con vista previa e importación por arrastrar y soltar.
- **Play / Pause / Step**: el juego corre dentro del editor; al detenerlo, la escena vuelve a su estado original.
- **Consola** (logs y errores de Python) y **profiler** básico (FPS, tiempo por sistema).
- **Deshacer/rehacer** basado en comandos (todo cambio = comando serializable; esto también lo reutiliza la IA).
- Botón "Abrir en editor de código" → VS Code / Antigravity / Cursor en el archivo y línea correctos.

## 8. Integración con IA

La idea no es meter un chat dentro del editor, sino hacer que **el motor sea operable por cualquier agente**:

1. **Servidor MCP (`motor_mcp`)** que expone herramientas como:
   - `list_entities`, `get_component`, `set_component`, `spawn_prefab`
   - `create_script`, `run_game(seconds)`, `get_logs`, `screenshot`
   - `run_tests`, `profile_frame`
   
   Así Claude Code, Gemini CLI/Antigravity u otro cliente MCP pueden crear niveles, depurar y probar el juego directamente.
2. **Documentación para máquinas:** `llms.txt`, stubs `.pyi`, ejemplos cortos y un `AGENTS.md`/`CLAUDE.md` en cada plantilla de proyecto.
3. **Escenas en texto** y **comandos del editor serializables** → la IA edita con las mismas operaciones que el usuario (con deshacer).
4. **Panel opcional de asistente** en el editor que use el mismo MCP (proveedor configurable). Se hace al final: es lo más fácil y lo menos diferencial.

Uso docente: modo en que la IA **explica y da pistas** en vez de escribir la solución (configurable por el profesor en la plantilla).

## 9. Uso educativo

- **Plantillas** por tema: movimiento, colisiones, máquinas de estado, IA de enemigos, UI, guardado.
- **Guías progresivas**: cada guía es un mini-juego terminado al final de la clase.
- **El motor como temario avanzado**: módulos del motor (game loop, ECS, batching de sprites) documentados para enseñar arquitectura de motores.
- **Entrega de proyectos**: `motor export` genera un ejecutable o un `.zip` evaluable.

## 10. Roadmap por etapas

Estimaciones para **una persona a tiempo parcial (~10–15 h/semana)**. Con apoyo de IA se pueden acortar, pero el diseño y la depuración siguen siendo el cuello de botella.

### Etapa 0 — Fundaciones (2–3 semanas) ✅ completada
- Workspace de Cargo, CI (GitHub Actions: build + clippy + tests), formato y lints.
- Ventana con `winit`, game loop con **timestep fijo** + render interpolado, input de teclado/ratón, logging.
- **Hito:** ventana que limpia la pantalla a un color y muestra FPS.

### Etapa 1 — Render 2D (1–2 meses) ✅ completada
- `wgpu`: texturas, **sprite batching**, cámaras 2D, capas/orden Z, atlas, animación por frames.
- Texto con `fontdue` y atlas propio, debug draw (líneas, cajas).
- **Hito:** *Pong* y *Breakout* escritos en Rust puro.
- **Resultado:** Pong y Breakout se dibujan en 2 llamadas a la GPU; 50 000 sprites animados a ~600 FPS (meta: 60 FPS). Se añadieron capturas de pantalla (`MOTOR_SCREENSHOT`), base del futuro `screenshot` del servidor MCP.

### Etapa 2 — Núcleo del runtime (1–2 meses) ✅ completada
- ECS (`hecs`), jerarquía padre-hijo, transformaciones.
- Assets con handles y **hot reload** de imágenes/sonidos.
- Escenas y prefabs serializados, física 2D (`rapier2d`), audio (`kira`), tilemaps (importar Tiled/LDtk).
- **Hito:** juego de plataformas con 2–3 niveles cargados desde archivos.
- **Resultado:** `examples/plataformas` con 3 niveles, enemigos, monedas, pinchos, audio y parallax, todo descrito en JSON (decisión D5: JSON). La recarga en caliente cubre imágenes, sonidos, prefabs y niveles. Los tilemaps se escriben como texto con leyenda; la importación de Tiled/LDtk queda pendiente para cuando exista el editor (Etapa 4). Los assets del ejemplo se generan por código (`tools/generar_assets`).

### Etapa 3 — Scripting en Python (1–2 meses) ✅ completada
- Bindings PyO3, clase `Script`, eventos (`on_start`, `on_update`, `on_collision`…).
- Recarga en caliente, stubs `.pyi`, errores amigables.
- CLI: `motor new`, `motor run`.
- **Hito:** un alumno (o tú, fingiendo serlo) hace un juego top-down **solo en Python**.
- **Resultado:** `examples/mazmorra`, con 2 niveles, disparos, enemigos que persiguen, gemas, puertas, pociones, marcador y música, escrito solo en Python (4 scripts y archivos JSON). Python se incrusta en el ejecutable `motor` (crate `motor_cli`), que crea proyectos desde una plantilla (`motor new`) y los ejecuta (`motor run`). La API de Python usa nombres en inglés (`Input`, `Scene`, `Draw`, `Camera`, `Audio`, `Time`, `Game`, `Vec2`, `Entity`), y los mensajes y documentación van en español. Al guardar un `.py`, los objetos existentes cambian de clase y **conservan su estado**. Un error pausa el juego y muestra el archivo, la línea y una pista. El stub `.pyi` se escribe en `typings/` en cada `motor run` y una prueba comprueba que coincide con el módulo. Las pruebas del puente usan un modo sin ventana (`Headless`) que también servirá al futuro `run_game` del servidor MCP. **Pendiente:** el modo «aula» (límites de tiempo por script y módulos permitidos) y las consultas por lotes (§6.3), que se harán cuando un caso real los necesite.

### Etapa 4 — Editor/IDE v1 (2–3 meses) 🟡 prototipo listo
- Crear un IDE para la codificación, creación de sprites muy simples (pixel x pixel) y montar una escena con tileset / drag and drop.
- egui + viewport, jerarquía, inspector por reflexión, navegador de assets.
- Play/Pause/Step con restauración de escena, deshacer/rehacer por comandos.
- (opcional)Integración "abrir en VS Code/Antigravity".
- **Hito:** construir un nivel completo sin tocar archivos a mano.
- **Resultado (prototipo):** `motor ide [carpeta]` abre un **IDE propio** (crate `motor_ide`, egui/eframe con OpenGL para no duplicar wgpu), en la línea de las «consolas de fantasía»: todo en una ventana, pero con resoluciones libres. Si la carpeta no existe, crea el proyecto desde la plantilla. Tiene tres pestañas:
  - **Código:** editor de Python con resaltado, números de línea, sangría automática y «Nuevo script» con la clase lista.
  - **Sprites:** editor píxel a píxel con lápiz, goma, relleno, cuentagotas, línea y rectángulos; paleta propia de 32 colores, zoom, cuadrícula de hoja de sprites, vista previa animada y deshacer/rehacer.
  - **Mapas:** pinta el tilemap de una escena con pincel, relleno y goma, y edita la leyenda (letra → tile, sólido, prefab). Los prefabs se ven en el mapa con su sprite. También crea escenas, cambia su tamaño y conserva lo que no edita del JSON.

  **▶ Ejecutar** (F5) guarda todo y lanza `motor run` como proceso aparte. Su salida va a la consola del IDE. Al guardar con el juego abierto, se recarga en caliente. Un error de Python marca la línea en el editor, y un clic en la consola salta a ella. La plantilla de `motor new` pasó a usar un tilemap con imágenes, para que se pueda editar en el IDE desde el primer momento.
  
  **Pendiente para la v2:**
  - Juego dentro de la ventana del IDE, con Pausa/Paso.
  - Mover entidades sueltas con el ratón e inspector de componentes y prefabs, para cumplir del todo el hito «sin tocar archivos».
  - Autocompletado en el editor de código.
  - Editor de sonidos.
  - Importar Tiled/LDtk.
  - Varias capas de tiles.

### Etapa 5 — IA y herramientas (1 mes)
- Servidor MCP, `llms.txt`, plantillas con `AGENTS.md`/`CLAUDE.md`.
- Extensión ligera de VS Code (ejecutar juego, ver logs, snippets).
- **Hito:** pedirle a un agente "crea un enemigo que patrulle entre dos puntos" y que lo haga, lo ejecute y lo verifique.

### Etapa 6 — Exportación y piloto en clase (1 mes)
- `motor export` → ejecutable Windows/Linux con assets empaquetados (Python embebido).
- UI de juego básica (botones, menús, barras de vida).
- **Hito:** primer curso/taller real con alumnos; recoger feedback.

### Etapa 7 — Optimización (continua)
- Profiling con Tracy, sistemas en paralelo (scheduler multihilo), culling, instancing, pools de memoria.
- Benchmarks reproducibles (ej. 50 000 sprites a 60 FPS como meta 2D).

### Etapa 8+ — 3D y avanzado (6–12+ meses, opcional)
- Render 3D: glTF, materiales PBR, sombras, iluminación, animación esquelética.
- Cámara isométrica tipo ARPG, navmesh/pathfinding, partículas en GPU.
- Exportación Web (WebGPU + WASM; requiere resolver Python en Web: Pyodide o un lenguaje alternativo para ese target).
- Red/multijugador.

**Resumen de tiempos:** motor 2D usable con Python + editor + IA ≈ **9–14 meses** a tiempo parcial. 3D de calidad decente: **1–2 años adicionales**.

## 11. Riesgos y mitigaciones

| Riesgo | Mitigación |
|---|---|
| Alcance infinito ("un motor nunca se termina") | Cada etapa cierra con un juego; lista de no-objetivos explícita |
| Rendimiento de Python | Regla §6.3; APIs por lotes; sistemas críticos en Rust |
| Curva de Rust (lifetimes, borrow checker) | Empezar con patrones simples (ECS, handles en vez de referencias) |
| Editor consume todo el tiempo | Editor mínimo; aprovechar VS Code para código |
| Depender de la IA sin entender el código | La IA propone; tú revisas y documentas cada módulo (también sirve como material de clase) |
| Cambios de API rompen proyectos de alumnos | Versionado semántico; congelar API por semestre |

## 12. Métricas de éxito

- Un alumno sin experiencia hace un juego simple en **≤ 2 clases**.
- Arranque del editor **< 2 s**, recarga de script **< 300 ms**.
- 2D: **≥ 50 000 sprites a 60 FPS** en un portátil de gama media.
- Exportar un proyecto: **un solo comando**.
