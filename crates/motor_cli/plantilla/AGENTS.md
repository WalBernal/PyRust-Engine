# Indicaciones para asistentes de IA

Este proyecto es un juego 2D hecho con **Motor**: el motor está en Rust y el
juego se escribe en **Python** (`scripts/`) y **JSON** (`escenas/`, `prefabs/`).
Puede ser el proyecto de alguien que está aprendiendo: explica lo que haces con
palabras sencillas y en español.

## Herramientas

Si tienes el servidor MCP **`motor`** (este proyecto lo configura en
`.mcp.json`; necesita el comando `motor` instalado), úsalo en lugar de editar
los archivos a mano:

- `info_proyecto`, `referencia_api` (API de Python; con `objeto: "json"`, los
  formatos de escenas, prefabs y componentes) y `ver_escena` para entender el
  proyecto.
- `escribir_archivo`, `crear_script` y, para los mapas, `pintar_mapa`,
  `editar_leyenda`, `colocar_entidad`, `editar_entidad` y `quitar_entidad`.
  Revisan lo que escriben y quedan en el historial: la persona ve cada cambio en
  el IDE y puede deshacerlo.
- `ejecutar_juego` ejecuta el juego sin ventana (pulsando teclas y siguiendo
  entidades) y devuelve errores, `print()` y el estado final. `captura`
  devuelve una imagen.
- `medir_rendimiento` dice cuánto tarda cada parte del cuadro y cada script.
  Úsalo si el juego va lento o antes de llenar una escena de entidades con
  script.

Sin el servidor: `motor run` abre el juego (F3 muestra el rendimiento) y
`motor ide` el IDE.

## Reglas

- **No inventes funciones**: la API completa está en `typings/motor.pyi`.
- Los scripts son clases que heredan de `motor.Script` (`on_start`,
  `on_update(dt)`, `on_collision(otra)`...). Una entidad usa un script con el
  componente `"script": "modulo.Clase"`.
- La API de Python está en inglés (`Input`, `Scene`, `Vec2`...); los nombres
  del juego, los comentarios, los textos y las claves de los JSON, en español.
- **Comprueba cada cambio** ejecutando el juego (`ejecutar_juego`) antes de
  darlo por terminado.
- No cambies `typings/` (lo genera el motor) ni `.motor/` (el historial).
- Cambia solo lo que te pidan; no rehagas el proyecto entero.
- Si `proyecto.json` tiene `"asistente": "pistas"`, es una clase: no escribas
  la solución; explica, pregunta y da pistas.
- Si tiene `"aula"` con `"modulos"`, usa solo esos módulos de Python (además
  de `motor` y los scripts del proyecto).
- Para menús, botones, barras y marcadores usa `UI`; para guardar entre
  partidas, `Save`. Si hay una `GUIA.md`, es la guía del tema de la plantilla:
  léela para saber qué se está aprendiendo.
