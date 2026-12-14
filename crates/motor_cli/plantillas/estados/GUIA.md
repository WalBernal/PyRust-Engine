# Guía: máquinas de estados

**Qué aprenderás:** a organizar el comportamiento de un personaje en **estados** y
**transiciones**, la idea con la que se programan casi todos los enemigos y muchos menús.

## Cómo funciona

Abre `scripts/limo.py`. El limo siempre está en uno de estos estados:

```
durmiendo ──(el jugador se acerca)──▶ despierto ──(0,6 s)──▶ persiguiendo
    ▲                                                          │
    └──────(2 s)────── cansado ◀──(3 s, o te pilla)────────────┘
                                   (o te alejas mucho ──▶ durmiendo)
```

- `self.estado` guarda el estado actual (un texto) y `self.tiempo` cuánto lleva en él.
- `cambiar(estado)` pasa a otro estado y pone el reloj a cero.
- En `on_update`, un `if / elif` por estado: qué hace (velocidad, color) y cuándo cambia.
- El nombre del estado se dibuja encima del limo para ver qué está pasando.

## Prueba

1. Ejecuta (F5) y acércate a un limo. Aléjate corriendo o deja que te pille.
2. Cambia `vista = 64.0` por `vista = 120.0` en el prefab o en el script y guarda.

## Retos

1. Añade un estado `"huyendo"`: si tienes 5 monedas o más, los limos huyen de ti
   (pista: `direction_to` al revés, con un `-`).
2. Haz que el limo, al despertarse, dé un saltito (pista: `self.scale` un instante más grande).
3. Dibuja el diagrama de estados de un semáforo y prográmalo en un script nuevo que cambie
   el `color` de una caja.
4. Difícil: que el limo dormido se despierte también si otro limo cercano está persiguiendo.
