# Guía: colisiones

**Qué aprenderás:** a detectar qué toca el personaje con `on_collision`, a distinguir
objetos por sus **etiquetas** y la diferencia entre algo **sólido** y un **sensor**.

## Cómo funciona

- Cada objeto es un **prefab** (`prefabs/`): la llave, la puerta y los pinchos. Tienen un
  `colisionador` (su forma para chocar) y unas `etiquetas`.
- En el mapa (`escenas/principal.json`) la leyenda dice qué prefab va en cada letra:
  `^` pinchos, `k` llave y `D` puerta.
- Cuando el jugador empieza a tocar algo, el motor llama a `on_collision(self, otra)` en
  `scripts/jugador.py`. Con `otra.has_tag("llave")` sabemos qué es.
- La **puerta** es sólida: el jugador choca y no pasa. Los **pinchos**, la **llave** y las
  **monedas** tienen `"sensor": true`: se atraviesan, pero también avisan.
- `otra.destroy()` hace desaparecer un objeto. `self.position = self.inicio` teletransporta.

## Prueba

1. Ejecuta (F5), coge la llave (abajo a la izquierda) y abre la puerta.
2. En `prefabs/puerta.json`, añade `"sensor": true` al `colisionador` y guarda. ¿Qué pasa
   ahora con la puerta?

## Retos

1. Añade un cofre: un prefab nuevo con la etiqueta `"cofre"` que dé 5 monedas al tocarlo.
2. Que al quedarse sin vidas aparezca el número de monedas que conseguiste.
3. Haz pinchos que se activen y desactiven cada segundo (pista: un script en los pinchos
   que cambie `self.entity.visible` y una variable `activos`).
4. Difícil: una segunda puerta que necesite **dos** llaves.
