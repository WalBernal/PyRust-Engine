//! Gestor de assets: carga cada archivo una sola vez, lo identifica por su
//! ruta (relativa a la carpeta de assets) y lo recarga al guardarlo si la
//! recarga en caliente está activa.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use motor_audio::{Audio, AudioError, SoundId};
use motor_render::{Renderer, TextureError, TextureFilter, TextureId};
use motor_scene::SceneAssets;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::Value;

/// Tiempo sin cambios que se espera antes de recargar un archivo (los
/// editores suelen escribir en varios pasos).
const SETTLE: Duration = Duration::from_millis(150);

/// Error al cargar un asset.
#[derive(Debug)]
pub enum AssetError {
    /// Error con una imagen.
    Texture(TextureError),
    /// Error con un sonido.
    Audio(AudioError),
}

impl fmt::Display for AssetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AssetError::Texture(e) => write!(f, "{e}"),
            AssetError::Audio(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for AssetError {}

impl From<TextureError> for AssetError {
    fn from(e: TextureError) -> Self {
        AssetError::Texture(e)
    }
}

impl From<AudioError> for AssetError {
    fn from(e: AudioError) -> Self {
        AssetError::Audio(e)
    }
}

struct HotReload {
    _watcher: RecommendedWatcher,
    events: Receiver<notify::Result<notify::Event>>,
    pending: HashMap<String, Instant>,
}

/// Caché de assets y recarga en caliente.
pub struct Assets {
    root: PathBuf,
    /// Filtro para las texturas cargadas con `ctx.texture(...)`.
    /// `Nearest` conserva los píxeles nítidos (*pixel art*).
    pub default_filter: TextureFilter,
    textures: HashMap<String, (TextureId, TextureFilter)>,
    /// Sin ventana: tamaño de las imágenes que se han pedido.
    headless_sizes: HashMap<String, (u32, u32)>,
    sounds: HashMap<String, SoundId>,
    prefabs: HashMap<String, Value>,
    hot: Option<HotReload>,
    changed: Vec<String>,
}

impl fmt::Debug for Assets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Assets")
            .field("root", &self.root)
            .field("textures", &self.textures.len())
            .field("sounds", &self.sounds.len())
            .field("hot_reload", &self.hot.is_some())
            .finish()
    }
}

impl Assets {
    pub(crate) fn new(root: &Path, hot_reload: bool) -> Self {
        let root = std::path::absolute(root).unwrap_or_else(|_| root.to_owned());
        let hot = if hot_reload {
            start_watcher(&root)
        } else {
            None
        };
        Self {
            root,
            default_filter: TextureFilter::Linear,
            textures: HashMap::new(),
            headless_sizes: HashMap::new(),
            sounds: HashMap::new(),
            prefabs: HashMap::new(),
            hot,
            changed: Vec::new(),
        }
    }

    /// Carpeta de assets.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Ruta completa de un asset.
    pub fn path(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    /// ¿Está activa la recarga en caliente?
    pub fn hot_reload(&self) -> bool {
        self.hot.is_some()
    }

    /// Archivos (rutas relativas) que cambiaron en este cuadro.
    pub fn changed(&self) -> &[String] {
        &self.changed
    }

    pub(crate) fn texture(
        &mut self,
        renderer: &mut Renderer,
        path: &str,
        filter: Option<TextureFilter>,
    ) -> Result<TextureId, TextureError> {
        let key = normalize(path);
        let filter = filter.unwrap_or(self.default_filter);
        if let Some(&(id, f)) = self.textures.get(&key)
            && f == filter
        {
            return Ok(id);
        }
        let id = renderer.load_texture(self.path(&key), filter)?;
        self.textures.insert(key, (id, filter));
        Ok(id)
    }

    /// Sin ventana no hay tarjeta gráfica: se comprueba que la imagen existe y
    /// se lee su tamaño (lo necesitan las hojas de sprites), pero se usa la
    /// textura blanca, porque no se dibuja nada.
    pub(crate) fn texture_headless(
        &mut self,
        path: &str,
    ) -> Result<(TextureId, (u32, u32)), TextureError> {
        let key = normalize(path);
        if let Some(&size) = self.headless_sizes.get(&key) {
            return Ok((TextureId::WHITE, size));
        }
        let full = self.path(&key);
        let size = image::image_dimensions(&full).map_err(|e| match e {
            image::ImageError::IoError(io) => TextureError::Io(full.clone(), io),
            other => TextureError::Decode(other),
        })?;
        self.headless_sizes.insert(key, size);
        Ok((TextureId::WHITE, size))
    }

    pub(crate) fn sound(&mut self, audio: &mut Audio, path: &str) -> Result<SoundId, AudioError> {
        let key = normalize(path);
        if let Some(&id) = self.sounds.get(&key) {
            return Ok(id);
        }
        let id = audio.load(self.path(&key))?;
        self.sounds.insert(key, id);
        Ok(id)
    }

    fn prefab(&mut self, name: &str) -> Result<Value, String> {
        if let Some(v) = self.prefabs.get(name) {
            return Ok(v.clone());
        }
        let path = self.path(&format!("prefabs/{name}.json"));
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("prefab '{name}' ({}): {e}", path.display()))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| format!("prefab '{name}': JSON no válido: {e}"))?;
        self.prefabs.insert(name.to_owned(), value.clone());
        Ok(value)
    }

    /// Revisa los cambios en disco y recarga lo que haga falta.
    pub(crate) fn poll(&mut self, renderer: Option<&mut Renderer>, audio: &mut Audio) {
        self.changed.clear();
        let Some(hot) = &mut self.hot else {
            return;
        };
        let now = Instant::now();
        while let Ok(event) = hot.events.try_recv() {
            let Ok(event) = event else { continue };
            if matches!(event.kind, EventKind::Access(_)) {
                continue;
            }
            for path in event.paths {
                if let Ok(rel) = path.strip_prefix(&self.root) {
                    hot.pending.insert(normalize(&rel.to_string_lossy()), now);
                }
            }
        }
        let ready: Vec<String> = hot
            .pending
            .iter()
            .filter(|(_, t)| now.duration_since(**t) >= SETTLE)
            .map(|(p, _)| p.clone())
            .collect();
        for p in &ready {
            hot.pending.remove(p);
        }

        let mut renderer = renderer;
        for rel in ready {
            if !self.path(&rel).is_file() {
                continue;
            }
            if let Some(&(id, filter)) = self.textures.get(&rel)
                && let Some(r) = renderer.as_deref_mut()
            {
                match reload_texture(r, &self.path(&rel), id, filter) {
                    Ok(()) => log::info!("recargada la imagen {rel}"),
                    Err(e) => log::warn!("no se pudo recargar {rel}: {e}"),
                }
            }
            if let Some(&id) = self.sounds.get(&rel) {
                match audio.reload(id, self.path(&rel)) {
                    Ok(()) => log::info!("recargado el sonido {rel}"),
                    Err(e) => log::warn!("no se pudo recargar {rel}: {e}"),
                }
            }
            if rel.ends_with(".json") {
                self.prefabs.clear();
                log::info!("cambió {rel}");
            }
            self.changed.push(rel);
        }
    }
}

/// Adaptador para que las escenas carguen imágenes y prefabs con el gestor.
pub(crate) struct SceneLoader<'a> {
    pub assets: &'a mut Assets,
    /// `None` en un contexto sin ventana: las imágenes solo se comprueban.
    pub renderer: Option<&'a mut Renderer>,
}

impl SceneAssets for SceneLoader<'_> {
    fn texture(&mut self, path: &str) -> Result<(TextureId, (u32, u32)), String> {
        let Some(renderer) = self.renderer.as_deref_mut() else {
            return self
                .assets
                .texture_headless(path)
                .map_err(|e| format!("{path}: {e}"));
        };
        let id = self
            .assets
            .texture(renderer, path, None)
            .map_err(|e| e.to_string())?;
        let size = renderer.texture_size(id).unwrap_or((1, 1));
        Ok((id, size))
    }

    fn prefab(&mut self, name: &str) -> Result<Value, String> {
        self.assets.prefab(name)
    }
}

fn reload_texture(
    renderer: &mut Renderer,
    path: &Path,
    id: TextureId,
    filter: TextureFilter,
) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let image = image::load_from_memory(&bytes)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let (w, h) = image.dimensions();
    renderer
        .replace_texture(id, w, h, image.as_raw(), filter)
        .map_err(|e| e.to_string())
}

fn start_watcher(root: &Path) -> Option<HotReload> {
    if !root.is_dir() {
        log::debug!("sin recarga en caliente: no existe {}", root.display());
        return None;
    }
    let (tx, rx) = channel();
    let mut watcher = match notify::recommended_watcher(tx) {
        Ok(w) => w,
        Err(e) => {
            log::warn!("sin recarga en caliente: {e}");
            return None;
        }
    };
    if let Err(e) = watcher.watch(root, RecursiveMode::Recursive) {
        log::warn!("sin recarga en caliente: {e}");
        return None;
    }
    log::info!("recarga en caliente activa en {}", root.display());
    Some(HotReload {
        _watcher: watcher,
        events: rx,
        pending: HashMap::new(),
    })
}

/// Ruta relativa con `/` como separador y sin `./` inicial.
fn normalize(path: &str) -> String {
    let p = path.replace('\\', "/");
    p.trim_start_matches("./").to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rutas_normalizadas() {
        assert_eq!(normalize(r"niveles\nivel1.json"), "niveles/nivel1.json");
        assert_eq!(normalize("./tiles.png"), "tiles.png");
    }

    #[test]
    fn prefabs_desde_disco_con_cache() {
        let dir = std::env::temp_dir().join(format!("motor-assets-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("prefabs")).unwrap();
        std::fs::write(dir.join("prefabs/caja.json"), r#"{ "nombre": "caja" }"#).unwrap();

        let mut assets = Assets::new(&dir, false);
        let v = assets.prefab("caja").unwrap();
        assert_eq!(v["nombre"], "caja");
        std::fs::remove_file(dir.join("prefabs/caja.json")).unwrap();
        assert!(assets.prefab("caja").is_ok(), "se sirve desde la caché");
        assert!(assets.prefab("otra").unwrap_err().contains("otra"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
