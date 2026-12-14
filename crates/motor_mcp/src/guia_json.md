# Escenas, prefabs y componentes (JSON)

Todas las claves van en español. Rutas relativas al proyecto (`imagenes/x.png`).

## Escena (`escenas/*.json`)

```json
{
  "nombre": "Nivel 1",
  "fondo": "#14151f",
  "tilemap": {
    "imagen": "imagenes/tiles.png",
    "tile": [16, 16],
    "leyenda": {
      "#": { "tile": 1, "solido": true },
      "J": { "tile": 0, "prefab": "jugador" },
      "o": { "tile": 0, "prefab": "moneda" }
    },
    "filas": ["#####", "#J.o#", "#####"]
  },
  "entidades": [
    { "prefab": "limo", "nombre": "limo1", "posicion": [56, 24] },
    { "nombre": "juego", "componentes": { "script": "juego.Juego" } }
  ],
  "propiedades": { "siguiente": "escenas/nivel2.json" }
}
```

- `filas`: cada carácter es una celda; `.` y el espacio son celdas vacías. La fila 0 es la de arriba.
- `leyenda`: `tile` (número del dibujo en la hoja, de izquierda a derecha y de arriba abajo, desde 0),
  `solido` (no se atraviesa), `prefab` (crea esa entidad en el centro de la celda) y `componentes`.
- `tilemap` también admite `tamano` (tamaño de una celda en el mundo; por defecto el ancho del tile),
  `posicion` y `capa` (por defecto -10).
- Coordenadas: x a la derecha, y hacia arriba; (0, 0) es la esquina inferior izquierda del mapa.
  Centro de la celda (col, fila) = ((col + 0.5) × T, (filas − 1 − fila + 0.5) × T).
- Entidad suelta: `prefab`, `nombre` (para `Scene.find`), `posicion` [x, y], `rotacion` (grados),
  `escala` [x, y], `componentes` y `hijos` (lista de entidades con posición relativa al padre).

## Prefab (`prefabs/<nombre>.json`)

```json
{
  "nombre": "limo",
  "componentes": {
    "sprite": { "imagen": "imagenes/limo.png", "cuadro": [16, 16], "capa": 4 },
    "animador": { "animaciones": { "andar": { "desde": 0, "cuadros": 2, "fps": 4 } } },
    "colisionador": { "forma": "caja", "tamano": [12, 10] },
    "personaje": { "gravedad": 0 },
    "etiquetas": ["enemigo"],
    "script": { "clase": "limo.Limo", "velocidad": 40 }
  }
}
```

Un prefab puede heredar de otro con `"prefab": "otro"` y cambiar solo algunos componentes.
Una entidad de la escena con `"prefab"` puede cambiar componentes del prefab con sus propios `componentes`.

## Componentes del motor

| Componente | Campos |
|---|---|
| `sprite` | `imagen` **o** `forma` (`caja`, `circulo`; necesita `tamano`), `tamano` [w, h], `color` (`"#rrggbb"`, `"#rrggbbaa"` o [r, g, b] 0..1), `capa` (más alto = delante), `ancla` (`centro`, `abajo`, `arriba_izquierda`...), `cuadro` [w, h] (hoja de sprites), `indice`, `voltear_x`, `visible` |
| `animador` | `animaciones` { nombre: { `desde`, `cuadros`, `fps`, `bucle` (true) } }, `inicial`, `velocidad` (1) |
| `colisionador` | `forma` (`caja` con `tamano`, `circulo` con `radio`, `capsula` con `radio` y `alto`), `desplazamiento` [x, y], `sensor` (detecta pero no choca), `friccion`, `rebote` |
| `cuerpo` | `tipo` (`dinamico`: física y gravedad; `fijo`; `cinematico`: lo mueve un script), `gravedad` (escala), `sin_rotacion`, `velocidad` [x, y] |
| `personaje` | `gravedad` (escala; 0 en juegos vistos desde arriba). Se mueve con `self.velocity` y choca y se desliza por lo sólido |
| `etiquetas` | `["enemigo", "moneda"]`: para `Scene.find_all("enemigo")` y `otra.has_tag("enemigo")` |
| `script` | `"modulo.Clase"` o `{ "clase": "modulo.Clase", "campo": valor }` (los campos deben existir en la clase) |

Para que `on_collision` funcione, las dos entidades necesitan `colisionador`, y al menos una se
mueve (`personaje` o `cuerpo`). Con `sensor: true` se detecta el contacto sin bloquear el paso.

## Scripts (`scripts/*.py`)

```python
from motor import Script, Vec2


class Limo(Script):
    velocidad = 40.0            # campo: la escena o el prefab pueden cambiarlo

    def on_start(self):         # al aparecer
        self.inicio = self.position

    def on_update(self, dt):    # cada cuadro (dt en segundos)
        self.velocity = Vec2(self.velocidad, 0)

    def on_collision(self, otra):        # al empezar a tocar otra entidad
        if otra.has_tag("jugador"):
            print("¡Te pillé!")
```

Otros eventos: `on_fixed_update(dt)`, `on_collision_end(otra)`, `on_destroy()`. En el script:
`self.position`, `self.velocity`, `self.entity` (la `Entity`), `self.destroy()`. La API completa
(`Input`, `Draw`, `Scene`, `Camera`, `Audio`, `Time`, `Game`, `Vec2`, `Entity`, `Key`, `UI`,
`Save`) está en `typings/motor.pyi` (herramienta `referencia_api`). `print()` sale en la consola y
en `ejecutar_juego`.

- **Interfaz** (menús, botones, barras, marcadores): `UI`, en píxeles de la ventana y dentro de
  `on_update` (se dibuja cada cuadro). `UI.menu(["Jugar", "Salir"])` devuelve el número elegido
  (o `None`); `UI.button(...)` devuelve `True` al hacer clic; `UI.bar(pos, tamaño, valor, maximo)`.
- **Guardar** entre partidas: `Save.store("nombre", datos)` y `Save.load("nombre", defecto)`
  (JSON en `partidas/`).

## Modo aula (`proyecto.json`)

`"aula": {"tiempo_maximo": 2, "modulos": ["math", "random"]}`: un script que tarda más de
`tiempo_maximo` segundos en un cuadro se detiene con `ScriptTimeout` (suele ser un bucle infinito:
`on_update` ya se repite cada cuadro), y solo se pueden importar los módulos de la lista, `motor`
y los scripts del proyecto. Respeta la lista: no propongas otros módulos.
