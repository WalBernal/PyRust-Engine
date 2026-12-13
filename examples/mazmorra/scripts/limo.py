import random

from motor import Audio, Scene, Script, Vec2


class Limo(Script):
    """Enemigo: pasea sin rumbo y persigue al héroe cuando lo ve cerca."""

    vida = 2
    velocidad = 28.0
    vision = 75.0  # distancia a la que ve al héroe

    def on_start(self):
        self.heroe = Scene.find("heroe")
        self.rumbo = Vec2.from_angle(random.uniform(0, 360))
        self.cambio = random.uniform(1.0, 2.5)
        self.golpeado = 0.0
        self.empuje = Vec2.ZERO

    def on_update(self, dt):
        if self.golpeado > 0:
            self.golpeado -= dt
            if self.golpeado <= 0:
                self.entity.color = "blanco"

        distancia = self.position.distance_to(self.heroe.position)
        if distancia < self.vision:
            # Persigue (un poco más rápido).
            direccion = self.position.direction_to(self.heroe.position)
            velocidad = self.velocidad * 1.6
        else:
            # Pasea y cambia de rumbo de vez en cuando o al chocar con un muro.
            self.cambio -= dt
            if self.cambio <= 0 or self.entity.on_wall:
                self.rumbo = Vec2.from_angle(random.uniform(0, 360))
                self.cambio = random.uniform(1.0, 2.5)
            direccion = self.rumbo
            velocidad = self.velocidad

        self.velocity = direccion * velocidad + self.empuje
        self.empuje = self.empuje * max(0.0, 1.0 - 8.0 * dt)
        if direccion.x != 0:
            self.entity.flip_x = direccion.x < 0

    def recibir_golpe(self, direccion):
        self.vida -= 1
        self.empuje = direccion.normalized() * 180
        self.entity.color = "#ff7070"
        self.golpeado = 0.15
        if self.vida <= 0:
            Audio.play("sonidos/impacto.wav", pitch=0.6)
            self.destroy()
