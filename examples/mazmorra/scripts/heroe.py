import random

from motor import Audio, Input, Key, Mouse, Scene, Script, Vec2


class Heroe(Script):
    """El mago: se mueve con WASD/flechas y dispara con ESPACIO o con el ratón."""

    velocidad = 85.0
    vidas_max = 3
    cadencia = 0.28  # segundos entre disparos
    invulnerable_tras_golpe = 1.2

    def on_start(self):
        self.vidas = self.vidas_max
        self.mirando = Vec2.RIGHT
        self.recarga = 0.0
        self.invulnerable = 0.0
        self.empuje = Vec2.ZERO
        self.juego = Scene.find("juego").script

    def on_update(self, dt):
        if self.juego.estado != "jugando":
            self.velocity = Vec2.ZERO
            self.entity.play("quieto")
            self.entity.visible = True
            return

        # Movimiento en 8 direcciones (más el empujón al recibir un golpe).
        direccion = Input.vector()
        self.velocity = direccion * self.velocidad + self.empuje
        self.empuje = self.empuje * max(0.0, 1.0 - 10.0 * dt)
        if direccion:
            self.mirando = direccion
            self.entity.play("andar")
            if direccion.x != 0:
                self.entity.flip_x = direccion.x < 0
        else:
            self.entity.play("quieto")

        # Disparo: hacia donde mira, o hacia el ratón si se usa el clic.
        self.recarga -= dt
        if self.recarga <= 0:
            if Input.mouse_down(Mouse.LEFT):
                self.disparar(self.position.direction_to(Input.mouse_position()))
            elif Input.key_down(Key.SPACE):
                self.disparar(self.mirando)

        # Tocar a un enemigo hace daño (mientras no seamos invulnerables).
        for otra in self.entity.touching():
            if otra.has_tag("enemigo"):
                self.herir(otra.position)

        # Parpadeo tras un golpe.
        if self.invulnerable > 0:
            self.invulnerable -= dt
            self.entity.visible = int(self.invulnerable * 12) % 2 == 0
        else:
            self.entity.visible = True

    def disparar(self, direccion):
        if not direccion:
            return
        self.recarga = self.cadencia
        # Sale desde el centro del cuerpo, un poco por delante para no chocar con el héroe.
        salida = self.position + Vec2(0, -4) + direccion * 10
        Scene.spawn("proyectil", salida, direccion=direccion)
        Audio.play("sonidos/disparo.wav", volume=0.5, pitch=random.uniform(0.9, 1.1))

    def herir(self, desde):
        if self.invulnerable > 0 or self.juego.estado != "jugando":
            return
        self.vidas -= 1
        self.invulnerable = self.invulnerable_tras_golpe
        self.empuje = desde.direction_to(self.position) * 220
        Audio.play("sonidos/dano.wav")
        if self.vidas <= 0:
            self.juego.heroe_derrotado()

    def on_collision(self, otra):
        if otra.has_tag("gema"):
            otra.destroy()
            self.juego.gema_recogida()
        elif otra.has_tag("pocion") and self.vidas < self.vidas_max:
            otra.destroy()
            self.vidas += 1
            Audio.play("sonidos/gema.wav", pitch=0.6)
        elif otra.has_tag("salida"):
            self.juego.salida_alcanzada()
