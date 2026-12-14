from motor import Input, Key, Save, Scene, Script, UI


class Juego(Script):
    """Cronometra cuánto tardas en recoger las monedas y guarda el récord
    entre partidas (aunque cierres el juego)."""

    def on_start(self):
        self.jugador = Scene.find("jugador")
        self.total = len(Scene.find_all("moneda"))
        self.tiempo = 0.0
        self.terminado = False
        self.nuevo_record = False
        # Lo guardado de otras partidas (o esto, si es la primera vez).
        self.datos = Save.load("progreso", {"partidas": 0, "record": None})
        self.datos["partidas"] += 1
        Save.store("progreso", self.datos)

    def on_update(self, dt):
        monedas = self.jugador.script.monedas
        if not self.terminado:
            self.tiempo += dt
            if monedas == self.total:
                self.terminar()

        record = self.datos["record"]
        UI.label(f"Monedas: {monedas} / {self.total}", (24, 24), anchor="top_left")
        UI.label(f"Tiempo: {self.tiempo:.1f} s", (24, 56), anchor="top_left")
        texto_record = f"{record:.2f} s" if record is not None else "todavía no hay"
        UI.label(f"Récord: {texto_record}", (24, 88), color="amarillo", anchor="top_left")
        UI.label(f"Partidas jugadas: {self.datos['partidas']}   (B: borrar todo)", (24, 120),
                 size=14, color="gris", anchor="top_left")

        if self.terminado:
            UI.panel(UI.center, (520, 150), border=UI.accent_color)
            titulo = "¡Nuevo récord!" if self.nuevo_record else "¡Conseguido!"
            UI.label(titulo, UI.center + (0, -30), size=32)
            UI.label(f"Tu tiempo: {self.tiempo:.2f} s   ·   R: otra vez", UI.center + (0, 25))
            if Input.key_pressed(Key.R):
                Scene.reload()

        if Input.key_pressed(Key.B):
            Save.delete("progreso")
            self.datos = {"partidas": 0, "record": None}
            print("Progreso borrado")

    def terminar(self):
        self.terminado = True
        record = self.datos["record"]
        if record is None or self.tiempo < record:
            self.nuevo_record = True
            self.datos["record"] = round(self.tiempo, 2)
            Save.store("progreso", self.datos)
            print("Récord guardado en partidas/progreso.json")
