# Mazmorra

Juego de vista cenital hecho **solo con Python** (el hito de la Etapa 3): ningún
archivo de este proyecto es Rust. Todo lo que pasa en el juego está en `scripts/`.

```powershell
cargo run -p motor_cli -- run examples/mazmorra
```

| Tecla | Acción |
| --- | --- |
| WASD / flechas | Moverse |
| ESPACIO o clic izquierdo | Disparar (hacia donde miras o hacia el ratón) |
| R | Volver a empezar (al ganar o perder) |
| F5 | Reiniciar la escena |
| ESC | Salir |

Recoge todas las gemas de un nivel para abrir sus puertas y baja por las
escaleras. Los limos te persiguen cuando te ven: dos disparos acaban con ellos.
Las pociones te devuelven un corazón.

## Cómo está hecho

| Archivo | Qué hace |
| --- | --- |
| `proyecto.json` | Ventana, cámara (180 px de alto), *pixel art*, sin gravedad. |
| `escenas/nivel*.json` | Mapas de tiles escritos como texto; cada letra de la leyenda es un tile o un prefab. |
| `prefabs/*.json` | Héroe, limo, gema, poción, puerta, salida y proyectil. |
| `scripts/heroe.py` | Movimiento en 8 direcciones, disparo, vidas e invulnerabilidad tras un golpe. |
| `scripts/limo.py` | Pasea al azar y persigue al héroe si lo ve cerca. |
| `scripts/proyectil.py` | Vuela en línea recta y daña a los enemigos al chocar. |
| `scripts/juego.py` | Reglas: gemas, puertas, cambio de nivel, marcador y mensajes. |

Las imágenes y los sonidos se generan por código con
`cargo run -p generar_assets -- mazmorra`.

Prueba a cambiar algo mientras el juego está abierto (por ejemplo
`velocidad = 85.0` en `heroe.py`) y guarda: el juego se actualiza sin reiniciarse.
