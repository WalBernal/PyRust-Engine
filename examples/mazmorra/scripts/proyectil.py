from motor import Audio, Script, Vec2

# Cosas que el proyectil atraviesa sin chocar.
IGNORA = ("heroe", "gema", "pocion", "salida", "proyectil")


class Proyectil(Script):
    """Bola de energía: vuela en línea recta y se deshace al chocar."""

    direccion = Vec2.RIGHT
    velocidad = 190.0
    duracion = 0.9  # segundos antes de desvanecerse

    def on_start(self):
        self.velocity = self.direccion.normalized() * self.velocidad

    def on_update(self, dt):
        self.duracion -= dt
        if self.duracion <= 0:
            self.destroy()

    def on_collision(self, otra):
        if any(otra.has_tag(t) for t in IGNORA):
            return
        if otra.has_tag("enemigo"):
            otra.script.recibir_golpe(self.direccion)
        Audio.play("sonidos/impacto.wav", volume=0.6)
        self.destroy()
