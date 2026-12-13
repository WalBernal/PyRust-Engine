//! Texto: fuentes, caché de glifos y maquetación (*layout*).
//!
//! Cada carácter (glifo) se rasteriza **una vez** por tamaño con `fontdue` y se
//! guarda en el atlas interno. Después, dibujar texto es dibujar un sprite por
//! letra, así que el texto se agrupa con las formas en la misma llamada de dibujo.
//!
//! Para que el texto se vea nítido, el tamaño de rasterizado se calcula en
//! **píxeles reales de pantalla** (tamaño × zoom de la cámara).

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use motor_core::math::{Vec2, vec2};

use crate::atlas::{AtlasRegion, ShelfPacker};
use crate::draw::FontId;

/// Tamaño máximo de rasterizado, para no llenar el atlas con letras gigantes.
pub(crate) const MAX_GLYPH_PX: f32 = 256.0;

/// Error al cargar una fuente.
#[derive(Debug)]
pub enum FontError {
    /// No se pudo leer el archivo.
    Io(PathBuf, std::io::Error),
    /// El archivo no es una fuente TrueType/OpenType válida.
    Invalid(String),
}

impl fmt::Display for FontError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(path, e) => write!(f, "no se pudo leer la fuente {}: {e}", path.display()),
            Self::Invalid(e) => write!(f, "fuente no válida: {e}"),
        }
    }
}

impl std::error::Error for FontError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    font: u32,
    ch: char,
    px: u16,
}

#[derive(Debug, Clone, Copy)]
struct GlyphInfo {
    /// Dónde está en el atlas (`None` para glifos sin imagen, como el espacio).
    region: Option<AtlasRegion>,
    /// Desplazamiento de la esquina inferior izquierda respecto a la línea base.
    offset: Vec2,
    advance: f32,
}

/// Un glifo colocado, en píxeles con Y hacia arriba, relativo al punto de anclaje.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct GlyphQuad {
    /// Esquina inferior izquierda.
    pub min: Vec2,
    pub size: Vec2,
    pub region: AtlasRegion,
}

/// Resultado de maquetar un texto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LayoutStatus {
    Ok,
    /// El atlas se llenó: algunos glifos faltan en este cuadro.
    AtlasFull,
    /// No hay ninguna fuente disponible.
    NoFont,
}

pub(crate) struct TextSystem {
    /// Posición 0 = fuente por defecto (puede faltar si el sistema no tiene ninguna conocida).
    fonts: Vec<Option<fontdue::Font>>,
    default_attempted: bool,
    glyphs: HashMap<GlyphKey, GlyphInfo>,
    warned_no_font: bool,
}

impl TextSystem {
    pub fn new() -> Self {
        Self {
            fonts: vec![None],
            default_attempted: false,
            glyphs: HashMap::new(),
            warned_no_font: false,
        }
    }

    pub fn load_font_bytes(&mut self, bytes: &[u8]) -> Result<FontId, FontError> {
        let font = fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
            .map_err(|e| FontError::Invalid(e.to_owned()))?;
        self.fonts.push(Some(font));
        Ok(FontId((self.fonts.len() - 1) as u32))
    }

    pub fn load_font(&mut self, path: &Path) -> Result<FontId, FontError> {
        let bytes = std::fs::read(path).map_err(|e| FontError::Io(path.to_owned(), e))?;
        self.load_font_bytes(&bytes)
    }

    /// Olvida todos los glifos (por ejemplo, porque se vació el atlas).
    pub fn clear_cache(&mut self) {
        self.glyphs.clear();
    }

    /// Índice de la fuente a usar: la pedida, o la de por defecto, o la primera cargada.
    fn resolve_font(&mut self, id: FontId) -> Option<usize> {
        if !self.default_attempted {
            self.default_attempted = true;
            self.fonts[0] = load_system_font();
        }
        let wanted = id.0 as usize;
        if self.fonts.get(wanted).is_some_and(Option::is_some) {
            return Some(wanted);
        }
        self.fonts.iter().position(Option::is_some)
    }

    /// Ancho y alto (en píxeles de rasterizado `px`) que ocupará `text`.
    pub fn measure(&mut self, text: &str, font: FontId, px: f32) -> Vec2 {
        let Some(index) = self.resolve_font(font) else {
            return Vec2::ZERO;
        };
        let Some(font) = self.fonts[index].as_ref() else {
            return Vec2::ZERO;
        };
        let metrics = LineMetrics::of(font, px);
        let mut width: f32 = 0.0;
        let mut lines = 0;
        for line in text.split('\n') {
            lines += 1;
            let mut pen = 0.0;
            let mut prev = None;
            for ch in line.chars() {
                if let Some(p) = prev {
                    pen += font.horizontal_kern(p, ch, px).unwrap_or(0.0);
                }
                pen += font.metrics(ch, px).advance_width;
                prev = Some(ch);
            }
            width = width.max(pen);
        }
        vec2(width, metrics.block_height(lines))
    }

    /// Coloca los glifos de `text`, rasterizando y subiendo al atlas los que falten.
    ///
    /// `anchor`: x 0..1 (izquierda→derecha), y 0..1 (arriba→abajo).
    pub fn layout(
        &mut self,
        text: &str,
        font: FontId,
        px: f32,
        anchor: Vec2,
        atlas: &mut GlyphAtlas<'_>,
        out: &mut Vec<GlyphQuad>,
    ) -> LayoutStatus {
        let Some(index) = self.resolve_font(font) else {
            if !self.warned_no_font {
                self.warned_no_font = true;
                log::warn!(
                    "no se encontró ninguna fuente del sistema; carga una con `load_font` para ver texto"
                );
            }
            return LayoutStatus::NoFont;
        };
        let Self { fonts, glyphs, .. } = self;
        let Some(font) = fonts[index].as_ref() else {
            return LayoutStatus::NoFont;
        };

        let px_key = px.round().clamp(1.0, MAX_GLYPH_PX) as u16;
        let px = f32::from(px_key);
        let metrics = LineMetrics::of(font, px);
        let lines: Vec<&str> = text.split('\n').collect();
        let block_height = metrics.block_height(lines.len());
        let y_offset = block_height * anchor.y;

        let mut status = LayoutStatus::Ok;
        let mut placed: Vec<(GlyphInfo, f32)> = Vec::new();

        for (line_index, line) in lines.iter().enumerate() {
            placed.clear();
            let baseline = -metrics.ascent - line_index as f32 * metrics.line_height;

            // 1.ª pasada: obtener glifos y avanzar la pluma (para conocer el ancho).
            let mut pen = 0.0;
            let mut prev = None;
            for ch in line.chars() {
                if let Some(p) = prev {
                    pen += font.horizontal_kern(p, ch, px).unwrap_or(0.0);
                }
                prev = Some(ch);
                let key = GlyphKey {
                    font: index as u32,
                    ch,
                    px: px_key,
                };
                let info = match glyphs.get(&key) {
                    Some(info) => *info,
                    None => match rasterize(font, ch, px, atlas) {
                        Some(info) => {
                            glyphs.insert(key, info);
                            info
                        }
                        None => {
                            status = LayoutStatus::AtlasFull;
                            pen += font.metrics(ch, px).advance_width;
                            continue;
                        }
                    },
                };
                placed.push((info, pen));
                pen += info.advance;
            }

            // 2.ª pasada: alinear la línea y emitir los glifos con imagen.
            let x_offset = -pen * anchor.x;
            for (info, x) in &placed {
                if let Some(region) = info.region {
                    out.push(GlyphQuad {
                        min: vec2(x + x_offset, baseline + y_offset) + info.offset,
                        size: vec2(region.w as f32, region.h as f32),
                        region,
                    });
                }
            }
        }
        status
    }
}

/// Métricas verticales de una fuente a un tamaño.
struct LineMetrics {
    ascent: f32,
    descent: f32,
    line_height: f32,
}

impl LineMetrics {
    fn of(font: &fontdue::Font, px: f32) -> Self {
        match font.horizontal_line_metrics(px) {
            Some(m) => Self {
                ascent: m.ascent,
                descent: m.descent,
                line_height: m.new_line_size,
            },
            None => Self {
                ascent: px * 0.8,
                descent: -px * 0.2,
                line_height: px * 1.2,
            },
        }
    }

    fn block_height(&self, lines: usize) -> f32 {
        if lines == 0 {
            return 0.0;
        }
        (self.ascent - self.descent) + (lines - 1) as f32 * self.line_height
    }
}

/// Dónde guardar los glifos nuevos: el empaquetador reserva el hueco y `upload`
/// copia los píxeles RGBA a esa región de la textura de la GPU.
pub(crate) struct GlyphAtlas<'a> {
    pub packer: &'a mut ShelfPacker,
    pub upload: &'a mut dyn FnMut(AtlasRegion, &[u8]),
}

fn rasterize(
    font: &fontdue::Font,
    ch: char,
    px: f32,
    atlas: &mut GlyphAtlas<'_>,
) -> Option<GlyphInfo> {
    let (metrics, coverage) = font.rasterize(ch, px);
    let offset = vec2(metrics.xmin as f32, metrics.ymin as f32);
    if metrics.width == 0 || metrics.height == 0 {
        return Some(GlyphInfo {
            region: None,
            offset,
            advance: metrics.advance_width,
        });
    }
    let region = atlas
        .packer
        .alloc(metrics.width as u32, metrics.height as u32)?;
    // Glifo blanco con la cobertura en el canal alfa: el color lo pone el tinte.
    let rgba: Vec<u8> = coverage.iter().flat_map(|&a| [255, 255, 255, a]).collect();
    (atlas.upload)(region, &rgba);
    Some(GlyphInfo {
        region: Some(region),
        offset,
        advance: metrics.advance_width,
    })
}

/// Rutas habituales de fuentes del sistema, por orden de preferencia.
fn system_font_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(windir) = std::env::var_os("WINDIR") {
        let fonts = Path::new(&windir).join("Fonts");
        for name in ["segoeui.ttf", "arial.ttf", "tahoma.ttf", "verdana.ttf"] {
            candidates.push(fonts.join(name));
        }
    }
    for path in [
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        "/usr/share/fonts/noto/NotoSans-Regular.ttf",
        "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/Library/Fonts/Arial.ttf",
    ] {
        candidates.push(PathBuf::from(path));
    }
    candidates
}

fn load_system_font() -> Option<fontdue::Font> {
    for path in system_font_candidates() {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        match fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()) {
            Ok(font) => {
                log::info!("fuente por defecto: {}", path.display());
                return Some(font);
            }
            Err(e) => log::debug!("fuente descartada {}: {e}", path.display()),
        }
    }
    None
}
