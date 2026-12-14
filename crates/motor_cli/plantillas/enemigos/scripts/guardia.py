from motor import Draw, Scene, Script, Vec2


class Guardia(Script):
    """Patrulla entre dos puntos. Si ve al jugador (cerca y sin paredes en
    medio) lo persigue; si lo pierde de vista, vuelve a su ruta."""

    velocidad = 40.0
    persecucion = 62.0
    vista = 72.0  # hasta dónde ve
    destino = Vec2(96, 0)  # el otro extremo de la patrulla, desde donde empieza
    depurar = True  # dibuja hasta dónde ve

    def on_start(self):
        self.jugador = Scene.find("jugador")
        self.puntos = [self.position, self.position + self.destino]
        self.siguiente = 1  # a qué punto va ahora
        self.estado = "patrulla"

    def ve_al_jugador(self):
        hacia = self.jugador.position - self.position
        if hacia.length() > self.vista:
            return False
        # Un rayo desde el guardia hacia el jugador: ¿qué toca primero?
        # (Empieza un poco por delante para no tocarse a sí mismo.)
        direccion = hacia.normalized()
        golpe = Scene.raycast(self.position + direccion * 9, direccion, hacia.length())
        return golpe is not None and golpe[0].has_tag("jugador")

    def ir_hacia(self, punto, velocidad):
        self.velocity = self.position.direction_to(punto) * velocidad

    def on_update(self, dt):
        if self.estado == "patrulla":
            objetivo = self.puntos[self.siguiente]
            if self.position.distance_to(objetivo) < 2:
                self.siguiente = 1 - self.siguiente  # da la vuelta: 1 → 0 → 1...
            self.ir_hacia(objetivo, self.velocidad)
            if self.ve_al_jugador():
                self.estado = "persigue"
                print("¡Te he visto!")

        elif self.estado == "persigue":
            self.ir_hacia(self.jugador.position, self.persecucion)
            if not self.ve_al_jugador():
                self.estado = "vuelve"

        elif self.estado == "vuelve":
            objetivo = self.puntos[self.siguiente]
            self.ir_hacia(objetivo, self.velocidad)
            if self.ve_al_jugador():
                self.estado = "persigue"
            elif self.position.distance_to(objetivo) < 2:
                self.estado = "patrulla"

        colores = {"patrulla": "#e0e0e0", "persigue": "#ff5252", "vuelve": "#ffd166"}
        self.entity.color = colores[self.estado]
        if self.depurar:
            Draw.circle(self.position, self.vista, "#ff525212")
            Draw.line(self.puntos[0], self.puntos[1], "#ffffff40")

    def on_collision(self, otra):
        if otra.has_tag("jugador"):
            print("¡Atrapado! Vuelves al principio")
            otra.position = otra.script.inicio
            self.estado = "vuelve"
