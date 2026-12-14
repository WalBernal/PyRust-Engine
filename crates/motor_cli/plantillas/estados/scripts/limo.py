from motor import Draw, Scene, Script, Vec2


class Limo(Script):
    """Un limo con una máquina de estados: en cada momento está en UN estado
    (durmiendo, despierto, persiguiendo o cansado) y unas reglas dicen cuándo
    pasa al siguiente."""

    vista = 64.0  # a esta distancia se despierta
    velocidad = 45.0

    def on_start(self):
        self.jugador = Scene.find("jugador")
        self.cambiar("durmiendo")

    def cambiar(self, estado):
        """Pasa a otro estado y pone su reloj a cero."""
        self.estado = estado
        self.tiempo = 0.0  # segundos que lleva en el estado actual

    def on_update(self, dt):
        self.tiempo += dt
        distancia = self.position.distance_to(self.jugador.position)

        if self.estado == "durmiendo":
            self.velocity = Vec2(0, 0)
            self.entity.color = "#6c7ab8"
            if distancia < self.vista:
                self.cambiar("despierto")

        elif self.estado == "despierto":
            # Un momento de sorpresa antes de perseguir.
            self.velocity = Vec2(0, 0)
            self.entity.color = "#ffd166"
            if self.tiempo > 0.6:
                self.cambiar("persiguiendo")

        elif self.estado == "persiguiendo":
            self.entity.color = "#ef476f"
            self.velocity = self.position.direction_to(self.jugador.position) * self.velocidad
            if self.tiempo > 3:
                self.cambiar("cansado")
            elif distancia > self.vista * 2:
                self.cambiar("durmiendo")

        elif self.estado == "cansado":
            self.velocity = Vec2(0, 0)
            self.entity.color = "#8d99ae"
            if self.tiempo > 2:
                self.cambiar("durmiendo")

        # El nombre del estado, encima del limo (en coordenadas del mundo).
        Draw.text(self.estado, self.position + Vec2(0, 13), size=7, color="blanco")

    def on_collision(self, otra):
        if otra.has_tag("jugador") and self.estado == "persiguiendo":
            print("¡El limo te ha pillado!")
            otra.script.monedas = max(0, otra.script.monedas - 1)
            self.cambiar("cansado")
