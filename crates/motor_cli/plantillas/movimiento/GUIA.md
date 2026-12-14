# Guía: movimiento

**Qué aprenderás:** a mover un personaje con inercia (que acelere y frene poco a poco),
a correr y a esquivar, y qué es `dt`.

## Cómo funciona

Abre `scripts/jugador.py`.

- `Input.vector()` devuelve hacia dónde apuntan las teclas (WASD o flechas): un `Vec2`
  de longitud 0 (nada pulsado) o 1.
- `self.velocity` es la velocidad del personaje en unidades por segundo. El motor lo
  mueve, lo hace chocar con las paredes y lo desliza por ellas.
- `on_update(self, dt)` se ejecuta en **cada cuadro**. `dt` son los segundos que han
  pasado desde el anterior (unos 0,016 a 60 cuadros por segundo). Multiplicar por `dt`
  hace que el juego vaya igual de rápido en un ordenador lento que en uno rápido.
- La función `acercar` cambia la velocidad **poco a poco** hacia la que queremos: eso es
  la aceleración y la fricción.
- La esquiva es un pequeño **temporizador**: `self.impulsando` cuenta hacia atrás
  mientras dura y `self.recarga` hasta que se puede repetir.

## Prueba

1. Pulsa **Ejecutar** (F5) y muévete. Mantén Mayús para correr y pulsa Espacio para esquivar.
2. Con el juego en marcha, cambia `aceleracion = 500.0` por `aceleracion = 60.0` y guarda
   (Ctrl+S): ¿cómo se siente ahora? ¿Y con `friccion = 50.0`?

## Retos

1. Haz que el personaje vaya más despacio sobre la hierba (pista: `Scene.raycast` o una
   zona con `sensor: true` y la etiqueta `"hierba"`).
2. Que la esquiva no se pueda usar si no te estás moviendo... ¡ya lo hace! ¿Qué línea lo
   consigue? Cámbiala para que sin moverte esquive hacia donde miras (`self.entity.flip_x`).
3. Añade un contador de esquivas y muéstralo en el marcador (`scripts/juego.py`).
4. Difícil: haz que al correr se gaste una barra de energía que se recupera al andar.
