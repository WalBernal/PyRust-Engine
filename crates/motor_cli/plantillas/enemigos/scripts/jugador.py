from motor import Input, Script


class Jugador(Script):
    """El personaje: se mueve con WASD o las flechas y recoge monedas."""

    velocidad = 80.0

    def on_start(self):
        self.monedas = 0
        self.inicio = self.position  # los guardias te devuelven aquí

    def on_update(self, dt):
        direccion = Input.vector()
        self.velocity = direccion * self.velocidad
        if direccion.x != 0:
            self.entity.flip_x = direccion.x < 0

    def on_collision(self, otra):
        if otra.has_tag("moneda"):
            otra.destroy()
            self.monedas += 1
