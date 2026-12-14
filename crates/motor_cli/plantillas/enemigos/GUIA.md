# Guía: inteligencia de enemigos

**Qué aprenderás:** a programar un enemigo que **patrulla**, **ve** al jugador, lo
**persigue** y vuelve a su ruta: la base de la "inteligencia artificial" de muchos juegos.

## Cómo funciona

Abre `scripts/guardia.py`.

- **Patrullar:** el guardia guarda dos puntos (`self.puntos`) y va hacia uno; al llegar,
  cambia al otro (`self.siguiente = 1 - self.siguiente`).
- **Ver:** `ve_al_jugador()` mira dos cosas: que el jugador esté cerca (`vista`) y que no
  haya una pared en medio. Para eso lanza un **rayo** (`Scene.raycast`) hacia el jugador y
  comprueba qué es lo primero que toca.
- **Perseguir y volver:** son estados, como en la guía de máquinas de estados. El color
  del guardia dice en cuál está: gris patrulla, rojo persigue, amarillo vuelve.
- El círculo rojo es hasta dónde ve. Ponle `depurar = False` para ocultarlo.
- Cada guardia de la escena (`escenas/principal.json`) cambia su campo `destino`: uno
  patrulla en horizontal y otro en vertical.

## Prueba

1. Ejecuta (F5). Escóndete detrás de las cajas: ¿te sigue viendo?
2. Sube `persecucion` a `100.0`. ¿Se puede escapar todavía?

## Retos

1. Añade un tercer guardia en la escena con otra ruta.
2. Que el guardia, al perderte, espere 1 segundo mirando antes de volver (un estado nuevo
   `"buscando"` con un temporizador).
3. Que solo vea **hacia delante**: compara la dirección hacia el jugador con la dirección
   en la que camina (pista: `Vec2.dot`).
4. Difícil: una patrulla de más de dos puntos (una lista de puntos en el campo `destino`).
