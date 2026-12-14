from motor import Game, Input, Key, Scene, Script, UI


class Menu(Script):
    """Pantalla de título: un menú que se usa con el ratón o con el teclado."""

    def on_start(self):
        self.ayuda = False

    def on_update(self, dt):
        if self.ayuda:
            self.pantalla_de_ayuda()
            return
        eleccion = UI.menu(["Jugar", "Cómo se juega", "Salir"], title=Game.title)
        if eleccion == 0:
            Scene.load("escenas/principal.json")
        elif eleccion == 1:
            self.ayuda = True
        elif eleccion == 2:
            Game.quit()

    def pantalla_de_ayuda(self):
        c = UI.center
        UI.panel(c, (600, 320), border=UI.accent_color)
        UI.label("Cómo se juega", c + (0, -110), size=32)
        UI.label("Muévete con WASD o las flechas", c + (0, -45))
        UI.label("Recoge todas las monedas antes de que acabe el tiempo", c + (0, -10))
        UI.label("Esc: pausa", c + (0, 25))
        if UI.button("Volver", c + (0, 100)) or Input.key_pressed(Key.ESCAPE):
            self.ayuda = False
