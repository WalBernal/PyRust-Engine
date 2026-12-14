from motor import Input, Script


class Jugador(Script):
    """Recoge monedas y la llave, abre la puerta y esquiva los pinchos."""

    velocidad = 90.0
    vidas = 3

    def on_start(self):
        self.monedas = 0
        self.tiene_llave = False
        self.inicio = self.position  # aquí vuelve al pincharse
        self.invencible = 0.0  # segundos sin recibir daño tras un golpe

    def on_update(self, dt):
        if self.vidas <= 0:
            self.velocity = (0, 0)
            return
        self.velocity = Input.vector() * self.velocidad
        if Input.vector().x != 0:
            self.entity.flip_x = Input.vector().x < 0
        # Mientras es invencible, parpadea.
        if self.invencible > 0:
            self.invencible -= dt
            self.entity.visible = int(self.invencible * 10) % 2 == 0
        else:
            self.entity.visible = True

    def on_collision(self, otra):
        # Cada objeto se reconoce por su etiqueta (en su prefab, "etiquetas").
        if otra.has_tag("moneda"):
            otra.destroy()
            self.monedas += 1
        elif otra.has_tag("llave"):
            otra.destroy()
            self.tiene_llave = True
            print("¡Tienes la llave!")
        elif otra.has_tag("puerta"):
            # La puerta es sólida: choca con ella. Con la llave, desaparece.
            if self.tiene_llave:
                otra.destroy()
                print("La puerta se abre")
            else:
                print("Está cerrada. Busca la llave")
        elif otra.has_tag("pinchos") and self.invencible <= 0:
            # Los pinchos son un "sensor": se atraviesan, pero avisan al tocarlos.
            self.vidas -= 1
            self.invencible = 1.5
            self.position = self.inicio
            print("¡Ay! Vidas:", self.vidas)
