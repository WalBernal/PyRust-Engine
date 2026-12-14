from motor import Input, Script


class Jugador(Script):
    """El personaje: se mueve con WASD o las flechas y recoge monedas."""

    velocidad = 80.0  # el prefab lo cambia a 90: prueba otros valores

    def on_start(self):
        self.monedas = 0

    def on_update(self, dt):
        # Input.vector() da la dirección (WASD o flechas) con longitud 0 o 1.
        # El personaje choca con las paredes y se desliza por ellas.
        direccion = Input.vector()
        self.velocity = direccion * self.velocidad
        if direccion.x != 0:
            self.entity.flip_x = direccion.x < 0  # mirar hacia donde camina

    def on_collision(self, otra):
        if otra.has_tag("moneda"):
            otra.destroy()
            self.monedas += 1
            print("¡Moneda!", self.monedas)
