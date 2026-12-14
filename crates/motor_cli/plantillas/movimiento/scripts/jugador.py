from motor import Input, Key, Script


class Jugador(Script):
    """Movimiento con inercia: acelera, frena poco a poco, corre y esquiva.

    Cambia los números de los campos y guarda: el juego se actualiza al momento.
    """

    velocidad = 90.0  # velocidad máxima andando (unidades por segundo)
    carrera = 1.8  # con Mayús se multiplica la velocidad
    aceleracion = 500.0  # cuánta velocidad gana por segundo (más = arranca antes)
    friccion = 700.0  # cuánta velocidad pierde por segundo al soltar
    impulso = 260.0  # velocidad de la esquiva (Espacio)
    duracion_impulso = 0.15  # segundos que dura la esquiva
    recarga_impulso = 0.8  # segundos hasta poder esquivar otra vez

    def on_start(self):
        self.monedas = 0
        self.impulsando = 0.0  # tiempo que le queda a la esquiva
        self.recarga = 0.0  # tiempo hasta la siguiente esquiva

    def on_update(self, dt):
        self.recarga = max(0.0, self.recarga - dt)
        direccion = Input.vector()

        # Durante la esquiva no se controla: sigue en línea recta.
        if self.impulsando > 0:
            self.impulsando -= dt
            return

        if Input.key_pressed(Key.SPACE) and self.recarga == 0 and direccion.length() > 0:
            self.velocity = direccion * self.impulso
            self.impulsando = self.duracion_impulso
            self.recarga = self.recarga_impulso
            return

        maxima = self.velocidad
        if Input.key_down(Key.SHIFT):
            maxima *= self.carrera
        objetivo = direccion * maxima

        # Si pulsas una dirección acelera; si no, frena por la fricción.
        if direccion.length() > 0:
            cambio = self.aceleracion * dt
        else:
            cambio = self.friccion * dt
        self.velocity = acercar(self.velocity, objetivo, cambio)

        if direccion.x != 0:
            self.entity.flip_x = direccion.x < 0

    def on_collision(self, otra):
        if otra.has_tag("moneda"):
            otra.destroy()
            self.monedas += 1


def acercar(actual, objetivo, paso):
    """Mueve el vector ``actual`` hacia ``objetivo`` como mucho ``paso`` unidades."""
    diferencia = objetivo - actual
    if diferencia.length() <= paso:
        return objetivo
    return actual + diferencia.normalized() * paso
