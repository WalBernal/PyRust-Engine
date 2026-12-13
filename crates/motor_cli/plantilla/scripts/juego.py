from motor import Draw, Input, Key, Scene, Script


class Juego(Script):
    """Marcador y fin de la partida. No tiene sprite: solo lógica."""

    def on_start(self):
        self.jugador = Scene.find("jugador")
        self.total = len(Scene.find_all("moneda"))

    def on_update(self, dt):
        monedas = self.jugador.script.monedas
        # screen=True: coordenadas de la ventana (píxeles, origen arriba a la izquierda).
        Draw.text(f"Monedas: {monedas} / {self.total}", (24, 24), size=28,
                  anchor="top_left", screen=True)

        if monedas == self.total:
            Draw.text("¡Ganaste!  Pulsa R para jugar otra vez", (0, 0), size=20,
                      color="amarillo", layer=10)
            if Input.key_pressed(Key.R):
                Scene.reload()
