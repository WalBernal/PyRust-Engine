//! Tiempo de juego: reloj por cuadro, paso fijo y contador de FPS.
//!
//! # ¿Por qué un paso fijo?
//!
//! Cada cuadro tarda un tiempo distinto (16 ms, 7 ms, 30 ms...). Si la física
//! y la lógica avanzan con ese tiempo variable, el juego se comporta distinto en
//! un PC rápido que en uno lento, y las colisiones pueden "atravesarse".
//!
//! La solución clásica es acumular el tiempo real y consumirlo en pasos de
//! tamaño **fijo** (por ejemplo 1/60 s). La lógica corre en esos pasos y el
//! dibujo interpola entre el paso anterior y el siguiente con [`FixedTimestep::alpha`].
//!
//! Referencia: Glenn Fiedler, *"Fix Your Timestep!"*.

use std::time::Duration;

/// Tiempo máximo que aceptamos para un solo cuadro.
///
/// Si un cuadro tarda más (pausa en el depurador, arrastrar la ventana...),
/// se recorta a este valor para que el juego no dé un salto enorme.
pub const MAX_FRAME_DELTA: Duration = Duration::from_millis(250);

/// Reloj del juego. El runtime lo avanza una vez por cuadro.
#[derive(Debug, Clone)]
pub struct Time {
    delta: Duration,
    elapsed: Duration,
    frame_count: u64,
    fixed_delta: Duration,
}

impl Time {
    /// Crea un reloj cuyo paso fijo dura `fixed_delta`.
    pub fn new(fixed_delta: Duration) -> Self {
        Self {
            delta: Duration::ZERO,
            elapsed: Duration::ZERO,
            frame_count: 0,
            fixed_delta,
        }
    }

    /// Avanza el reloj un cuadro. `raw_delta` se recorta a [`MAX_FRAME_DELTA`].
    pub fn advance(&mut self, raw_delta: Duration) {
        self.delta = raw_delta.min(MAX_FRAME_DELTA);
        self.elapsed += self.delta;
        self.frame_count += 1;
    }

    /// Duración del último cuadro (variable). Úsala en `update`.
    pub fn delta(&self) -> Duration {
        self.delta
    }

    /// Duración del último cuadro en segundos.
    pub fn delta_secs(&self) -> f32 {
        self.delta.as_secs_f32()
    }

    /// Tiempo total de juego desde el inicio (sin contar los recortes).
    pub fn elapsed(&self) -> Duration {
        self.elapsed
    }

    /// Tiempo total en segundos. Es `f64` para no perder precisión en partidas largas.
    pub fn elapsed_secs(&self) -> f64 {
        self.elapsed.as_secs_f64()
    }

    /// Número de cuadros dibujados desde el inicio.
    pub fn frame_count(&self) -> u64 {
        self.frame_count
    }

    /// Duración de cada paso fijo. Úsala en `fixed_update`.
    pub fn fixed_delta(&self) -> Duration {
        self.fixed_delta
    }

    /// Duración de cada paso fijo en segundos.
    pub fn fixed_delta_secs(&self) -> f32 {
        self.fixed_delta.as_secs_f32()
    }
}

/// Acumulador de tiempo que decide cuántos pasos fijos ejecutar en cada cuadro.
#[derive(Debug, Clone)]
pub struct FixedTimestep {
    step: Duration,
    accumulator: Duration,
    max_steps_per_frame: u32,
}

impl FixedTimestep {
    /// Número máximo de pasos por cuadro por defecto.
    pub const DEFAULT_MAX_STEPS: u32 = 8;

    /// Crea un paso fijo a `hz` pasos por segundo (por ejemplo 60).
    ///
    /// # Panics
    ///
    /// Si `hz` es 0.
    pub fn from_hz(hz: u32) -> Self {
        assert!(hz > 0, "la frecuencia del paso fijo debe ser mayor que 0");
        Self::from_step(Duration::from_nanos(1_000_000_000 / u64::from(hz)))
    }

    /// Crea un paso fijo de duración `step`.
    ///
    /// # Panics
    ///
    /// Si `step` es cero.
    pub fn from_step(step: Duration) -> Self {
        assert!(!step.is_zero(), "el paso fijo no puede durar 0");
        Self {
            step,
            accumulator: Duration::ZERO,
            max_steps_per_frame: Self::DEFAULT_MAX_STEPS,
        }
    }

    /// Cambia el máximo de pasos por cuadro (mínimo 1).
    pub fn with_max_steps(mut self, max_steps: u32) -> Self {
        self.max_steps_per_frame = max_steps.max(1);
        self
    }

    /// Duración de cada paso.
    pub fn step(&self) -> Duration {
        self.step
    }

    /// Suma el tiempo del cuadro y devuelve cuántos pasos fijos hay que ejecutar.
    ///
    /// Si el juego va tan atrasado que necesitaría más de `max_steps_per_frame`
    /// pasos, se descarta el tiempo sobrante. Así se evita la "espiral de la
    /// muerte": cada cuadro tarda más porque intenta ponerse al día, lo que lo
    /// atrasa todavía más.
    pub fn advance(&mut self, frame_delta: Duration) -> u32 {
        self.accumulator += frame_delta;

        let step_nanos = self.step.as_nanos();
        let available = self.accumulator.as_nanos() / step_nanos;
        let max = u128::from(self.max_steps_per_frame);
        // `steps <= max_steps_per_frame`, que es un u32: la conversión es segura.
        let steps = available.min(max) as u32;
        self.accumulator -= self.step * steps;

        if available > max {
            let dropped = available - max;
            log::debug!("paso fijo atrasado: se descartan {dropped} pasos");
            // El resto es menor que un paso, así que cabe en u64.
            self.accumulator =
                Duration::from_nanos((self.accumulator.as_nanos() % step_nanos) as u64);
        }
        steps
    }

    /// Fracción (0..1) del siguiente paso que ya ha transcurrido.
    ///
    /// Se usa al dibujar para interpolar: `anterior + (actual - anterior) * alpha`.
    pub fn alpha(&self) -> f32 {
        (self.accumulator.as_secs_f64() / self.step.as_secs_f64()) as f32
    }
}

/// Mide los cuadros por segundo promediando a lo largo de un intervalo.
#[derive(Debug, Clone)]
pub struct FpsCounter {
    interval: Duration,
    frames: u32,
    accumulated: Duration,
    fps: f32,
    frame_time_ms: f32,
}

impl FpsCounter {
    /// Crea un contador que se refresca cada `interval`.
    pub fn new(interval: Duration) -> Self {
        Self {
            interval,
            frames: 0,
            accumulated: Duration::ZERO,
            fps: 0.0,
            frame_time_ms: 0.0,
        }
    }

    /// Registra un cuadro. Devuelve `true` si el valor de FPS se acaba de recalcular.
    pub fn tick(&mut self, frame_delta: Duration) -> bool {
        self.frames += 1;
        self.accumulated += frame_delta;
        if self.accumulated < self.interval {
            return false;
        }
        let secs = self.accumulated.as_secs_f32();
        let frames = self.frames as f32;
        self.fps = frames / secs;
        self.frame_time_ms = secs * 1000.0 / frames;
        self.frames = 0;
        self.accumulated = Duration::ZERO;
        true
    }

    /// Cuadros por segundo de la última medición.
    pub fn fps(&self) -> f32 {
        self.fps
    }

    /// Duración media de un cuadro, en milisegundos.
    pub fn frame_time_ms(&self) -> f32 {
        self.frame_time_ms
    }
}

impl Default for FpsCounter {
    fn default() -> Self {
        Self::new(Duration::from_millis(500))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_recorta_cuadros_muy_largos() {
        let mut time = Time::new(Duration::from_millis(16));
        time.advance(Duration::from_secs(5));
        assert_eq!(time.delta(), MAX_FRAME_DELTA);
        assert_eq!(time.elapsed(), MAX_FRAME_DELTA);
        assert_eq!(time.frame_count(), 1);
    }

    #[test]
    fn paso_exacto_ejecuta_un_paso() {
        let mut ts = FixedTimestep::from_hz(60);
        assert_eq!(ts.advance(ts.step()), 1);
        assert_eq!(ts.alpha(), 0.0);
    }

    #[test]
    fn cuadros_cortos_se_acumulan() {
        let mut ts = FixedTimestep::from_step(Duration::from_millis(10));
        assert_eq!(ts.advance(Duration::from_millis(4)), 0);
        assert_eq!(ts.advance(Duration::from_millis(4)), 0);
        assert_eq!(ts.advance(Duration::from_millis(4)), 1);
        assert!((ts.alpha() - 0.2).abs() < 1e-6);
    }

    #[test]
    fn cuadro_largo_ejecuta_varios_pasos() {
        let mut ts = FixedTimestep::from_step(Duration::from_millis(10));
        assert_eq!(ts.advance(Duration::from_millis(35)), 3);
        assert!((ts.alpha() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn limite_de_pasos_evita_la_espiral_de_la_muerte() {
        let mut ts = FixedTimestep::from_step(Duration::from_millis(10)).with_max_steps(4);
        assert_eq!(ts.advance(Duration::from_millis(1005)), 4);
        // Se descartó el atraso: solo queda el resto (5 ms = medio paso).
        assert!((ts.alpha() - 0.5).abs() < 1e-6);
        assert_eq!(ts.advance(Duration::ZERO), 0);
    }

    #[test]
    #[should_panic(expected = "mayor que 0")]
    fn hz_cero_no_es_valido() {
        let _ = FixedTimestep::from_hz(0);
    }

    #[test]
    fn fps_se_calcula_al_cumplir_el_intervalo() {
        let mut fps = FpsCounter::new(Duration::from_secs(1));
        for _ in 0..49 {
            assert!(!fps.tick(Duration::from_millis(20)));
        }
        assert!(fps.tick(Duration::from_millis(20)));
        assert!((fps.fps() - 50.0).abs() < 1e-3);
        assert!((fps.frame_time_ms() - 20.0).abs() < 1e-3);
    }
}
