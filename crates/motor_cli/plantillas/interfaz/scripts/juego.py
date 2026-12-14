from motor import Game, Input, Key, Scene, Script, UI


class Juego(Script):
    """Marcador, cuenta atrás, pausa (Esc) y pantallas de fin."""

    tiempo_total = 40.0

    def on_start(self):
        self.jugador = Scene.find("jugador")
        self.total = len(Scene.find_all("moneda"))
        self.tiempo = self.tiempo_total
        self.pausa = False
        Game.paused = False

    def on_update(self, dt):
        monedas = self.jugador.script.monedas
        gano = monedas == self.total
        perdio = self.tiempo <= 0
        if not (self.pausa or gano or perdio):
            self.tiempo = max(0.0, self.tiempo - dt)

        # Marcador: un panel arriba a la izquierda con la barra de tiempo.
        UI.panel((16, 16), (300, 92), anchor="top_left")
        UI.label(f"Monedas: {monedas} / {self.total}", (32, 28), anchor="top_left")
        color = "#4caf50" if self.tiempo > 10 else "#e53935"
        UI.bar((32, 66), (268, 26), self.tiempo, self.tiempo_total, color=color,
               anchor="top_left", text=f"{self.tiempo:.0f} s")

        if gano:
            self.fin("¡Lo conseguiste!")
        elif perdio:
            self.fin("Se acabó el tiempo")
        else:
            if Input.key_pressed(Key.ESCAPE):
                self.pausa = not self.pausa
            if self.pausa:
                self.menu_de_pausa()
        # Con el juego pausado, la física se detiene (los scripts siguen).
        Game.paused = self.pausa or gano or perdio

    def menu_de_pausa(self):
        UI.panel(UI.center, (380, 300))
        eleccion = UI.menu(["Seguir", "Reiniciar", "Menú principal"], title="Pausa")
        if eleccion == 0:
            self.pausa = False
        elif eleccion == 1:
            Scene.reload()
        elif eleccion == 2:
            Scene.load("escenas/menu.json")

    def fin(self, mensaje):
        UI.panel(UI.center, (480, 300), border=UI.accent_color)
        eleccion = UI.menu(["Otra vez", "Menú principal"], title=mensaje, spacing=62)
        if eleccion == 0:
            Scene.reload()
        elif eleccion == 1:
            Scene.load("escenas/menu.json")
