# {{titulo}}

Juego hecho con **Motor** en Python.

## Ejecutar

```
motor run
```

Mientras el juego está abierto, guarda cualquier archivo y el cambio se ve al
momento: los scripts conservan su estado; las escenas y prefabs se recargan.
Si un script falla, el juego se detiene y muestra el error; corrígelo, guarda
y sigue. **F5** reinicia la escena.

## Carpetas

| Carpeta | Qué hay |
|---|---|
| `proyecto.json` | Título, tamaño de la ventana, escena inicial, cámara, gravedad |
| `escenas/` | Niveles: lista de entidades con sus componentes |
| `prefabs/` | Entidades "plantilla" que se repiten (`"prefab": "moneda"`) |
| `scripts/` | El código del juego, en Python |
| `typings/` | Ayuda para el autocompletado de VS Code (no hace falta tocarlo) |

## Un script

```python
from motor import Script, Input

class Jugador(Script):
    velocidad = 120.0          # campo: la escena puede cambiar su valor

    def on_start(self):        # una vez, al aparecer
        self.vidas = 3

    def on_update(self, dt):   # en cada cuadro
        self.velocity = Input.vector() * self.velocidad

    def on_collision(self, otra):   # al empezar a tocar otra entidad
        if otra.has_tag("enemigo"):
            self.vidas -= 1
```

En la escena, la entidad usa el script con el componente `"script"`:

```json
"script": { "clase": "jugador.Jugador", "velocidad": 140 }
```

## Componentes de una entidad

| Componente | Ejemplo |
|---|---|
| `sprite` | `{ "imagen": "imagenes/heroe.png" }` o `{ "forma": "circulo", "tamano": [16, 16], "color": "#ff0000" }` |
| `colisionador` | `{ "forma": "caja", "tamano": [16, 16] }`, `{ "forma": "circulo", "radio": 8, "sensor": true }` |
| `personaje` | `{ "gravedad": 0 }`: se mueve con `velocity` y choca con las paredes |
| `cuerpo` | `{ "tipo": "dinamico" }` (o `fijo`, `cinematico`): física de verdad |
| `animador` | `{ "animaciones": { "andar": { "desde": 0, "cuadros": 4, "fps": 8 } } }` |
| `etiquetas` | `["enemigo", "volador"]` |
| `script` | `"modulo.Clase"` o `{ "clase": "modulo.Clase", "campo": valor }` |

La lista completa de funciones (`Input`, `Draw`, `Scene`, `Camera`, `Audio`...)
está en `typings/motor.pyi`.
