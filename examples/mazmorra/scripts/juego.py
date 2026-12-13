from motor import Audio, Camera, Draw, Game, Input, Key, Scene, Script


class Juego(Script):
    """Reglas de la partida: gemas, puerta, niveles, marcador y mensajes."""

    def on_start(self):
        self.heroe = Scene.find("heroe")
        self.gemas_total = len(Scene.find_all("gema"))
        self.gemas = 0
        self.estado = "jugando"  # jugando, nivel_superado, derrota o victoria
        self.reloj = 0.0  # segundos en el estado actual
        self.aviso = Scene.properties.get("mensaje", "")
        self.aviso_tiempo = 4.0
        Camera.follow(self.heroe, speed=7)
        if Scene.properties.get("musica"):
            Audio.play_music("sonidos/musica.wav", volume=0.35)

    # --- Avisos de los demás scripts ---------------------------------------------

    def gema_recogida(self):
        self.gemas += 1
        Audio.play("sonidos/gema.wav")
        if self.gemas == self.gemas_total:
            for puerta in Scene.find_all("puerta"):
                puerta.destroy()
            Audio.play("sonidos/puerta.wav")
            self.mostrar_aviso("¡Se abrió la puerta!")

    def salida_alcanzada(self):
        if self.estado != "jugando":
            return
        self.cambiar_estado("nivel_superado" if Scene.properties.get("siguiente") else "victoria")
        Audio.stop_music()
        Audio.play("sonidos/victoria.wav")

    def heroe_derrotado(self):
        self.cambiar_estado("derrota")
        Audio.stop_music()

    # --- Cada cuadro --------------------------------------------------------------

    def on_update(self, dt):
        self.reloj += dt
        self.aviso_tiempo -= dt

        if self.estado == "nivel_superado" and self.reloj > 1.5:
            Scene.load(Scene.properties["siguiente"])
        elif self.estado in ("derrota", "victoria") and Input.key_pressed(Key.R):
            Scene.load("escenas/nivel1.json")
        if Input.key_pressed(Key.ESCAPE):
            Game.quit()

        self.dibujar_marcador()
        self.dibujar_mensajes()

    def cambiar_estado(self, estado):
        self.estado = estado
        self.reloj = 0.0

    def mostrar_aviso(self, texto):
        self.aviso = texto
        self.aviso_tiempo = 2.5

    def dibujar_marcador(self):
        ancho, alto = Game.window_size
        escala = alto / 360  # el marcador se ve igual en cualquier ventana
        lado = 16 * escala
        for i in range(self.heroe.script.vidas_max):
            lleno = i < self.heroe.script.vidas
            imagen = "imagenes/corazon.png" if lleno else "imagenes/corazon_vacio.png"
            Draw.image(imagen, (16 * escala + i * (lado + 4 * escala), 14 * escala),
                       size=(lado, lado), anchor="top_left", screen=True)
        texto(f"Gemas {self.gemas}/{self.gemas_total}", (ancho - 16 * escala, 14 * escala),
              14 * escala, "#7fe7ff", "top_right")
        texto(Scene.name, (ancho / 2, 14 * escala), 11 * escala, "#c5cae0", "top")

    def dibujar_mensajes(self):
        ancho, alto = Game.window_size
        escala = alto / 360
        cx, cy = ancho / 2, alto / 2
        if self.aviso and self.aviso_tiempo > 0 and self.estado == "jugando":
            texto(self.aviso, (cx, alto - 40 * escala), 13 * escala, "#f5e6a8")

        titulos = {
            "nivel_superado": ("¡Nivel superado!", "#7fe7ff", ""),
            "derrota": ("Has caído...", "#ff7070", "Pulsa R para volver a empezar"),
            "victoria": ("¡Escapaste de la mazmorra!", "#ffd54f", "Pulsa R para jugar otra vez"),
        }
        if self.estado in titulos:
            titulo, color, subtitulo = titulos[self.estado]
            Draw.rect((cx, cy), (ancho, 120 * escala), color=(0, 0, 0, 0.6), screen=True)
            texto(titulo, (cx, cy - 12 * escala), 26 * escala, color)
            if subtitulo:
                texto(subtitulo, (cx, cy + 22 * escala), 12 * escala, "blanco")


def texto(contenido, posicion, tamano, color, ancla="center"):
    """Texto en pantalla con una sombra oscura para que se lea sobre cualquier fondo."""
    x, y = posicion
    sombra = max(1, tamano / 12)
    Draw.text(contenido, (x + sombra, y + sombra), size=tamano, color=(0, 0, 0, 0.75),
              anchor=ancla, screen=True)
    Draw.text(contenido, (x, y), size=tamano, color=color, anchor=ancla, screen=True)
