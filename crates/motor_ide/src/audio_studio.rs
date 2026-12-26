//! Reproductor de sonidos del proyecto y estudio retro 8-bit.
//!
//! Incluye:
//! - Reproductor rápido de `.wav`/`.ogg` con forma de onda y copia de `Audio.play(...)`.
//! - Sintetizador SFX con presets categorizados por mecánica (`UI y Botones`,
//!   `Jugador`, `Objetos`, `Eventos`), envolvente ADSR visual y efectos
//!   (vibrato, bitcrush y eco).
//! - Mini-secuenciador de fanfarrias y melodías cortas (8–16 pasos, 1 octava)
//!   exportable directamente a `sonidos/*.wav`.

use std::f32::consts::TAU;
use std::path::Path;

use eframe::egui::{self, Color32, Id, Pos2, Rect, RichText, Sense, Stroke, pos2, vec2};
use motor_audio::Audio;

use crate::icons::{self, ButtonStyle, Icon};
use crate::project::{full, valid_name};
use crate::status::Status;
use crate::theme;

const SAMPLE_RATE: u32 = 22_050;

/// Forma de onda del sintetizador retro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wave {
    /// Onda cuadrada (estilo NES/Game Boy).
    Square,
    /// Onda triangular (suave, melodías y saltos).
    Triangle,
    /// Diente de sierra (láseres, motores).
    Saw,
    /// Ruido blanco (explosiones, impactos).
    Noise,
}

impl Wave {
    fn label(self) -> &'static str {
        match self {
            Self::Square => "Cuadrada",
            Self::Triangle => "Triangular",
            Self::Saw => "Sierra",
            Self::Noise => "Ruido",
        }
    }
}

/// Categoría pedagógica de presets SFX por mecánica de juego.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfxCategory {
    /// Botones, hover, apertura de modales y errores de interfaz.
    Ui,
    /// Acciones del personaje principal (salto, paso, dash, daño).
    Player,
    /// Coleccionables e ítems interactivos (moneda, llave, curar, power-up).
    Items,
    /// Eventos clave de nivel (victoria, derrota, jefe, puerta).
    Events,
}

impl SfxCategory {
    /// Todas las categorías en orden de pestañas.
    pub const ALL: [Self; 4] = [Self::Ui, Self::Player, Self::Items, Self::Events];

    /// Etiqueta visible de la pestaña.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ui => "UI y Botones",
            Self::Player => "Jugador",
            Self::Items => "Objetos",
            Self::Events => "Eventos",
        }
    }

    /// Presets incluidos en esta categoría.
    pub fn presets(self) -> Vec<(&'static str, SfxParams)> {
        match self {
            Self::Ui => vec![
                ("Clic", SfxParams::preset_ui_click()),
                ("Hover", SfxParams::preset_ui_hover()),
                ("Abrir modal", SfxParams::preset_ui_modal()),
                ("Error", SfxParams::preset_ui_error()),
            ],
            Self::Player => vec![
                ("Salto", SfxParams::preset_jump()),
                ("Paso", SfxParams::preset_step()),
                ("Dash", SfxParams::preset_dash()),
                ("Daño", SfxParams::preset_hit()),
            ],
            Self::Items => vec![
                ("Moneda", SfxParams::preset_coin()),
                ("Llave", SfxParams::preset_key()),
                ("Curar", SfxParams::preset_heal()),
                ("Power-up", SfxParams::preset_powerup()),
            ],
            Self::Events => vec![
                ("Victoria", SfxParams::preset_victory()),
                ("Derrota", SfxParams::preset_defeat()),
                ("Jefe", SfxParams::preset_boss()),
                ("Puerta", SfxParams::preset_door()),
            ],
        }
    }
}

/// Modo activo dentro de la ventana del Estudio de Audio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StudioMode {
    /// Sintetizador de efectos cortos con ADSR y efectos.
    #[default]
    Sfx,
    /// Mini-secuenciador de fanfarrias y melodías (8–16 pasos).
    Sequencer,
}

/// Parámetros de un efecto sonoro retro con envolvente ADSR y efectos.
#[derive(Debug, Clone, PartialEq)]
pub struct SfxParams {
    /// Nombre del archivo (sin `.wav`).
    pub name: String,
    /// Forma de onda.
    pub wave: Wave,
    /// Frecuencia inicial (Hz).
    pub freq_start: f32,
    /// Frecuencia final (Hz).
    pub freq_end: f32,
    /// Duración total en segundos.
    pub duration: f32,
    /// Volumen (0.1..1.0).
    pub volume: f32,
    /// Arpegio de dos notas (típico de moneda o victoria).
    pub arpeggio: bool,
    /// Ataque (proporción 0.01..=0.4 de la duración).
    pub attack: f32,
    /// Caída (proporción 0.05..=0.6 de la duración).
    pub decay: f32,
    /// Nivel de sostenido (0.0..=1.0).
    pub sustain: f32,
    /// Liberación final (proporción 0.05..=0.5 de la duración).
    pub release: f32,
    /// Frecuencia del vibrato (Hz; 0 = desactivado).
    pub vibrato_hz: f32,
    /// Profundidad del vibrato (0.0..=0.15).
    pub vibrato_depth: f32,
    /// Cuantización *bitcrush* (`0` = desactivado, `2..=6` bits).
    pub bitcrush: u8,
    /// Mezcla de eco simple (`0.0..=0.65`).
    pub echo_mix: f32,
}

impl Default for SfxParams {
    fn default() -> Self {
        Self::preset_coin()
    }
}

impl SfxParams {
    fn base(name: &str, wave: Wave, freq_start: f32, freq_end: f32, duration: f32) -> Self {
        Self {
            name: name.to_owned(),
            wave,
            freq_start,
            freq_end,
            duration,
            volume: 0.48,
            arpeggio: false,
            attack: 0.03,
            decay: 0.25,
            sustain: 0.55,
            release: 0.28,
            vibrato_hz: 0.0,
            vibrato_depth: 0.0,
            bitcrush: 0,
            echo_mix: 0.0,
        }
    }

    /// Preset UI: clic nítido de botón.
    pub fn preset_ui_click() -> Self {
        Self {
            attack: 0.01,
            decay: 0.35,
            sustain: 0.15,
            release: 0.2,
            ..Self::base("clic_ui", Wave::Square, 880.0, 1180.0, 0.07)
        }
    }

    /// Preset UI: pasar el ratón por encima (*hover*).
    pub fn preset_ui_hover() -> Self {
        Self {
            volume: 0.32,
            attack: 0.02,
            decay: 0.3,
            sustain: 0.2,
            release: 0.25,
            ..Self::base("hover_ui", Wave::Triangle, 620.0, 740.0, 0.06)
        }
    }

    /// Preset UI: abrir modal o panel.
    pub fn preset_ui_modal() -> Self {
        Self {
            arpeggio: true,
            echo_mix: 0.22,
            ..Self::base("abrir_modal", Wave::Triangle, 440.0, 660.0, 0.22)
        }
    }

    /// Preset UI: acción denegada o error.
    pub fn preset_ui_error() -> Self {
        Self {
            bitcrush: 4,
            ..Self::base("error_ui", Wave::Saw, 240.0, 120.0, 0.22)
        }
    }

    /// Preset Jugador: salto.
    pub fn preset_jump() -> Self {
        Self {
            volume: 0.55,
            ..Self::base("salto", Wave::Triangle, 220.0, 660.0, 0.18)
        }
    }

    /// Preset Jugador: paso corto.
    pub fn preset_step() -> Self {
        Self {
            volume: 0.35,
            bitcrush: 4,
            decay: 0.45,
            sustain: 0.1,
            ..Self::base("paso", Wave::Noise, 240.0, 110.0, 0.07)
        }
    }

    /// Preset Jugador: impulso / *dash*.
    pub fn preset_dash() -> Self {
        Self {
            vibrato_hz: 12.0,
            vibrato_depth: 0.05,
            echo_mix: 0.18,
            ..Self::base("dash", Wave::Saw, 780.0, 220.0, 0.17)
        }
    }

    /// Preset Jugador: golpe o daño.
    pub fn preset_hit() -> Self {
        Self {
            volume: 0.58,
            bitcrush: 3,
            ..Self::base("dano", Wave::Noise, 320.0, 70.0, 0.22)
        }
    }

    /// Preset Objetos: recoger moneda o gema.
    pub fn preset_coin() -> Self {
        Self {
            arpeggio: true,
            echo_mix: 0.15,
            ..Self::base("moneda", Wave::Square, 988.0, 1319.0, 0.22)
        }
    }

    /// Preset Objetos: recoger llave.
    pub fn preset_key() -> Self {
        Self {
            arpeggio: true,
            vibrato_hz: 9.0,
            vibrato_depth: 0.04,
            echo_mix: 0.25,
            ..Self::base("llave", Wave::Triangle, 784.0, 1175.0, 0.28)
        }
    }

    /// Preset Objetos: curar vida.
    pub fn preset_heal() -> Self {
        Self {
            arpeggio: true,
            vibrato_hz: 7.0,
            vibrato_depth: 0.05,
            echo_mix: 0.28,
            ..Self::base("curar", Wave::Triangle, 523.0, 1046.0, 0.34)
        }
    }

    /// Preset Objetos: power-up.
    pub fn preset_powerup() -> Self {
        Self {
            arpeggio: true,
            vibrato_hz: 10.0,
            vibrato_depth: 0.06,
            echo_mix: 0.25,
            ..Self::base("powerup", Wave::Square, 440.0, 880.0, 0.36)
        }
    }

    /// Preset Eventos: victoria corta.
    pub fn preset_victory() -> Self {
        Self {
            arpeggio: true,
            echo_mix: 0.32,
            sustain: 0.7,
            ..Self::base("victoria", Wave::Square, 523.0, 1046.0, 0.45)
        }
    }

    /// Preset Eventos: derrota.
    pub fn preset_defeat() -> Self {
        Self {
            vibrato_hz: 6.0,
            vibrato_depth: 0.08,
            echo_mix: 0.22,
            ..Self::base("derrota", Wave::Saw, 392.0, 130.0, 0.55)
        }
    }

    /// Preset Eventos: rugido o entrada de jefe.
    pub fn preset_boss() -> Self {
        Self {
            volume: 0.6,
            vibrato_hz: 14.0,
            vibrato_depth: 0.12,
            bitcrush: 3,
            echo_mix: 0.35,
            ..Self::base("jefe", Wave::Saw, 150.0, 68.0, 0.65)
        }
    }

    /// Preset Eventos: puerta o mecanismo.
    pub fn preset_door() -> Self {
        Self {
            volume: 0.50,
            ..Self::base("puerta", Wave::Triangle, 160.0, 320.0, 0.28)
        }
    }

    /// Evalúa la envolvente ADSR en la fracción normalizada `t` (`0.0..=1.0`).
    pub fn envelope_at(&self, t: f32) -> f32 {
        let a = self.attack.clamp(0.01, 0.45);
        let d = self.decay.clamp(0.02, 0.65);
        let r = self.release.clamp(0.02, 0.55);
        let s = self.sustain.clamp(0.0, 1.0);
        let rel_start = (1.0 - r).max(a);

        if t < a {
            (t / a).clamp(0.0, 1.0)
        } else if t >= rel_start {
            let level_before_rel = if rel_start < a + d {
                1.0 - (1.0 - s) * ((rel_start - a) / d)
            } else {
                s
            };
            let rt = ((t - rel_start) / (1.0 - rel_start).max(0.001)).clamp(0.0, 1.0);
            level_before_rel * (1.0 - rt)
        } else if t < a + d {
            1.0 - (1.0 - s) * ((t - a) / d)
        } else {
            s
        }
    }

    /// Sintetiza las muestras PCM mono en `-1.0..=1.0` aplicando ADSR, vibrato, bitcrush y eco.
    pub fn synthesize(&self) -> Vec<f32> {
        let count = ((self.duration.clamp(0.03, 2.0) * SAMPLE_RATE as f32) as usize).max(64);
        let mut out = Vec::with_capacity(count);
        let mut phase = 0.0_f32;
        let mut rng: u32 = 0x1234_5678;
        for i in 0..count {
            let t = i as f32 / count as f32;
            let time_s = i as f32 / SAMPLE_RATE as f32;
            let base_freq = if self.arpeggio {
                if t < 0.35 {
                    self.freq_start
                } else {
                    self.freq_end
                }
            } else {
                self.freq_start + (self.freq_end - self.freq_start) * t
            };
            let vib = if self.vibrato_hz > 0.1 && self.vibrato_depth > 0.001 {
                1.0 + self.vibrato_depth * (time_s * self.vibrato_hz * TAU).sin()
            } else {
                1.0
            };
            let freq = (base_freq * vib).max(20.0);
            phase = (phase + freq / SAMPLE_RATE as f32) % 1.0;
            let raw = sample_wave(self.wave, phase, &mut rng);
            let env = self.envelope_at(t);
            let mut val = raw * env * self.volume;
            if self.bitcrush >= 2 {
                let levels = (1u32 << self.bitcrush.min(8)) as f32;
                val = (val * levels).round() / levels;
            }
            out.push(val.clamp(-1.0, 1.0));
        }
        // Eco retro simple (slapback ~90 ms).
        if self.echo_mix > 0.01 {
            let delay = (SAMPLE_RATE as f32 * 0.09) as usize;
            let mix = self.echo_mix.clamp(0.0, 0.7);
            let dry = out.clone();
            for i in delay..out.len() {
                out[i] = (out[i] + dry[i - delay] * mix).clamp(-1.0, 1.0);
            }
        }
        out
    }

    /// Genera los bytes de un archivo WAV PCM 16 bits mono.
    pub fn to_wav_bytes(&self) -> Vec<u8> {
        encode_wav(&self.synthesize(), SAMPLE_RATE)
    }
}

fn sample_wave(wave: Wave, phase: f32, rng: &mut u32) -> f32 {
    match wave {
        Wave::Square => {
            if phase < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
        Wave::Triangle => 1.0 - 4.0 * (phase - 0.5).abs(),
        Wave::Saw => 2.0 * phase - 1.0,
        Wave::Noise => {
            *rng ^= *rng << 13;
            *rng ^= *rng >> 17;
            *rng ^= *rng << 5;
            let n = (*rng & 0xffff) as f32 / 32768.0 - 1.0;
            n * (0.5 + 0.5 * (phase * TAU).sin())
        }
    }
}

/// Notas de 1 octava (Do5..Do6) para el mini-secuenciador de fanfarrias.
pub const SCALE_NOTES: [(&str, f32); 8] = [
    ("Do5", 523.25),
    ("Re5", 587.33),
    ("Mi5", 659.25),
    ("Fa5", 698.46),
    ("Sol5", 783.99),
    ("La5", 880.00),
    ("Si5", 987.77),
    ("Do6", 1046.50),
];

/// Mini-secuenciador *piano roll* de 8 a 16 pasos (1 octava) para fanfarrias y bucles cortos.
#[derive(Debug, Clone, PartialEq)]
pub struct MelodySequencer {
    /// Nombre del archivo WAV a guardar (sin `.wav`).
    pub name: String,
    /// Forma de onda del instrumento.
    pub wave: Wave,
    /// Tempo en pulsos por minuto (`80..=240`).
    pub bpm: f32,
    /// Número de pasos activos (`8`, `12` o `16`).
    pub steps: usize,
    /// Nota activa por paso (`0..=7` corresponde a `SCALE_NOTES`), o `None` (silencio).
    pub notes: [Option<u8>; 16],
    /// Mezcla de eco para dar amplitud a fanfarrias.
    pub echo_mix: f32,
}

impl Default for MelodySequencer {
    fn default() -> Self {
        Self::preset_victory_fanfare()
    }
}

impl MelodySequencer {
    /// Fanfarria clásica de victoria (Do-Mi-Sol-Do6).
    pub fn preset_victory_fanfare() -> Self {
        let mut notes = [None; 16];
        notes[0] = Some(0); // Do5
        notes[1] = Some(2); // Mi5
        notes[2] = Some(4); // Sol5
        notes[3] = Some(7); // Do6
        notes[5] = Some(4); // Sol5
        notes[6] = Some(7); // Do6
        notes[7] = Some(7); // Do6
        Self {
            name: "fanfarria_victoria".to_owned(),
            wave: Wave::Square,
            bpm: 165.0,
            steps: 8,
            notes,
            echo_mix: 0.25,
        }
    }

    /// Melodía descendente de derrota retro.
    pub fn preset_defeat_jingle() -> Self {
        let mut notes = [None; 16];
        notes[0] = Some(4); // Sol5
        notes[2] = Some(3); // Fa5
        notes[4] = Some(2); // Mi5
        notes[6] = Some(1); // Re5
        notes[7] = Some(0); // Do5
        Self {
            name: "jingle_derrota".to_owned(),
            wave: Wave::Triangle,
            bpm: 130.0,
            steps: 8,
            notes,
            echo_mix: 0.20,
        }
    }

    /// Bucle ambiental alegre de 16 pasos.
    pub fn preset_adventure_loop() -> Self {
        let pattern: [Option<u8>; 16] = [
            Some(0),
            Some(2),
            Some(4),
            Some(2),
            Some(5),
            Some(4),
            Some(2),
            None,
            Some(1),
            Some(3),
            Some(5),
            Some(4),
            Some(2),
            Some(4),
            Some(7),
            None,
        ];
        Self {
            name: "melodia_aventura".to_owned(),
            wave: Wave::Square,
            bpm: 155.0,
            steps: 16,
            notes: pattern,
            echo_mix: 0.18,
        }
    }

    /// Limpia todas las notas del secuenciador.
    pub fn clear(&mut self) {
        self.notes = [None; 16];
    }

    /// Sintetiza la melodía completa en muestras PCM mono `-1.0..=1.0`.
    pub fn synthesize(&self) -> Vec<f32> {
        let steps = self.steps.clamp(4, 16);
        // Cada paso es una semicorchea / octavo rápido (medio pulso).
        let step_sec = 30.0 / self.bpm.clamp(60.0, 260.0);
        let step_samples = ((step_sec * SAMPLE_RATE as f32) as usize).max(64);
        let total = steps * step_samples;
        let mut out = vec![0.0_f32; total];
        let mut rng: u32 = 0x51a7_9001;

        for step in 0..steps {
            let Some(note_idx) = self.notes[step] else {
                continue;
            };
            let freq = SCALE_NOTES
                .get(note_idx as usize)
                .map_or(523.25, |&(_, f)| f);
            let mut phase = 0.0_f32;
            let offset = step * step_samples;
            for i in 0..step_samples {
                let t = i as f32 / step_samples as f32;
                phase = (phase + freq / SAMPLE_RATE as f32) % 1.0;
                let raw = sample_wave(self.wave, phase, &mut rng);
                let attack = (t / 0.06).min(1.0);
                let release = ((1.0 - t) / 0.25).min(1.0);
                out[offset + i] = (raw * attack * release * 0.45).clamp(-1.0, 1.0);
            }
        }
        if self.echo_mix > 0.01 {
            let delay = (step_samples / 2).max(1);
            let mix = self.echo_mix.clamp(0.0, 0.6);
            let dry = out.clone();
            for i in delay..out.len() {
                out[i] = (out[i] + dry[i - delay] * mix).clamp(-1.0, 1.0);
            }
        }
        out
    }

    /// Genera los bytes de un archivo WAV PCM 16 bits mono con la melodía.
    pub fn to_wav_bytes(&self) -> Vec<u8> {
        encode_wav(&self.synthesize(), SAMPLE_RATE)
    }
}

/// Codifica muestras mono `-1.0..=1.0` a WAV PCM 16 bits.
pub fn encode_wav(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_bytes = (samples.len() * 2) as u32;
    let mut buf = Vec::with_capacity(44 + data_bytes as usize);
    buf.extend_from_slice(b"RIFF");
    buf.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    buf.extend_from_slice(b"WAVE");
    buf.extend_from_slice(b"fmt ");
    buf.extend_from_slice(&16u32.to_le_bytes());
    buf.extend_from_slice(&1u16.to_le_bytes()); // PCM
    buf.extend_from_slice(&1u16.to_le_bytes()); // mono
    buf.extend_from_slice(&sample_rate.to_le_bytes());
    buf.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    buf.extend_from_slice(&2u16.to_le_bytes());
    buf.extend_from_slice(&16u16.to_le_bytes());
    buf.extend_from_slice(b"data");
    buf.extend_from_slice(&data_bytes.to_le_bytes());
    for &s in samples {
        let q = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        buf.extend_from_slice(&q.to_le_bytes());
    }
    buf
}

/// Extrae picos normalizados (0.0..=1.0) de un WAV PCM 16 bits para dibujar la forma de onda.
pub fn wav_peaks(bytes: &[u8], buckets: usize) -> Option<(Vec<f32>, f32, u32)> {
    if bytes.len() < 44 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let channels = u16::from_le_bytes([bytes[22], bytes[23]]).max(1) as usize;
    let sample_rate = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]).max(1);
    let bits = u16::from_le_bytes([bytes[34], bytes[35]]);
    if bits != 16 {
        return None;
    }
    // Buscar el bloque "data".
    let mut pos = 12usize;
    let mut data_slice: Option<&[u8]> = None;
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        pos += 8;
        if id == b"data" {
            let end = (pos + size).min(bytes.len());
            data_slice = Some(&bytes[pos..end]);
            break;
        }
        pos = pos.saturating_add(size + (size % 2));
    }
    let data = data_slice?;
    let total_samples = data.len() / 2;
    let frames = total_samples / channels;
    if frames == 0 {
        return None;
    }
    let duration = frames as f32 / sample_rate as f32;
    let buckets = buckets.max(1);
    let mut peaks = vec![0.0_f32; buckets];
    for (i, chunk) in data.chunks_exact(2 * channels).enumerate() {
        let sample = i16::from_le_bytes([chunk[0], chunk[1]]) as f32 / 32768.0;
        let b = (i * buckets / frames).min(buckets - 1);
        peaks[b] = peaks[b].max(sample.abs());
    }
    Some((peaks, duration, sample_rate))
}

fn samples_to_peaks(samples: &[f32], buckets: usize) -> Vec<f32> {
    let buckets = buckets.max(1);
    let mut p = vec![0.0_f32; buckets];
    if samples.is_empty() {
        return p;
    }
    for (i, &s) in samples.iter().enumerate() {
        let b = (i * buckets / samples.len()).min(buckets - 1);
        p[b] = p[b].max(s.abs());
    }
    p
}

/// Estado del reproductor de audio y estudio 8-bit del IDE.
pub struct AudioStudio {
    /// Dispositivo de audio (se abre la primera vez que se reproduce algo).
    audio: Option<Audio>,
    /// Sonido actualmente inspeccionado (ruta relativa).
    pub current: Option<String>,
    /// Forma de onda del sonido actual.
    peaks: Vec<f32>,
    duration: Option<f32>,
    sample_rate: Option<u32>,
    /// Ventana del sintetizador 8-bit abierta.
    pub synth_open: bool,
    /// Modo activo (SFX vs Secuenciador).
    pub mode: StudioMode,
    /// Categoría seleccionada en el panel de presets SFX.
    pub category: SfxCategory,
    /// Parámetros del efecto en edición.
    pub params: SfxParams,
    /// Mini-secuenciador de fanfarrias y melodías.
    pub sequencer: MelodySequencer,
}

impl Default for AudioStudio {
    fn default() -> Self {
        Self {
            audio: None,
            current: None,
            peaks: Vec::new(),
            duration: None,
            sample_rate: None,
            synth_open: false,
            mode: StudioMode::Sfx,
            category: SfxCategory::Items,
            params: SfxParams::default(),
            sequencer: MelodySequencer::default(),
        }
    }
}

impl AudioStudio {
    fn ensure_audio(&mut self) -> &mut Audio {
        self.audio.get_or_insert_with(Audio::new)
    }

    fn play_wav_bytes(&mut self, wav: &[u8]) {
        let audio = self.ensure_audio();
        if let Ok(id) = audio.load_bytes(wav) {
            audio.play(id);
        }
    }

    /// Abre y reproduce un sonido del proyecto.
    pub fn preview_file(&mut self, root: &Path, rel: &str) -> Result<String, String> {
        let path = full(root, rel);
        let bytes =
            std::fs::read(&path).map_err(|e| format!("no se pudo abrir {rel}: {e}"))?;
        if let Some((peaks, dur, sr)) = wav_peaks(&bytes, 72) {
            self.peaks = peaks;
            self.duration = Some(dur);
            self.sample_rate = Some(sr);
        } else {
            self.peaks.clear();
            self.duration = None;
            self.sample_rate = None;
        }
        self.current = Some(rel.to_owned());
        let audio = self.ensure_audio();
        let id = audio
            .load_bytes(&bytes)
            .map_err(|e| format!("audio no válido ({rel}): {e}"))?;
        audio.play(id);
        Ok(format!(
            "Reproduciendo {rel} · usa Audio.play(\"{rel}\") en tu script"
        ))
    }

    /// Reproduce un sonido sintetizado en memoria sin guardarlo todavía.
    pub fn preview_synth(&mut self) {
        let wav = self.params.to_wav_bytes();
        self.play_wav_bytes(&wav);
    }

    /// Reproduce la melodía del mini-secuenciador en memoria.
    pub fn preview_melody(&mut self) {
        let wav = self.sequencer.to_wav_bytes();
        self.play_wav_bytes(&wav);
    }

    /// Abre el estudio de sonidos retro.
    pub fn open_synth(&mut self) {
        self.synth_open = true;
    }

    /// Dibuja el mini-reproductor del archivo seleccionado (en el dock inferior).
    pub fn player_ui(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut Status) {
        let Some(rel) = self.current.clone() else {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(
                        "Haz clic en un sonido .wav/.ogg del árbol para escucharlo, o crea efectos y melodías 8-bit.",
                    )
                    .color(theme::dim()),
                );
                if icons::button(
                    ui,
                    Icon::Sound,
                    "+ Estudio de Audio 8-bit",
                    ButtonStyle::Normal,
                )
                .clicked()
                {
                    self.synth_open = true;
                }
            });
            return;
        };

        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Play, "Reproducir", ButtonStyle::Primary(theme::ok()))
                .clicked()
            {
                status.report(self.preview_file(root, &rel));
            }
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&rel).strong());
                    if let (Some(dur), Some(sr)) = (self.duration, self.sample_rate) {
                        ui.label(
                            RichText::new(format!("{dur:.2} s · {sr} Hz"))
                                .small()
                                .color(theme::dim()),
                        );
                    }
                });
                let snippet = format!("Audio.play(\"{rel}\")");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&snippet).monospace().color(theme::accent()));
                    if ui.small_button("Copiar").clicked() {
                        ui.ctx().copy_text(snippet);
                        status.ok("Copiado al portapapeles");
                    }
                    if ui.small_button("+ Estudio de Audio 8-bit").clicked() {
                        self.synth_open = true;
                    }
                });
            });
        });

        if !self.peaks.is_empty() {
            ui.add_space(4.0);
            draw_waveform(ui, &self.peaks, theme::accent(), None);
        }
    }

    /// Ventana del Estudio de Audio Retro 8-bit (SFX + Secuenciador). Devuelve la ruta creada si se guardó.
    pub fn synth_window(
        &mut self,
        ctx: &egui::Context,
        root: &Path,
        status: &mut Status,
    ) -> Option<String> {
        if !self.synth_open {
            return None;
        }
        let mut open = self.synth_open;
        let mut close_now = false;
        let mut created = None;
        egui::Window::new("Estudio de sonidos 8-bit")
            .id(Id::unique("estudio_audio"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_width(480.0)
            .show(ctx, |ui| {
                // Conmutador superior: Efectos SFX vs Secuenciador de fanfarrias.
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut self.mode, StudioMode::Sfx, "Efectos SFX");
                    ui.selectable_value(
                        &mut self.mode,
                        StudioMode::Sequencer,
                        "Secuenciador (Melodías)",
                    );
                });
                ui.separator();

                match self.mode {
                    StudioMode::Sfx => {
                        if let Some(rel) = self.sfx_panel_ui(ui, root, status) {
                            created = Some(rel);
                            close_now = true;
                        }
                    }
                    StudioMode::Sequencer => {
                        if let Some(rel) = self.sequencer_panel_ui(ui, root, status) {
                            created = Some(rel);
                            close_now = true;
                        }
                    }
                }
            });
        self.synth_open = open && !close_now;
        created
    }

    fn sfx_panel_ui(&mut self, ui: &mut egui::Ui, root: &Path, status: &mut Status) -> Option<String> {
        // Pestañas por categoría de mecánica de juego.
        ui.horizontal_wrapped(|ui| {
            for cat in SfxCategory::ALL {
                ui.selectable_value(&mut self.category, cat, cat.label());
            }
        });
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            for (label, preset) in self.category.presets() {
                if ui.button(label).clicked() {
                    self.params = preset;
                    self.preview_synth();
                }
            }
        });
        ui.separator();

        // Forma de onda en vivo + curva ADSR superpuesta.
        let peaks = samples_to_peaks(&self.params.synthesize(), 72);
        draw_waveform(ui, &peaks, theme::ok(), Some(&self.params));
        ui.add_space(5.0);

        egui::Grid::new("sfx_grid")
            .num_columns(2)
            .spacing([10.0, 5.0])
            .show(ui, |ui| {
                ui.label("Nombre:");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.params.name).desired_width(180.0),
                    );
                    ui.label(RichText::new(".wav").color(theme::dim()));
                });
                ui.end_row();

                ui.label("Onda:");
                ui.horizontal(|ui| {
                    for w in [Wave::Square, Wave::Triangle, Wave::Saw, Wave::Noise] {
                        ui.selectable_value(&mut self.params.wave, w, w.label());
                    }
                });
                ui.end_row();

                ui.label("Tono inicio / fin:");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.params.freq_start)
                            .range(40.0..=2400.0)
                            .speed(5.0)
                            .suffix(" Hz"),
                    );
                    ui.label("->");
                    ui.add(
                        egui::DragValue::new(&mut self.params.freq_end)
                            .range(40.0..=2400.0)
                            .speed(5.0)
                            .suffix(" Hz"),
                    );
                    ui.checkbox(&mut self.params.arpeggio, "Arpegio");
                });
                ui.end_row();

                ui.label("Duración / Vol:");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Slider::new(&mut self.params.duration, 0.05..=1.2)
                            .suffix(" s")
                            .fixed_decimals(2),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.params.volume)
                            .range(0.1..=0.95)
                            .speed(0.02)
                            .prefix("vol "),
                    );
                });
                ui.end_row();

                ui.label("Envolvente ADSR:");
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.params.attack)
                            .range(0.01..=0.45)
                            .speed(0.01)
                            .prefix("Atq "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.params.decay)
                            .range(0.05..=0.6)
                            .speed(0.01)
                            .prefix("Cai "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.params.sustain)
                            .range(0.0..=1.0)
                            .speed(0.02)
                            .prefix("Sos "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.params.release)
                            .range(0.05..=0.5)
                            .speed(0.01)
                            .prefix("Lib "),
                    );
                });
                ui.end_row();

                ui.label("Efectos Retro:");
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::DragValue::new(&mut self.params.vibrato_hz)
                            .range(0.0..=20.0)
                            .speed(0.5)
                            .prefix("Vib ")
                            .suffix("Hz"),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.params.vibrato_depth)
                            .range(0.0..=0.15)
                            .speed(0.005)
                            .prefix("Prof "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.params.bitcrush)
                            .range(0..=6)
                            .prefix("Bits "),
                    );
                    ui.add(
                        egui::DragValue::new(&mut self.params.echo_mix)
                            .range(0.0..=0.65)
                            .speed(0.02)
                            .prefix("Eco "),
                    );
                });
                ui.end_row();
            });

        ui.add_space(8.0);
        let mut created = None;
        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Play, "Probar", ButtonStyle::Normal).clicked() {
                self.preview_synth();
            }
            if icons::button(
                ui,
                Icon::Save,
                "Guardar en sonidos/",
                ButtonStyle::Primary(theme::ok()),
            )
            .clicked()
            {
                created = save_wav_file(root, &self.params.name, &self.params.to_wav_bytes(), status);
            }
        });
        created
    }

    fn sequencer_panel_ui(
        &mut self,
        ui: &mut egui::Ui,
        root: &Path,
        status: &mut Status,
    ) -> Option<String> {
        // Presets de melodía y controles de tempo / pasos.
        ui.horizontal_wrapped(|ui| {
            if ui.button("Fanfarria Victoria").clicked() {
                self.sequencer = MelodySequencer::preset_victory_fanfare();
                self.preview_melody();
            }
            if ui.button("Derrota Retro").clicked() {
                self.sequencer = MelodySequencer::preset_defeat_jingle();
                self.preview_melody();
            }
            if ui.button("Bucle Aventura").clicked() {
                self.sequencer = MelodySequencer::preset_adventure_loop();
                self.preview_melody();
            }
            if ui.small_button("Limpiar").clicked() {
                self.sequencer.clear();
            }
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.label("Onda:");
            for w in [Wave::Square, Wave::Triangle, Wave::Saw] {
                ui.selectable_value(&mut self.sequencer.wave, w, w.label());
            }
            ui.separator();
            ui.label("Pasos:");
            for n in [8usize, 12, 16] {
                ui.selectable_value(&mut self.sequencer.steps, n, format!("{n}"));
            }
            ui.separator();
            ui.add(
                egui::DragValue::new(&mut self.sequencer.bpm)
                    .range(80.0..=240.0)
                    .speed(2.0)
                    .suffix(" BPM"),
            );
        });
        ui.add_space(4.0);

        // Cuadrícula tipo piano roll (Do6 arriba -> Do5 abajo).
        let steps = self.sequencer.steps.clamp(4, 16);
        egui::Frame::new()
            .fill(theme::editor())
            .stroke(Stroke::new(1.0, theme::border()))
            .corner_radius(6.0)
            .inner_margin(egui::Margin::same(6))
            .show(ui, |ui| {
                egui::Grid::new("piano_roll_grid")
                    .spacing([3.0, 3.0])
                    .show(ui, |ui| {
                        for row in (0..SCALE_NOTES.len()).rev() {
                            let (note_name, _) = SCALE_NOTES[row];
                            ui.label(
                                RichText::new(note_name)
                                    .small()
                                    .monospace()
                                    .color(theme::dim()),
                            );
                            for (step, slot) in self.sequencer.notes.iter_mut().enumerate().take(steps) {
                                let active = *slot == Some(row as u8);
                                let cell_color = if active {
                                    theme::accent()
                                } else if step % 4 == 0 {
                                    theme::surface()
                                } else {
                                    theme::panel()
                                };
                                let (rect, resp) =
                                    ui.allocate_exact_size(vec2(20.0, 16.0), Sense::click());
                                ui.painter().rect_filled(rect, 3.0, cell_color);
                                ui.painter().rect_stroke(
                                    rect,
                                    3.0,
                                    Stroke::new(
                                        1.0,
                                        if active {
                                            Color32::WHITE
                                        } else {
                                            theme::border()
                                        },
                                    ),
                                    egui::StrokeKind::Inside,
                                );
                                if resp.clicked() {
                                    *slot = if active { None } else { Some(row as u8) };
                                }
                            }
                            ui.end_row();
                        }
                    });
            });

        ui.add_space(5.0);
        let peaks = samples_to_peaks(&self.sequencer.synthesize(), 72);
        draw_waveform(ui, &peaks, theme::cyan(), None);

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label("Nombre:");
            ui.add(egui::TextEdit::singleline(&mut self.sequencer.name).desired_width(180.0));
            ui.label(RichText::new(".wav").color(theme::dim()));
        });
        ui.add_space(6.0);
        let mut created = None;
        ui.horizontal(|ui| {
            if icons::button(ui, Icon::Play, "Probar melodía", ButtonStyle::Normal).clicked() {
                self.preview_melody();
            }
            if icons::button(
                ui,
                Icon::Save,
                "Guardar melodía en sonidos/",
                ButtonStyle::Primary(theme::ok()),
            )
            .clicked()
            {
                created = save_wav_file(
                    root,
                    &self.sequencer.name,
                    &self.sequencer.to_wav_bytes(),
                    status,
                );
            }
        });
        created
    }
}

fn save_wav_file(root: &Path, raw_name: &str, bytes: &[u8], status: &mut Status) -> Option<String> {
    let name = raw_name.trim().to_owned();
    if !valid_name(&name) {
        status.error("usa solo letras, números y _ para el nombre del sonido");
        return None;
    }
    let rel = format!("sonidos/{name}.wav");
    let path = full(root, &rel);
    let res = std::fs::create_dir_all(path.parent().unwrap_or(root))
        .and_then(|()| std::fs::write(&path, bytes));
    match res {
        Ok(()) => {
            status.ok(format!("Guardado {rel} · úsalo con Audio.play(\"{rel}\")"));
            Some(rel)
        }
        Err(e) => {
            status.error(format!("no se pudo guardar {rel}: {e}"));
            None
        }
    }
}

fn draw_waveform(
    ui: &mut egui::Ui,
    peaks: &[f32],
    color: Color32,
    envelope: Option<&SfxParams>,
) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 52.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 5.0, theme::editor());
    let mid = rect.center().y;
    painter.hline(
        rect.x_range(),
        mid,
        Stroke::new(1.0, theme::dim().gamma_multiply(0.25)),
    );
    if !peaks.is_empty() {
        let step = rect.width() / peaks.len() as f32;
        for (i, &p) in peaks.iter().enumerate() {
            let x = rect.left() + (i as f32 + 0.5) * step;
            let h = (p * (rect.height() * 0.44)).max(1.5);
            let bar = Rect::from_center_size(pos2(x, mid), vec2((step * 0.65).max(1.5), h * 2.0));
            painter.rect_filled(bar, 1.5, color.gamma_multiply(0.85));
        }
    }
    // Superponer curva visual de envolvente ADSR.
    if let Some(sfx) = envelope {
        let pts: Vec<Pos2> = (0..=40)
            .map(|k| {
                let t = k as f32 / 40.0;
                let e = sfx.envelope_at(t);
                pos2(
                    rect.left() + t * rect.width(),
                    rect.bottom() - 4.0 - e * (rect.height() - 8.0),
                )
            })
            .collect();
        painter.add(egui::Shape::line(
            pts,
            Stroke::new(1.6, theme::cyan().gamma_multiply(0.9)),
        ));
    }
    painter.rect_stroke(
        rect,
        5.0,
        Stroke::new(1.0, theme::dim().gamma_multiply(0.2)),
        egui::StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sintetiza_y_decodifica_wav_valido() {
        let params = SfxParams::preset_coin();
        let bytes = params.to_wav_bytes();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        let (peaks, dur, sr) = wav_peaks(&bytes, 32).expect("WAV válido");
        assert_eq!(peaks.len(), 32);
        assert_eq!(sr, SAMPLE_RATE);
        assert!((dur - params.duration).abs() < 0.02);
        assert!(peaks.iter().any(|&p| p > 0.2));
    }

    #[test]
    fn presets_categorizados_adsr_efectos_y_secuenciador() {
        // Todas las categorías tienen 4 presets válidos que sintetizan audio no silencioso.
        for cat in SfxCategory::ALL {
            let presets = cat.presets();
            assert_eq!(presets.len(), 4, "categoría {:?}", cat);
            for (label, p) in presets {
                let bytes = p.to_wav_bytes();
                let (peaks, _, _) = wav_peaks(&bytes, 16).expect(label);
                assert!(
                    peaks.iter().any(|&v| v > 0.05),
                    "preset {label} no debe ser silencioso"
                );
            }
        }

        // Envolvente ADSR empieza en 0, alcanza pico 1 y cae a 0 al final.
        let sfx = SfxParams {
            attack: 0.2,
            decay: 0.2,
            sustain: 0.5,
            release: 0.2,
            vibrato_hz: 10.0,
            vibrato_depth: 0.08,
            bitcrush: 3,
            echo_mix: 0.3,
            ..SfxParams::preset_victory()
        };
        assert!(sfx.envelope_at(0.0) < 0.01);
        assert!((sfx.envelope_at(0.2) - 1.0).abs() < 0.01);
        assert!((sfx.envelope_at(0.6) - 0.5).abs() < 0.01);
        assert!(sfx.envelope_at(1.0) < 0.01);
        assert!(wav_peaks(&sfx.to_wav_bytes(), 16).is_some());

        // Secuenciador de fanfarrias genera WAV válido con la duración esperada.
        let seq = MelodySequencer::preset_victory_fanfare();
        let wav = seq.to_wav_bytes();
        let (peaks, dur, sr) = wav_peaks(&wav, 32).expect("WAV de fanfarria");
        assert_eq!(sr, SAMPLE_RATE);
        assert!(dur > 0.8 && dur < 3.0, "duración razonable: {dur}");
        assert!(peaks.iter().any(|&p| p > 0.2));
    }
}
