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
| IDE propio: código, sprites, mapas y escenas en una ventana | Un IDE de código completo (depurador paso a paso, refactorizaciones, plugins) |
| Exportar a Windows y Linux (Web como meta posterior) | Multijugador en red (se evalúa en etapa 9+) |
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
│  ├─ motor_ide/       # IDE propio (egui): código, sprites, mapas, escenas, consola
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
| IDE | `egui` / `eframe` (OpenGL) | Modo inmediato, rápido de iterar. OpenGL para no arrastrar una segunda versión de `wgpu` |
| Profiling | `tracy` (`tracing-tracy`) | Ver cuadro por cuadro dónde se va el tiempo |

## 5. Decisiones abiertas

| # | Decisión | Opciones | Recomendación inicial |
|---|---|---|---|
| D1 | ¿2D o 3D primero? | 2D / 3D | **2D.** 3D multiplica el trabajo ×3–5 (materiales, sombras, animación esquelética, culling). |
| D2 | ECS propio o librería | Propio / `hecs` / `bevy_ecs` | Empezar con **`hecs`**; escribir un ECS propio como módulo didáctico en paralelo y reemplazar si vale la pena. |
| D3 | Lenguaje de scripting | Python / Lua / Rhai / WASM | **Python** por la docencia. Costo: exportar a Web es difícil y las llamadas Python↔Rust son caras (ver §6.3). |
| D4 | ¿Para qué C? | Núcleo / solo ABI | **Solo ABI** para plugins y bindings. Mantener el núcleo en un solo lenguaje reduce mucho la complejidad. |
| D5 | Formato de escenas | RON / JSON | ✅ **JSON** (decidido en la Etapa 2): lo entienden la IA, los editores y cualquier lenguaje; claves en español. |
| D6 | Editor de código | Propio / VS Code | ✅ **IDE propio** (decidido en la Etapa 4): código, sprites y escenas en la misma ventana, como las «consolas de fantasía». VS Code (y Antigravity, Cursor) sigue funcionando como alternativa gracias a los stubs `.pyi`, pero ya no se desarrolla una extensión para él. |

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
- **Stubs `.pyi` generados** desde Rust → autocompletado y ayuda en el IDE (Etapa 5) y en VS Code/Antigravity, y contexto preciso para la IA.
- **Errores amigables:** traza de Python con el archivo y línea del alumno, sin ruido de Rust; el juego se pausa en lugar de cerrarse.
- **Modo "aula"** (✅ Etapa 7): `"aula": {"tiempo_maximo": 2, "modulos": [...]}` en `proyecto.json`. Un script que tarda demasiado en un cuadro se detiene con su línea y una pista, y solo se pueden importar los módulos de la lista (más `motor` y los scripts del proyecto).

### 6.3 Regla de rendimiento

Cruzar la frontera Python↔Rust cuesta (~cientos de ns por llamada). Por eso:

- Python decide **qué** hacer (lógica, estados, eventos); Rust hace **el trabajo masivo** (mover 10 000 partículas, física, render).
- APIs por lotes: `query(Posicion, Velocidad)` devuelve vistas/arrays (NumPy opcional) en lugar de una llamada por entidad.
- Si un script se vuelve cuello de botella, se reescribe como sistema en Rust con la misma interfaz.

## 7. Editor

> **Cambio de rumbo (Etapa 4):** el editor es un **IDE propio** donde se programa, se dibujan los sprites y se montan las escenas, sin depender de VS Code o Antigravity. La v1 (prototipo) ya existe (`motor ide`, ver Etapa 4); la v2 es la Etapa 5.

Una sola ventana, organizada por pestañas de trabajo (como las «consolas de fantasía», pero sin límite de resolución):

- **Código:** editor de Python con resaltado, comprobación de errores mientras se escribe, autocompletado de la API `motor` y ayuda en línea.
- **Sprites:** dibujo píxel a píxel, hojas de animación y paleta.
- **Escenas:** tilemap por capas, entidades que se colocan y mueven con el ratón, **inspector** de componentes (los campos de los scripts de Python también aparecen) y editor de prefabs.
- **Sonido** *(más adelante)*: efectos simples generados con parámetros, en la línea de `tools/generar_assets`.
- **Proyecto:** árbol de archivos con vista previa, crear/renombrar/borrar, y arrastrar imágenes y sonidos desde fuera.
- **Ejecutar / Pausa / Paso:** primero en una ventana aparte (v1) y, más adelante, dentro del IDE; al detenerlo, la escena vuelve a su estado original.
- **Consola** (logs y errores de Python con salto a la línea) y **profiler** básico (FPS, tiempo por sistema).
- **Deshacer/rehacer** basado en comandos (todo cambio = comando serializable; esto también lo reutiliza la IA).
- Opcional: «Abrir en VS Code» para quien prefiera su editor de siempre.

## 8. Integración con IA

La idea no es meter un chat dentro del editor, sino hacer que **el motor sea operable por cualquier agente**:

1. **Servidor MCP (`motor_mcp`, ✅ Etapa 6)** que expone herramientas (con nombres en español, como el resto del proyecto):
   - Conocer: `info_proyecto`, `referencia_api`, `leer_archivo`, `ver_escena`, `revisar_proyecto`
   - Cambiar: `escribir_archivo`, `crear_script`, `crear_escena`, `pintar_mapa`, `editar_leyenda`, `colocar_entidad`, `editar_entidad`, `quitar_entidad`
   - Comprobar: `ejecutar_juego` (sin ventana: errores, `print()`, posiciones y estado final), `medir_rendimiento` (Etapa 8), `captura`
   - Historial: `historial_cambios`, `deshacer_cambio`
   - Pendientes: `run_tests` y `profile_frame`
   
   Así Claude Code, Gemini CLI/Antigravity u otro cliente MCP pueden crear niveles, depurar y probar el juego directamente.
2. **Documentación para máquinas:** `llms.txt`, stubs `.pyi`, ejemplos cortos y un `AGENTS.md`/`CLAUDE.md` en cada plantilla de proyecto.
3. **Escenas en texto** y **comandos del IDE serializables** → la IA edita con las mismas operaciones que el usuario (con deshacer). El IDE ya recarga los archivos que cambian fuera de él, así que se ve en vivo lo que hace el agente.
4. **Panel opcional de asistente** en el IDE que use el mismo MCP (proveedor configurable). Se hace al final: es lo más fácil y lo menos diferencial.

Uso docente: modo en que la IA **explica y da pistas** en vez de escribir la solución (configurable por el profesor en la plantilla).

## 9. Uso educativo

- **Plantillas** por tema (✅ Etapa 7): movimiento, colisiones, máquinas de estado, IA de enemigos, UI, guardado. Se eligen en «Nuevo juego» o con `motor new --plantilla <tema>`.
- **Guías progresivas**: cada guía es un mini-juego terminado al final de la clase. Cada plantilla trae una `GUIA.md` con qué se aprende, cómo funciona, qué probar y retos de menos a más.
- **El motor como temario avanzado**: módulos del motor (game loop, ECS, batching de sprites) documentados para enseñar arquitectura de motores.
- **Entrega de proyectos**: `motor export` (o el botón **Exportar**) genera un ejecutable o un `.zip` evaluable (✅ Etapa 7).
- **Ordenadores de clase**: `motor empaquetar` prepara una carpeta con el IDE, el comando y Python, sin instalar nada (✅ Etapa 7).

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

### Etapa 4 — Editor/IDE v1 (2–3 meses) ✅ completada (prototipo; el hito se cumplió en la Etapa 5)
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
  
  Lo que falta para el hito (entidades, inspector, prefabs) y las mejoras de estética y uso pasan a la **Etapa 5**.

### Etapa 5 — IDE v2: estética, facilidad de uso y código fiable (1–2 meses) ✅ completada
Se hace **antes** que la IA y el piloto en clase por dos razones:
- El IDE es lo primero que verá un alumno.
- El MCP y el panel de asistente reutilizarán las operaciones del IDE (comandos con deshacer). Si el IDE se rehace después, habría que rehacerlos también.

- **Estética coherente:**
  - Iconos propios dibujados para el IDE (no emojis de fuente), tipografía y espaciado uniformes.
  - Barra de herramientas con iconos y descripciones al pasar el ratón.
  - Tema claro/oscuro.
  - El IDE recuerda la disposición de los paneles y el último proyecto.
- **Más intuitivo:**
  - Pantalla de bienvenida: proyectos recientes, «Nuevo proyecto» desde plantillas y «Abrir ejemplo».
  - Árbol de proyecto único con vista previa, para crear, renombrar y borrar archivos desde el IDE, y arrastrar imágenes y sonidos desde fuera.
  - Pestañas de archivos abiertos.
  - Diálogos de abrir/guardar del sistema.
  - Atajos visibles en los menús y un recorrido guiado la primera vez.
- **Código que funciona antes de ejecutarlo:**
  - Comprobación de sintaxis mientras se escribe, con `compile()` de Python en el mismo proceso del IDE; los errores se subrayan en rojo.
  - Al pulsar ▶ Ejecutar se revisan todos los scripts, escenas y prefabs. Si algo falla, no se lanza el juego y se muestra el archivo y la línea (también los errores de JSON).
  - Autocompletado y ayuda de la API `motor` a partir del stub `.pyi`.
  - Buscar/reemplazar, comentar líneas (Ctrl+/) e ir a la definición de una clase o función del proyecto.
- **Escenas completas:**
  - Colocar, mover y borrar entidades con el ratón.
  - Inspector de componentes y de los campos de los scripts.
  - Editor de prefabs.
  - Varias capas de tiles.
  - Importar mapas de Tiled/LDtk *(opcional)*.
- **Juego:** Pausa/Paso. El juego dentro de la ventana del IDE es opcional en esta etapa; si complica demasiado, se queda para después.
- **Calidad:** pruebas automáticas de la interfaz (`egui_kittest`) y capturas en el CI para que el IDE no se rompa sin que nadie lo note.
- **Hito:** construir un nivel completo (mapa, enemigos con su script, prefabs y sprites) **sin salir del IDE ni tocar archivos a mano**. Además, alguien que no conoce el motor hace un juego pequeño desde la plantilla sin pedir ayuda sobre la interfaz.
- **Resultado:**
  - **Bienvenida y proyecto:** `motor ide` sin carpeta abre la bienvenida (recientes, «Abrir carpeta…» con el diálogo del sistema, «Nuevo juego» desde la plantilla). Un solo árbol de proyecto sustituye a las listas de cada pestaña: crea, renombra (y actualiza las referencias en escenas y prefabs), borra a `.papelera/`, marca la escena inicial, previsualiza imágenes y acepta imágenes y sonidos arrastrados desde fuera. Los archivos abiertos van en pestañas, con aviso si hay cambios sin guardar al cerrar.
  - **Estética:** iconos vectoriales propios (módulo `icons`, sin emojis de fuente), barras de herramientas con descripciones, tema claro/oscuro y una guía la primera vez. Las preferencias se guardan en `%APPDATA%\motor\ide.json` (o `~/.config/motor/ide.json`), y eframe recuerda la ventana.
  - **Código fiable:** `motor_python::check_syntax` compila el script con `compile()` en el proceso del IDE, sin ejecutarlo, y traduce los mensajes más comunes. Además, el IDE lee el stub `motor.pyi` para comprobar los nombres de la API y sugerir el correcto. Los errores se subrayan mientras se escribe (con 350 ms de espera) y se listan bajo el editor. Antes de ejecutar, `check_project` revisa todos los scripts, escenas y prefabs (JSON mal escrito, y prefabs, imágenes, sonidos, scripts o clases que no existen); si hay errores, el juego no se lanza y el editor salta al primero.
  - **Editor:** autocompletado y ayuda de la API, buscar/reemplazar, comentar líneas e ir a la definición dentro del proyecto. Los prefabs tienen un panel con vista previa, la ayuda de cada componente y botones para añadirlos.
  - **Escenas:** herramienta «Mover entidades» para seleccionar, arrastrar, duplicar y borrar las entidades sueltas (`"entidades"` del JSON), con inspector de posición, rotación, escala y componentes, todo con deshacer.
  - **Pausa/Paso:** el IDE lanza el juego con `MOTOR_CONTROL=1` y le envía `pausa`, `seguir` y `paso` por la entrada estándar. El juego sigue dibujándose en pausa, y «paso» avanza exactamente un `fixed_update`. Como el juego es otro proceso, la escena original nunca se modifica: detenerlo ya equivale a restaurarla.
  - **Calidad:** pruebas de la interfaz con `egui_kittest` (sin ventana ni GPU, así que corren en el CI): crear un proyecto desde la bienvenida, ver un error al escribir y al ejecutar, autocompletar y guardar, y editar entidades con deshacer. Las capturas de la documentación se generan con `MOTOR_SCREENSHOT` y `MOTOR_IDE_CONFIG`.
  - **Pendiente:** varias capas de tiles, importar de Tiled/LDtk, un inspector con los campos propios de cada script (hoy se editan como JSON en el inspector de componentes), el juego dentro de la ventana del IDE y las capturas automáticas en el CI. La segunda parte del hito (alguien que no conoce el motor) se comprobará en el piloto de la Etapa 7.

### Etapa 6 — IA y herramientas (1 mes) ✅ completada
- Servidor MCP con las mismas operaciones que el IDE (crear script, pintar mapa, colocar entidad, ejecutar, `get_logs`, `screenshot`).
- `llms.txt`, plantillas con `AGENTS.md`/`CLAUDE.md`.
- El IDE muestra en vivo lo que cambia el agente y permite deshacerlo.
- Panel de asistente en el IDE *(opcional)*, con el modo docente «explicar y dar pistas».
- **Hito:** pedirle a un agente "crea un enemigo que patrulle entre dos puntos" y que lo haga, lo ejecute y lo verifique.
- **Resultado:**
  - **`motor mcp [carpeta]`** (crate `motor_mcp`): servidor MCP por *stdio* escrito a mano (JSON-RPC 2.0 con `initialize`, `ping`, `tools/list` y `tools/call`; versiones del protocolo de 2024-11-05 a 2025-11-25), sin depender de un runtime asíncrono. Al conectarse, el agente recibe instrucciones con el flujo recomendado: conocer, cambiar y **comprobar siempre ejecutando**.
  - **Las mismas operaciones que el IDE**: las herramientas de escena usan el modelo del editor de mapas (`motor_ide::tilemap`), y cada archivo que se escribe pasa por la misma revisión que el IDE hace antes de ejecutar (`motor_ide::check`), así que el agente ve los errores en el momento.
  - **Ejecutar sin ventana**: `ejecutar_juego` lanza `motor __ejecutar`, otro proceso que simula el juego cuadro a cuadro con `Headless` (si un script se cuelga, se cierra por tiempo y el servidor sigue vivo). Puede pulsar teclas en intervalos y seguir entidades por nombre o etiqueta. Devuelve los errores (archivo, línea y pista), los `print()` y mensajes del motor con el segundo en que pasaron, y el estado final de las entidades con los campos de sus scripts (`motor_python::entities`). Para esto, el runtime sin ventana ahora comprueba las imágenes y lee su tamaño en lugar de fallar, y `print()` se captura para no ensuciar el canal de MCP. `captura` abre el juego con `MOTOR_SCREENSHOT` y devuelve el PNG.
  - **Historial y deshacer**: antes de escribir, el servidor guarda una copia en `.motor/cambios/` (`motor_ide::journal`). El IDE lee ese registro: anuncia cada cambio en la consola, recarga el archivo y, en la ventana «Cambios del agente», permite abrirlo o deshacerlo (también con la herramienta `deshacer_cambio`).
  - **Modo docente**: `"asistente": "pistas"` en `proyecto.json` deja solo las herramientas de lectura y comprobación, y las instrucciones piden explicar, preguntar y dar pistas en vez de escribir la solución.
  - **Documentación para máquinas**: `llms.txt` en el repositorio; los proyectos nuevos traen `AGENTS.md`, `CLAUDE.md` (que lo importa), `.mcp.json` (Claude Code encuentra el servidor solo) y `.gitignore`. La guía de formatos JSON para el agente está en `crates/motor_mcp/src/guia_json.md`.
  - **Hito** comprobado con una prueba automática (`crates/motor_cli/tests/mcp.rs`) que habla con `motor mcp` como un agente: crea el script del guardia, lo coloca, lo ejecuta y verifica que va y vuelve; después provoca un error, lo ve con su línea y deshace el cambio.
  - **Pendiente:** el panel de asistente dentro del IDE (opcional), `run_tests` y `profile_frame`, simular el ratón en `ejecutar_juego` y un límite de tiempo por script dentro del juego (llegará con el modo «aula» de la Etapa 7). Probar el hito con agentes reales (Claude Code, Gemini CLI) en un proyecto de clase.

### Etapa 7 — Exportación y piloto en clase (1 mes) ✅ completada (falta el taller)
- `motor export` y botón **Exportar** en el IDE → ejecutable Windows/Linux con assets empaquetados (Python embebido).
- Instalador o `.zip` del IDE para alumnos, con Python incluido, para que no haya que instalar nada más.
- UI de juego básica (botones, menús, barras de vida).
- Modo «aula» (§6.2) y plantillas por tema (§9).
- **Hito:** primer curso/taller real con alumnos; recoger feedback (sobre todo del IDE).
- **Resultado:**
  - **Exportar:** `motor export [carpeta] [--destino] [--zip]` y el botón **Exportar** del IDE (que antes revisa el proyecto, como al ejecutar) crean una carpeta con el juego en `juego/` (sin `typings/`, `partidas/`, `AGENTS.md`...), el ejecutable con el nombre del juego y **Python incluido**. En Windows: `python3XX.dll`, `vcruntime`, la biblioteca estándar en un zip (sin pruebas, `tkinter`, `idlelib`...) y un `python3XX._pth`, que aísla a Python de cualquier otro instalado (unos 18 MB). En Linux: `libpython` en `lib/`, la biblioteca estándar en `python/` y un `.sh` que fija `LD_LIBRARY_PATH` y `PYTHONHOME`. El ejecutable es `motor-ide`, un segundo binario de `motor_cli` sin ventana de consola: sin argumentos, si encuentra el marcador `.exportado-con-motor` a su lado, juega; si no, abre el IDE. Sin consola, los errores van a `motor-error.txt`. Exportar otra vez reemplaza la exportación anterior, pero nunca vacía una carpeta ajena. El zip se escribe con un módulo propio (`flate2` + `crc32fast`).
  - **Paquete para clase:** `motor empaquetar [carpeta] [--ejemplos <carpeta>] [--zip]` reúne `Motor IDE.exe`, `motor.exe` y el mismo Python. Exportar desde el paquete copia su Python. La bienvenida del IDE muestra los ejemplos del paquete. El flujo de GitHub Actions «Paquete para clase» (manual o con etiquetas `v*`) lo genera para Windows y Linux. Se eligió una carpeta o zip portátil en vez de un instalador: se copia a un pendrive o a una carpeta compartida y no pide permisos de administrador.
  - **UI de juego:** `UI` en Python, de modo inmediato como `Draw` y en píxeles de la ventana: `label`, `panel`, `bar`, `button` (el clic cuenta al soltar sobre el mismo botón) y `menu` (ratón o flechas/WASD + Enter; devuelve la opción elegida). Colores y tamaño se cambian con atributos (`UI.accent_color`...). Está escrita en Python sobre `Draw` e `Input`, así que sirve también para leerla en clase.
  - **Guardar:** `Save.store/load/exists/delete` guardan JSON (con escritura atómica) en `partidas/` del proyecto.
  - **Modo aula:** un hilo vigilante de Rust mide cuánto lleva cada llamada a los scripts. Si pasa del límite, interrumpe el hilo principal de Python con una señal (`_thread.interrupt_main`) y el script recibe `ScriptTimeout`, que hereda de `BaseException` para que un `except Exception` no la trague. Funciona en `motor run`, en el juego exportado y en `ejecutar_juego` del MCP. Los módulos permitidos se comprueban con un `__import__` propio (solo para imports de los scripts del alumno) y el IDE los marca antes de ejecutar.
  - **Plantillas por tema:** `plantillas/<tema>/` añade o sustituye archivos de la básica: `movimiento`, `colisiones`, `estados`, `enemigos`, `interfaz` y `guardado`, cada una con `GUIA.md`. La bienvenida del IDE tiene un selector de plantilla y abre la guía al crear el proyecto. Una prueba (`tests/plantillas.rs`) crea cada plantilla, la revisa como el IDE y la ejecuta sin ventana con teclas simuladas.
  - **Pendiente:** el taller con alumnos (el hito), un instalador `.msi` si hiciera falta, firmar el ejecutable (Windows SmartScreen avisa de programas sin firmar) y un paquete para macOS.

### Etapa 8 — Optimización (continua) ✅ primera ronda completada
- Profiling con Tracy, sistemas en paralelo (scheduler multihilo), culling, instancing, pools de memoria.
- Benchmarks reproducibles (ej. 50 000 sprites a 60 FPS como meta 2D).
- **Resultado** (detalles y números en [rendimiento.md](rendimiento.md)):
  - **Profiler propio** (`motor_core::profile`): zonas anidadas por hilo (`profile::zone("física")`), contadores, un informe cada medio segundo y un resumen de toda la partida. Apagado no cuesta nada (una comprobación por zona). Cada clase de Python tiene su zona, con el número de entidades que la usan. Con la característica `tracy`, las zonas se mandan también a Tracy.
  - **Dónde se ve:** F3 en el juego (panel dibujado por el motor), el panel «Rendimiento» del IDE (el juego manda `@motor-perfil {json}` por su salida cuando el IDE le pide `perfil`), `motor run --perfil` (resumen al cerrar) y la herramienta MCP `medir_rendimiento` (cumple el `profile_frame` pendiente de la Etapa 6).
  - **`motor bench`**: escenarios `sprites` y `entidades` (50 000, con ventana, en un proceso hijo cada uno) y `scripts` y `fisica` (1 000, sin ventana), con calentamiento, tabla, `--detalle` y `--json`.
  - **Optimizaciones medidas:** transformaciones sin `HashMap` (6,47 → 0,30 ms con 50 000 entidades), culling en el ECS y en el renderizador, y ordenar por claves aparte, sin ordenar si ya viene en orden (0,41 → 0,07 ms). Resultado: `entidades` de 104 a 655 FPS y `sprites` de 589 a 728 FPS. La meta de 50 000 sprites a 60 FPS se cumple con un cuadro de 1,4 ms. El instancing ya existía desde la Etapa 1.
  - **Descartado tras medir:** preparar instancias con rayon (igual o más lento: el paso copia memoria, no calcula), la física paralela de rapier (más lenta con 1 000 y 3 000 cuerpos), el planificador multihilo (los sistemas del motor ya suman menos de 1 ms; lo caro es Python, que va en un hilo por el GIL) y los pools de memoria (las listas grandes ya se reutilizan entre cuadros).
  - **Arreglo:** el juego lanzado desde el IDE podía quedarse congelado al arrancar. El hilo que lee las órdenes del IDE espera en la entrada estándar, y Python, al iniciarse, consulta esa entrada: en Windows esa consulta espera a la lectura. Ahora Python arranca antes que ese hilo.
  - **Pendiente:** el tiempo de la GPU (timestamp queries), escenarios con tiles y texto, y `motor bench` en el CI con un margen amplio.

### Etapa 9+ — 3D y avanzado (6–12+ meses, opcional)
- Render 3D: glTF, materiales PBR, sombras, iluminación, animación esquelética.
- Cámara isométrica tipo ARPG, navmesh/pathfinding, partículas en GPU. El IDE necesitaría una vista 3D de la escena.
- Exportación Web (WebGPU + WASM; requiere resolver Python en Web: Pyodide o un lenguaje alternativo para ese target).
- Red/multijugador.

**Resumen de tiempos:** motor 2D usable con Python + IDE + IA ≈ **10–16 meses** a tiempo parcial. 3D de calidad decente: **1–2 años adicionales**.

## 11. Riesgos y mitigaciones

| Riesgo | Mitigación |
|---|---|
| Alcance infinito ("un motor nunca se termina") | Cada etapa cierra con un juego; lista de no-objetivos explícita |
| Rendimiento de Python | Regla §6.3; APIs por lotes; sistemas críticos en Rust |
| Curva de Rust (lifetimes, borrow checker) | Empezar con patrones simples (ECS, handles en vez de referencias) |
| El IDE consume todo el tiempo | Alcance cerrado por etapa (v1 prototipo, v2 pulido); nada de depurador ni plugins; VS Code sigue sirviendo como alternativa para el código |
| El IDE se rompe sin que nadie lo note | Pruebas de interfaz y capturas automáticas en el CI (Etapa 5) |
| Depender de la IA sin entender el código | La IA propone; tú revisas y documentas cada módulo (también sirve como material de clase) |
| Cambios de API rompen proyectos de alumnos | Versionado semántico; congelar API por semestre |

## 12. Métricas de éxito

- Un alumno sin experiencia hace un juego simple en **≤ 2 clases**.
- Arranque del editor **< 2 s**, recarga de script **< 300 ms**.
- 2D: **≥ 50 000 sprites a 60 FPS** en un portátil de gama media.
- Exportar un proyecto: **un solo comando**.
