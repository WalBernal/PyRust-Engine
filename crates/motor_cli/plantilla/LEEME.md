# {{titulo}}

Juego hecho con **Motor** en Python.

## Abrir el IDE

```
motor ide
```

El IDE tiene tres pestañas:

- **Código**: los scripts de Python.
- **Sprites**: dibuja las imágenes de `imagenes/` píxel a píxel.
- **Mapas**: pinta las escenas con las letras de la leyenda.

**F5** (o ▶ Ejecutar) guarda todo y abre el juego. Mientras el juego está
abierto, cada vez que guardas (Ctrl+S) el cambio se ve al momento: los scripts
conservan su estado y las imágenes y escenas se recargan. Si un script falla,
el juego se detiene; el error aparece en la consola del IDE y, al hacer clic,
te lleva a la línea. Corrígelo, guarda y sigue.

Sin el IDE: `motor run` ejecuta el juego y puedes editar los archivos con
cualquier editor (VS Code tiene autocompletado gracias a `typings/`).

## Carpetas

| Carpeta | Qué hay |
|---|---|
| `proyecto.json` | Título, tamaño de la ventana, escena inicial, cámara, gravedad |
| `escenas/` | Niveles: un mapa de letras (tilemap) y otras entidades |
| `prefabs/` | Entidades "plantilla" que se repiten (`jugador`, `moneda`...) |
| `scripts/` | El código del juego, en Python |
| `imagenes/` | Sprites y hojas de tiles (PNG) |
| `typings/` | Ayuda para el autocompletado (no hace falta tocarlo) |

## El mapa

Cada letra de `filas` es una celda; la `leyenda` dice qué es cada letra:

```json
"leyenda": {
  ".": { "tile": 0 },
  "#": { "tile": 1, "solido": true },
  "o": { "tile": 0, "prefab": "moneda" }
}
```

`tile` es el número del dibujo en la hoja de tiles (empezando en 0, de
izquierda a derecha), `solido` hace que no se pueda atravesar y `prefab` crea
esa entidad en la celda. En la pestaña **Mapas** del IDE todo esto se hace con
el ratón.

## Un script

```python
from motor import Script, Input

class Jugador(Script):
    velocidad = 120.0          # campo: el prefab o la escena pueden cambiarlo

    def on_start(self):        # una vez, al aparecer
        self.vidas = 3

    def on_update(self, dt):   # en cada cuadro
        self.velocity = Input.vector() * self.velocidad

    def on_collision(self, otra):   # al empezar a tocar otra entidad
        if otra.has_tag("enemigo"):
            self.vidas -= 1
```

Una entidad usa el script con el componente `"script"`:

```json
"script": { "clase": "jugador.Jugador", "velocidad": 140 }
```

## Componentes de una entidad

| Componente | Ejemplo |
|---|---|
| `sprite` | `{ "imagen": "imagenes/jugador.png" }` o `{ "forma": "circulo", "tamano": [16, 16], "color": "#ff0000" }` |
| `colisionador` | `{ "forma": "caja", "tamano": [16, 16] }`, `{ "forma": "circulo", "radio": 8, "sensor": true }` |
| `personaje` | `{ "gravedad": 0 }`: se mueve con `velocity` y choca con las paredes |
| `cuerpo` | `{ "tipo": "dinamico" }` (o `fijo`, `cinematico`): física de verdad |
| `animador` | `{ "animaciones": { "andar": { "desde": 0, "cuadros": 4, "fps": 8 } } }` |
| `etiquetas` | `["enemigo", "volador"]` |
| `script` | `"modulo.Clase"` o `{ "clase": "modulo.Clase", "campo": valor }` |

La lista completa de funciones (`Input`, `Draw`, `Scene`, `Camera`, `Audio`...)
está en `typings/motor.pyi`.
