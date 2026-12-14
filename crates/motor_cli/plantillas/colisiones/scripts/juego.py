from motor import Input, Key, Scene, Script, UI


class Juego(Script):
    """Marcador (monedas, vidas, llave) y fin de la partida."""

    def on_start(self):
        self.jugador = Scene.find("jugador")
        self.total = len(Scene.find_all("moneda"))

    def on_update(self, dt):
        j = self.jugador.script
        UI.label(f"Monedas: {j.monedas} / {self.total}", (24, 24), anchor="top_left")
        UI.label(f"Vidas: {j.vidas}", (24, 56), anchor="top_left")
        if j.tiene_llave:
            UI.label("Llave: sí", (24, 88), color="amarillo", anchor="top_left")

        mensaje = None
        if j.vidas <= 0:
            mensaje = "Te has quedado sin vidas"
        elif j.monedas == self.total:
            mensaje = "¡Todas las monedas!"
        if mensaje:
            UI.panel(UI.center, (520, 130), border=UI.accent_color)
            UI.label(mensaje, UI.center + (0, -18), size=28)
            UI.label("Pulsa R para jugar otra vez", UI.center + (0, 26), size=18)
            if Input.key_pressed(Key.R):
                Scene.reload()
