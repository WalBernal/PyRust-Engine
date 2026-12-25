//! Reproductor de sonidos del proyecto y mini-estudio de efectos retro 8-bit.
//!
//! Permite escuchar `.wav` y `.ogg` al hacer clic en el árbol (con forma de onda),
//! copiar `Audio.play(...)` en un clic y sintetizar nuevos efectos `.wav` sin
//! salir del IDE.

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

/// Parámetros de un efecto sonoro retro.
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
    /// Duración en segundos.
    pub duration: f32,
    /// Volumen (0.1..1.0).
    pub volume: f32,
    /// Arpegio de dos notas (típico de moneda o victoria).
    pub arpeggio: bool,
}

impl Default for SfxParams {
    fn default() -> Self {
        Self::preset_coin()
    }
}

impl SfxParams {
    /// Preset: recoger moneda o gema.
    pub fn preset_coin() -> Self {
        Self {
            name: "moneda".to_owned(),
            wave: Wave::Square,
            freq_start: 988.0,
            freq_end: 1319.0,
            duration: 0.22,
            volume: 0.45,
            arpeggio: true,
        }
    }

    /// Preset: salto de personaje.
    pub fn preset_jump() -> Self {
        Self {
            name: "salto".to_owned(),
            wave: Wave::Triangle,
            freq_start: 220.0,
            freq_end: 660.0,
            duration: 0.18,
            volume: 0.55,
            arpeggio: false,
        }
    }

    /// Preset: disparo / láser.
    pub fn preset_laser() -> Self {
        Self {
            name: "disparo".to_owned(),
            wave: Wave::Saw,
            freq_start: 920.0,
            freq_end: 180.0,
            duration: 0.16,
            volume: 0.45,
            arpeggio: false,
        }
    }

    /// Preset: golpe o daño.
    pub fn preset_hit() -> Self {
        Self {
            name: "golpe".to_owned(),
            wave: Wave::Noise,
            freq_start: 300.0,
            freq_end: 70.0,
            duration: 0.20,
            volume: 0.55,
            arpeggio: false,
        }
    }

    /// Preset: power-up / victoria corta.
    pub fn preset_powerup() -> Self {
        Self {
            name: "victoria".to_owned(),
            wave: Wave::Square,
            freq_start: 440.0,
            freq_end: 880.0,
            duration: 0.36,
            volume: 0.45,
            arpeggio: true,
        }
    }

    /// Preset: puerta o mecanismo.
    pub fn preset_door() -> Self {
        Self {
            name: "puerta".to_owned(),
            wave: Wave::Triangle,
            freq_start: 160.0,
            freq_end: 320.0,
            duration: 0.28,
            volume: 0.50,
            arpeggio: false,
        }
    }

    /// Sintetiza las muestras PCM mono en `-1.0..=1.0`.
    pub fn synthesize(&self) -> Vec<f32> {
        let count = ((self.duration.clamp(0.03, 2.0) * SAMPLE_RATE as f32) as usize).max(64);
        let mut out = Vec::with_capacity(count);
        let mut phase = 0.0_f32;
        let mut rng: u32 = 0x1234_5678;
        for i in 0..count {
            let t = i as f32 / count as f32;
            let freq = if self.arpeggio {
                if t < 0.35 {
                    self.freq_start
                } else {
                    self.freq_end
                }
            } else {
                self.freq_start + (self.freq_end - self.freq_start) * t
            };
            phase = (phase + freq.max(20.0) / SAMPLE_RATE as f32) % 1.0;
            let raw = match self.wave {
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
                    rng ^= rng << 13;
                    rng ^= rng >> 17;
                    rng ^= rng << 5;
                    let n = (rng & 0xffff) as f32 / 32768.0 - 1.0;
                    // Modulación suave por frecuencia para distinguir graves/agudos.
                    n * (0.5 + 0.5 * (phase * TAU).sin())
                }
            };
            // Envolvente con ataque corto y caída suave (sin clics).
            let attack = (t / 0.03).min(1.0);
            let decay = (1.0 - t).powf(1.2);
            out.push((raw * attack * decay * self.volume).clamp(-1.0, 1.0));
        }
        out
    }

    /// Genera los bytes de un archivo WAV PCM 16 bits mono.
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

/// Estado del reproductor de audio y estudio 8-bit del IDE.
#[derive(Default)]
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
    /// Parámetros del efecto en edición.
    pub params: SfxParams,
}

impl AudioStudio {
    fn ensure_audio(&mut self) -> &mut Audio {
        self.audio.get_or_insert_with(Audio::new)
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
        let audio = self.ensure_audio();
        if let Ok(id) = audio.load_bytes(&wav) {
            audio.play(id);
        }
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
                        "Haz clic en un sonido .wav/.ogg del árbol para escucharlo, o crea efectos 8-bit.",
                    )
                    .color(theme::dim()),
                );
                if icons::button(
                    ui,
                    Icon::Sound,
                    "+ Nuevo sonido 8-bit",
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
                    if ui.small_button("+ Crear efecto 8-bit").clicked() {
                        self.synth_open = true;
                    }
                });
            });
        });

        if !self.peaks.is_empty() {
            ui.add_space(4.0);
            draw_waveform(ui, &self.peaks, theme::accent());
        }
    }

    /// Ventana del sintetizador retro 8-bit. Devuelve la ruta creada si se guardó.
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
            .default_width(400.0)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Elige un preset, ajusta los parámetros y guárdalo directamente en sonidos/.",
                    )
                    .small()
                    .color(theme::dim()),
                );
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for (label, preset) in [
                        ("Moneda", SfxParams::preset_coin()),
                        ("Salto", SfxParams::preset_jump()),
                        ("Disparo", SfxParams::preset_laser()),
                        ("Golpe", SfxParams::preset_hit()),
                        ("Puerta", SfxParams::preset_door()),
                        ("Victoria", SfxParams::preset_powerup()),
                    ] {
                        if ui.button(label).clicked() {
                            self.params = preset;
                            self.preview_synth();
                        }
                    }
                });
                ui.separator();
                let peaks = {
                    let samples = self.params.synthesize();
                    let buckets = 64;
                    let mut p = vec![0.0_f32; buckets];
                    for (i, &s) in samples.iter().enumerate() {
                        let b = (i * buckets / samples.len()).min(buckets - 1);
                        p[b] = p[b].max(s.abs());
                    }
                    p
                };
                draw_waveform(ui, &peaks, theme::ok());
                ui.add_space(6.0);

                egui::Grid::new("sfx_grid")
                    .num_columns(2)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Nombre:");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.params.name)
                                    .desired_width(170.0),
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

                        ui.label("Tono inicial:");
                        ui.add(
                            egui::Slider::new(&mut self.params.freq_start, 60.0..=2000.0)
                                .suffix(" Hz"),
                        );
                        ui.end_row();

                        ui.label("Tono final:");
                        ui.add(
                            egui::Slider::new(&mut self.params.freq_end, 40.0..=2400.0)
                                .suffix(" Hz"),
                        );
                        ui.end_row();

                        ui.label("Duración:");
                        ui.add(
                            egui::Slider::new(&mut self.params.duration, 0.05..=1.2).suffix(" s"),
                        );
                        ui.end_row();

                        ui.label("Volumen:");
                        ui.add(egui::Slider::new(&mut self.params.volume, 0.1..=0.95));
                        ui.end_row();

                        ui.label("Arpegio:");
                        ui.checkbox(&mut self.params.arpeggio, "Salto en dos notas");
                        ui.end_row();
                    });

                ui.add_space(8.0);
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
                        let name = self.params.name.trim().to_owned();
                        if !valid_name(&name) {
                            status.error("usa solo letras, números y _ para el nombre del sonido");
                        } else {
                            let rel = format!("sonidos/{name}.wav");
                            let path = full(root, &rel);
                            let res = std::fs::create_dir_all(path.parent().unwrap_or(root))
                                .and_then(|()| std::fs::write(&path, self.params.to_wav_bytes()));
                            match res {
                                Ok(()) => {
                                    status.ok(format!(
                                        "Guardado {rel} · úsalo con Audio.play(\"{rel}\")"
                                    ));
                                    created = Some(rel);
                                    close_now = true;
                                }
                                Err(e) => status.error(format!("no se pudo guardar {rel}: {e}")),
                            }
                        }
                    }
                });
            });
        self.synth_open = open && !close_now;
        created
    }
}

fn draw_waveform(ui: &mut egui::Ui, peaks: &[f32], color: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 5.0, theme::editor());
    let mid = rect.center().y;
    painter.hline(
        rect.x_range(),
        mid,
        Stroke::new(1.0, theme::dim().gamma_multiply(0.25)),
    );
    if peaks.is_empty() {
        return;
    }
    let step = rect.width() / peaks.len() as f32;
    for (i, &p) in peaks.iter().enumerate() {
        let x = rect.left() + (i as f32 + 0.5) * step;
        let h = (p * (rect.height() * 0.44)).max(1.5);
        let bar = Rect::from_center_size(pos2(x, mid), vec2((step * 0.65).max(1.5), h * 2.0));
        painter.rect_filled(bar, 1.5, color.gamma_multiply(0.85));
    }
    painter.rect_stroke(
        rect,
        5.0,
        Stroke::new(1.0, theme::dim().gamma_multiply(0.2)),
        egui::StrokeKind::Inside,
    );
    let _ = Pos2::ZERO;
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
}
