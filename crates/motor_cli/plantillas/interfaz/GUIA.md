# Guía: interfaz (menús, marcador y pausa)

**Qué aprenderás:** a hacer un menú principal, un marcador con una barra de tiempo, un
menú de pausa y pantallas de victoria y derrota con `UI`.

## Cómo funciona

- El juego empieza en `escenas/menu.json` (lo dice `"escena"` en `proyecto.json`). Esa
  escena solo tiene una entidad con el script `scripts/menu.py`.
- `UI.menu([...])` dibuja botones uno debajo de otro. Se usan con el ratón o con el
  teclado (flechas y Enter) y devuelven el **número** de la opción elegida (0 la primera)
  solo en el cuadro en que se elige; el resto del tiempo devuelven `None`.
- `UI.button`, `UI.panel`, `UI.label` y `UI.bar` dibujan en coordenadas de la **ventana**:
  píxeles desde arriba a la izquierda. `UI.center` es el centro.
- Como `Draw`, la interfaz se dibuja de nuevo en cada cuadro: por eso está en `on_update`.
- `Game.paused = True` detiene la física y las animaciones, pero los scripts siguen
  funcionando: así el menú de pausa responde.

## Prueba

1. Ejecuta (F5), entra en «Cómo se juega» y vuelve. Juega y pulsa Esc.
2. Cambia `tiempo_total = 40.0` por `10.0` en `scripts/juego.py` y guarda.
3. Prueba `UI.accent_color = "#4fc3f7"` en el `on_start` del menú.

## Retos

1. Añade una opción «Opciones» al menú principal con un botón que cambie el volumen
   (`Audio.volume`).
2. Muestra el tiempo que te sobró en la pantalla de victoria.
3. Añade una barra de vida: el jugador pierde vida al tocar algo y, a cero, pierde.
4. Difícil: una pantalla de «nivel completado» que lleve a una segunda escena.
