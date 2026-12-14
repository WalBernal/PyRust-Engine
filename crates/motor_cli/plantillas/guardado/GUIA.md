# Guía: guardar y cargar

**Qué aprenderás:** a guardar datos que duran entre partidas (récords, opciones,
progreso) con `Save`, y cómo se ven por dentro.

## Cómo funciona

Abre `scripts/juego.py`.

- `Save.load("progreso", {...})` lee lo guardado con ese nombre. Si es la primera vez
  (no hay nada), devuelve el valor por defecto que le das.
- `Save.store("progreso", datos)` lo guarda. Se crea el archivo `partidas/progreso.json`:
  ábrelo en el IDE para ver qué hay dentro. Es JSON, como las escenas.
- Se pueden guardar números, textos, `True`/`False`, `None`, listas y diccionarios.
- `Save.delete("progreso")` lo borra y `Save.exists("progreso")` dice si existe.
- Al terminar, si tu tiempo es mejor que el récord, se guarda el nuevo. Cierra el juego
  y vuelve a abrirlo: ¡el récord sigue ahí!

## Prueba

1. Ejecuta (F5) y recoge las monedas. Juega otra vez (R) e intenta batir el récord.
2. Abre `partidas/progreso.json`, cambia el récord a `1.0` y guarda. Ejecuta otra vez.

## Retos

1. Guarda también **cuántas monedas** has recogido en total sumando todas las partidas.
2. Guarda el nombre de quien tiene el récord (pídelo con letras: `Input.key_pressed`).
3. Guarda una opción: con M se quita o pone la música, y el juego lo recuerda.
4. Difícil: un botón «Continuar» que vuelva a poner al jugador donde estaba
   (pista: guarda `[x, y]` de su posición).

> Al exportar el juego (botón **Exportar**), la carpeta `partidas/` no se copia: cada
> persona que juegue empieza de cero.
