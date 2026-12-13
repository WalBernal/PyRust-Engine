//! Audio de Motor sobre [kira](https://docs.rs/kira): efectos de sonido y música.
//!
//! Si el equipo no tiene salida de audio (un servidor, la CI), [`Audio`]
//! sigue funcionando en silencio: los sonidos se cargan igual y `play` no hace nada.
//!
//! ```ignore
//! let salto = ctx.sound("sonidos/salto.wav")?;
//! ctx.audio.play(salto);
//! ```

use std::fmt;
use std::io::Cursor;
use std::path::Path;

use kira::sound::static_sound::{StaticSoundData, StaticSoundHandle};
use kira::{AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween};

/// Identificador de un sonido cargado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SoundId(u32);

/// Error al cargar un sonido.
#[derive(Debug)]
pub enum AudioError {
    /// No se pudo leer el archivo.
    Io(std::path::PathBuf, std::io::Error),
    /// El archivo no es un audio válido (se admiten WAV y OGG).
    Decode(String),
}

impl fmt::Display for AudioError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AudioError::Io(path, e) => write!(f, "no se pudo leer {}: {e}", path.display()),
            AudioError::Decode(e) => write!(f, "audio no válido: {e}"),
        }
    }
}

impl std::error::Error for AudioError {}

/// Reproductor de sonidos.
pub struct Audio {
    manager: Option<AudioManager<DefaultBackend>>,
    sounds: Vec<StaticSoundData>,
    music: Option<StaticSoundHandle>,
    volume: f32,
}

impl fmt::Debug for Audio {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Audio")
            .field("available", &self.is_available())
            .field("sounds", &self.sounds.len())
            .field("volume", &self.volume)
            .finish()
    }
}

impl Default for Audio {
    fn default() -> Self {
        Self::new()
    }
}

impl Audio {
    /// Abre el dispositivo de audio por defecto (o queda en silencio si no hay).
    pub fn new() -> Self {
        let manager = match AudioManager::<DefaultBackend>::new(AudioManagerSettings::default()) {
            Ok(m) => Some(m),
            Err(e) => {
                log::warn!("sin audio: no se pudo abrir el dispositivo ({e})");
                None
            }
        };
        Self::with_manager(manager)
    }

    /// Audio desactivado (todo funciona, pero no suena nada).
    pub fn silent() -> Self {
        Self::with_manager(None)
    }

    fn with_manager(manager: Option<AudioManager<DefaultBackend>>) -> Self {
        Self {
            manager,
            sounds: Vec::new(),
            music: None,
            volume: 1.0,
        }
    }

    /// ¿Hay un dispositivo de audio funcionando?
    pub fn is_available(&self) -> bool {
        self.manager.is_some()
    }

    /// Carga un sonido desde un archivo WAV u OGG.
    pub fn load(&mut self, path: impl AsRef<Path>) -> Result<SoundId, AudioError> {
        let data = decode_file(path.as_ref())?;
        self.sounds.push(data);
        Ok(SoundId((self.sounds.len() - 1) as u32))
    }

    /// Carga un sonido desde memoria (por ejemplo con `include_bytes!`).
    pub fn load_bytes(&mut self, bytes: &[u8]) -> Result<SoundId, AudioError> {
        let data = decode_bytes(bytes.to_vec())?;
        self.sounds.push(data);
        Ok(SoundId((self.sounds.len() - 1) as u32))
    }

    /// Vuelve a leer un sonido del disco (recarga en caliente).
    pub fn reload(&mut self, id: SoundId, path: impl AsRef<Path>) -> Result<(), AudioError> {
        let data = decode_file(path.as_ref())?;
        if let Some(slot) = self.sounds.get_mut(id.0 as usize) {
            *slot = data;
        }
        Ok(())
    }

    /// Volumen general (0 = silencio, 1 = normal).
    pub fn volume(&self) -> f32 {
        self.volume
    }

    /// Cambia el volumen general.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 2.0);
        let db = amplitude_to_db(self.volume);
        if let Some(m) = &mut self.manager {
            m.main_track().set_volume(db, Tween::default());
        }
    }

    /// Reproduce un sonido una vez.
    pub fn play(&mut self, id: SoundId) {
        self.play_with(id, 1.0, 1.0);
    }

    /// Reproduce un sonido con un volumen (0..1) y una velocidad/tono (1 = normal).
    ///
    /// Variar un poco el tono en cada reproducción (por ejemplo 0.9..1.1) evita
    /// que un sonido repetido resulte cansino.
    pub fn play_with(&mut self, id: SoundId, volume: f32, pitch: f32) {
        let (Some(manager), Some(data)) = (&mut self.manager, self.sounds.get(id.0 as usize))
        else {
            return;
        };
        let data = data
            .volume(amplitude_to_db(volume))
            .playback_rate(f64::from(pitch.max(0.01)));
        if let Err(e) = manager.play(data) {
            log::warn!("no se pudo reproducir un sonido: {e}");
        }
    }

    /// Reproduce un sonido en bucle como música (sustituye a la anterior).
    pub fn play_music(&mut self, id: SoundId, volume: f32) {
        self.stop_music();
        let (Some(manager), Some(data)) = (&mut self.manager, self.sounds.get(id.0 as usize))
        else {
            return;
        };
        let data = data.volume(amplitude_to_db(volume)).loop_region(..);
        match manager.play(data) {
            Ok(handle) => self.music = Some(handle),
            Err(e) => log::warn!("no se pudo reproducir la música: {e}"),
        }
    }

    /// Detiene la música.
    pub fn stop_music(&mut self) {
        if let Some(mut music) = self.music.take() {
            music.stop(Tween::default());
        }
    }
}

/// Convierte un volumen lineal (amplitud) en decibelios.
fn amplitude_to_db(amplitude: f32) -> Decibels {
    if amplitude <= 0.001 {
        Decibels::SILENCE
    } else {
        Decibels((20.0 * amplitude.log10()).max(Decibels::SILENCE.0))
    }
}

fn decode_file(path: &Path) -> Result<StaticSoundData, AudioError> {
    let bytes = std::fs::read(path).map_err(|e| AudioError::Io(path.to_owned(), e))?;
    decode_bytes(bytes)
}

fn decode_bytes(bytes: Vec<u8>) -> Result<StaticSoundData, AudioError> {
    StaticSoundData::from_cursor(Cursor::new(bytes)).map_err(|e| AudioError::Decode(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WAV mínimo: 16 bits, mono, 8000 Hz, 100 muestras de silencio.
    fn wav() -> Vec<u8> {
        let samples = 100u32;
        let data_len = samples * 2;
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&(36 + data_len).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes()); // PCM
        v.extend_from_slice(&1u16.to_le_bytes()); // mono
        v.extend_from_slice(&8000u32.to_le_bytes());
        v.extend_from_slice(&16000u32.to_le_bytes());
        v.extend_from_slice(&2u16.to_le_bytes());
        v.extend_from_slice(&16u16.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&data_len.to_le_bytes());
        v.resize(v.len() + data_len as usize, 0);
        v
    }

    #[test]
    fn sin_dispositivo_todo_sigue_funcionando() {
        let mut audio = Audio::silent();
        let id = audio.load_bytes(&wav()).unwrap();
        audio.play(id);
        audio.play_music(id, 0.5);
        audio.stop_music();
        audio.set_volume(0.3);
        assert!(!audio.is_available());
    }

    #[test]
    fn los_archivos_no_validos_dan_error() {
        let mut audio = Audio::silent();
        assert!(matches!(
            audio.load_bytes(b"no soy audio"),
            Err(AudioError::Decode(_))
        ));
        assert!(matches!(
            audio.load("no-existe.wav"),
            Err(AudioError::Io(..))
        ));
    }

    #[test]
    fn volumen_en_decibelios() {
        assert_eq!(amplitude_to_db(1.0).0, 0.0);
        assert!((amplitude_to_db(0.5).0 + 6.02).abs() < 0.01);
        assert_eq!(amplitude_to_db(0.0), Decibels::SILENCE);
    }
}
