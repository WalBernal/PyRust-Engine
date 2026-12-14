# Rendimiento

Cómo medir lo que tarda un juego del motor, qué se optimizó en la Etapa 8 y qué
se probó sin éxito. Todo se mide con el mismo profiler (`motor_core::profile`).

## Cómo medir

| Dónde | Cómo | Para qué |
|---|---|---|
| En el juego | **F3** | Panel arriba a la derecha: FPS, tiempo de cada parte del cuadro y contadores. |
| En el IDE | Botón de la gráfica (junto a Guardar) | Lo mismo, con una gráfica del último minuto, mientras se edita. |
| Terminal | `motor run mi_juego --perfil` | Al cerrar, el resumen de toda la partida. |
| Terminal | `motor bench` | Escenarios fijos para comparar versiones del motor (ver abajo). |
| Agente de IA | Herramienta MCP `medir_rendimiento` | Sin ventana: tiempo de la lógica y de cada script, con pistas. |
| Tracy | `cargo build --release -p motor_cli --features tracy` | Línea de tiempo cuadro a cuadro en el visor [Tracy](https://github.com/wolfpld/tracy). |

### Las partes del cuadro

```text
assets                  recarga en caliente de imágenes y sonidos
lógica
  paso fijo             a 60 Hz (puede ejecutarse 0, 1 o más veces por cuadro)
    fixed_update        on_fixed_update de los scripts (una zona por clase)
    física              rapier2d
  animaciones
  update                on_update de los scripts (una zona por clase, con ×N entidades)
dibujo
  transformaciones      posiciones finales (padres e hijos, interpoladas)
  render                Game::render (o Draw de Python)
  mapas, sprites        lo que el motor dibuja solo
GPU
  preparar              cada sprite a su instancia (y los que están fuera de cámara se descartan)
  ordenar               por capa y textura
  subir                 copiar las instancias a la tarjeta y grabar las órdenes
presentar               mandar el cuadro a la pantalla
```

«Trabajo» es la suma de las partes. Lo que falta hasta los milisegundos del cuadro
es espera: con vsync, el motor espera a la pantalla (a 60 Hz, 16,7 ms por cuadro).
El tiempo que la tarjeta gráfica tarda en dibujar no se mide (haría falta
`timestamp queries` de wgpu).

Contadores: `entidades`, `cuadriláteros`, `llamadas de dibujo`, `sprites fuera de
cámara` (descartados por el ECS) y `fuera de la vista` (descartados por el
renderizador).

## Benchmarks: `motor bench`

```powershell
cargo build --release -p motor_cli
.\target\release\motor.exe bench                      # los cuatro escenarios, 5 s cada uno
.\target\release\motor.exe bench sprites --detalle    # uno, con todas sus zonas
.\target\release\motor.exe bench --json resultados.json
```

| Escenario | Qué hace | Ventana |
|---|---|---|
| `sprites` | 50 000 sprites anotados uno a uno con `ctx.draw` que rebotan por la pantalla | sí |
| `entidades` | 50 000 entidades con `SpriteRenderer`: la mitad fuera de cámara y 1 de cada 10 hija de otra | sí |
| `scripts` | 1 000 entidades con un script de Python que las mueve en `on_update` | no |
| `fisica` | 1 000 círculos dinámicos que caen y chocan | no |

`--cantidad N` cambia el número de sprites, entidades o cuerpos, y `--segundos S`
cuánto dura cada escenario. Antes de medir hay un segundo de calentamiento. Los
escenarios con ventana se ejecutan en un proceso aparte (winit solo permite una
ventana por proceso) y van con vsync desactivado. Sin ventana, los FPS son los que
daría la CPU sola. El JSON guarda la versión del motor, el tipo de compilación, el
sistema, la CPU, los hilos y la GPU. Compilado en modo debug, `motor bench` avisa
de que los números no sirven.

## Resultados de la Etapa 8

Windows 11, Intel Core de 20 hilos (familia 6, modelo 186), NVIDIA RTX 4050
Laptop (Vulkan), compilación release, 5 s por escenario.

| Escenario | Antes | Después | Cambio |
|---|---|---|---|
| `sprites` (50 000) | 589 FPS · 1,70 ms | **728 FPS · 1,37 ms** | +24 % |
| `entidades` (50 000) | 104 FPS · 9,57 ms | **655 FPS · 1,53 ms** | ×6,3 |
| `scripts` (1 000) | 1 356 FPS · 0,74 ms | 1 565 FPS · 0,64 ms | +15 % |
| `fisica` (1 000) | 1 625 FPS · 0,62 ms | 2 139 FPS · 0,47 ms | +32 % |

La meta del documento de diseño era 50 000 sprites a 60 FPS. Con 1,4 ms por cuadro
queda mucho margen: los 16,7 ms de un cuadro a 60 Hz dan para unas diez veces más.

Por partes (ms por cuadro):

| Parte | `sprites` antes | `sprites` después | `entidades` antes | `entidades` después |
|---|---|---|---|---|
| transformaciones | — | — | 6,47 | **0,30** |
| sprites (ECS) | — | — | 0,50 | 0,56 |
| preparar | 0,29 | 0,42 | 0,39 | 0,18 |
| ordenar | 0,41 | **0,07** | 0,42 | **0,02** |
| subir | 0,38 | 0,34 | 1,03 | **0,17** |
| presentar | 0,24 | 0,19 | 0,44 | 0,20 |

En `scripts` y `fisica` casi todo es el script de Python y rapier, que no se
tocaron. Su mejora viene de las transformaciones (de 0,08–0,10 ms a 0,002 ms). Entre
una ejecución y otra, esos dos escenarios varían un ±10 %.

### Qué se cambió

1. **Transformaciones** (`motor_scene::propagate_transforms`). Antes se copiaban
   todas a un `HashMap` cada cuadro y se resolvía cada entidad por separado. Ahora
   las entidades sin padre (casi todas) escriben su posición global directamente.
   Los hijos de una entidad sin padre usan la global ya calculada, y solo los nietos
   (y más abajo) suben por la jerarquía. Las listas se reutilizan entre cuadros.
   **6,47 → 0,30 ms** con 50 000 entidades.
2. **Descartar lo que no se ve** (culling), en dos sitios. El ECS no anota los
   sprites que quedan fuera de la cámara: con media escena fuera, se descartan unas
   32 000. El renderizador descarta también los cuadriláteros de `ctx.draw` fuera de
   la vista. Es una prueba conservadora con un círculo (el radio es la diagonal del
   sprite), así que un sprite girado nunca desaparece antes de tiempo.
3. **Ordenar sin mover datos.** El orden de dibujo (espacio, capa, textura) se
   guarda aparte de la instancia de 60 bytes. Si ya viene ordenado (lo normal:
   cada capa se anota seguida), no se ordena. Si no, se ordenan índices de 4 bytes
   y las instancias se copian una sola vez. **0,41 → 0,07 ms.**

### Qué se probó y se descartó

- **Preparar las instancias en paralelo** (rayon, en trozos de 4 096 cuadriláteros).
  Con 50 000 sprites, «preparar» tardaba 0,59 ms con 20 hilos y 0,60 ms con uno.
  Con todo el programa: 506 FPS en paralelo y 591 FPS con un hilo. El paso solo
  copia memoria (unos 3 MB por cuadro), así que no hay cálculo que repartir, y
  repartirlo cuesta. Se dejó la versión secuencial, más simple.
- **Física en paralelo** (característica `parallel` de rapier2d). Con 1 000 cuerpos:
  0,67 ms frente a 0,50 ms sin ella. Con 3 000: 2,38 ms frente a 2,14 ms. Más lenta
  en los dos casos, así que no se activa.
- **Un planificador de sistemas en varios hilos.** No se hizo: tras los cambios, los
  sistemas del motor suman menos de 1 ms con 50 000 entidades. El cuello de botella
  real de un juego de clase son los scripts de Python, y esos corren en un solo hilo
  por el GIL.
- **Pools de memoria.** Las listas grandes (instancias, claves, transformaciones) ya
  se reutilizan entre cuadros, así que no hace falta un asignador aparte.

## Consejos para los juegos en Python

- Un script sencillo cuesta menos de 1 µs por entidad y cuadro: en el escenario
  `scripts`, 1 000 entidades tardan 0,56 ms. Uno con más lógica, como el héroe de la
  Mazmorra, unos 20 µs. Cientos de entidades con script caben de sobra.
- Lo caro es buscar dentro de `on_update`: `Scene.find_all("enemigo")` en cada
  entidad y en cada cuadro multiplica entidades por entidades. Busca una vez en
  `on_start`, o haz el trabajo cada pocos cuadros.
- Para muchas cosas iguales que solo se mueven (partículas, balas), usa un único
  script que las dibuje con `Draw`, en lugar de una entidad con script por cada una.
- `medir_rendimiento` (MCP) y el panel del IDE dicen qué clase tarda más y cuántas
  entidades la usan.

## Pendiente

- Medir el tiempo de la GPU (`timestamp queries`).
- Escenarios de `motor bench` con mapas de tiles y texto.
- Llevar `motor bench` al CI para avisar si una versión empeora. En las máquinas de
  GitHub los números varían mucho, así que haría falta un margen amplio.
