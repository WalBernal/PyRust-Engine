from motor import Input, Key, Scene, Script, UI


class Juego(Script):
    """Marcador: monedas, velocidad actual y recarga de la esquiva."""

    def on_start(self):
        self.jugador = Scene.find("jugador")
        self.total = len(Scene.find_all("moneda"))

    def on_update(self, dt):
        j = self.jugador.script
        UI.panel((12, 12), (330, 124), anchor="top_left")
        UI.label(f"Monedas: {j.monedas} / {self.total}", (24, 24), anchor="top_left")
        UI.label(f"Velocidad: {j.velocity.length():.0f}", (24, 56), size=16, anchor="top_left")
        # La barra se llena cuando se puede volver a esquivar.
        listo = j.recarga_impulso - j.recarga
        UI.bar((24, 86), (160, 14), listo, j.recarga_impulso, color="#4fc3f7",
               anchor="top_left")
        UI.label("Mayús: correr   Espacio: esquivar", (24, 108), size=14, color="#b8bfd0",
                 anchor="top_left")

        if j.monedas == self.total:
            UI.panel(UI.center, (520, 110), border=UI.accent_color)
            UI.label("¡Todas! Pulsa R para jugar otra vez", UI.center, size=26)
            if Input.key_pressed(Key.R):
                Scene.reload()
