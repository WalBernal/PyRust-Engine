from motor import Input, Script


class Jugador(Script):
    """El cuadrado azul: se mueve con WASD o las flechas y recoge monedas."""

    velocidad = 120.0  # la escena lo cambia a 140: prueba otros valores

    def on_start(self):
        self.monedas = 0

    def on_update(self, dt):
        # Input.vector() da la dirección (WASD o flechas) con longitud 0 o 1.
        # El personaje choca con las paredes y se desliza por ellas.
        self.velocity = Input.vector() * self.velocidad

    def on_collision(self, otra):
        if otra.has_tag("moneda"):
            otra.destroy()
            self.monedas += 1
