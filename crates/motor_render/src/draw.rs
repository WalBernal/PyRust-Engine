//! Lista de dibujo: lo que el juego quiere dibujar en este cuadro.
//!
//! El juego **no** habla con la GPU directamente. Durante el cuadro va anotando
//! órdenes (`rect`, `sprite`, `text`...) en una [`DrawList`]; al final del cuadro
//! el renderizador las ordena por capa, las agrupa por textura (*batching*) y
//! las envía a la GPU en muy pocas llamadas.
//!
//! # Espacios de coordenadas
//!
//! - [`Space::World`] (por defecto): unidades del mundo, Y hacia **arriba**,
//!   afectado por la cámara. Para el juego.
//! - [`Space::Screen`]: píxeles de la ventana, origen arriba a la izquierda,
//!   Y hacia **abajo** (igual que el ratón). Para interfaz (HUD, menús).
//!
//! # Orden de dibujo
//!
//! Se dibuja primero todo el mundo y después toda la pantalla. Dentro de cada
//! espacio, las capas (`layer`) menores van detrás; con la misma capa, lo que se
//! dibuja después queda encima.

use motor_core::Color;
use motor_core::math::{Vec2, vec2};

/// Identificador de una textura cargada en el renderizador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TextureId(pub(crate) u32);

impl TextureId {
    /// "Textura" especial: un rectángulo de color sólido (usa el tinte del sprite).
    /// Sirve para prototipos sin imágenes.
    pub const WHITE: TextureId = TextureId(u32::MAX);
    /// "Textura" especial: un círculo de color sólido con bordes suaves.
    pub const CIRCLE: TextureId = TextureId(u32::MAX - 1);

    /// Crea un identificador a partir de su número (para serializar o para
    /// enlazar con otros lenguajes). Un número que no corresponde a ninguna
    /// textura simplemente no se dibuja.
    pub const fn from_raw(raw: u32) -> Self {
        Self(raw)
    }

    /// Número interno del identificador.
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Identificador de una fuente tipográfica.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontId(pub(crate) u32);

impl FontId {
    /// Fuente por defecto (una fuente del sistema).
    pub const DEFAULT: FontId = FontId(0);
}

/// Espacio de coordenadas de una orden de dibujo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum Space {
    /// Mundo: unidades del juego, Y hacia arriba, sigue a la cámara.
    #[default]
    World,
    /// Pantalla: píxeles, origen arriba a la izquierda, Y hacia abajo.
    Screen,
}

/// Punto de referencia de un sprite o texto: qué parte de él se coloca en `position`.
///
/// Siempre se refiere a lo que se **ve** (arriba = arriba en pantalla), en
/// cualquier espacio.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Anchor {
    /// Esquina superior izquierda.
    TopLeft,
    /// Centro del borde superior.
    Top,
    /// Esquina superior derecha.
    TopRight,
    /// Centro del borde izquierdo.
    Left,
    /// Centro.
    #[default]
    Center,
    /// Centro del borde derecho.
    Right,
    /// Esquina inferior izquierda.
    BottomLeft,
    /// Centro del borde inferior.
    Bottom,
    /// Esquina inferior derecha.
    BottomRight,
}

impl Anchor {
    /// Fracciones (x: 0 = izquierda, 1 = derecha; y: 0 = arriba, 1 = abajo).
    pub fn factors(self) -> Vec2 {
        match self {
            Anchor::TopLeft => vec2(0.0, 0.0),
            Anchor::Top => vec2(0.5, 0.0),
            Anchor::TopRight => vec2(1.0, 0.0),
            Anchor::Left => vec2(0.0, 0.5),
            Anchor::Center => vec2(0.5, 0.5),
            Anchor::Right => vec2(1.0, 0.5),
            Anchor::BottomLeft => vec2(0.0, 1.0),
            Anchor::Bottom => vec2(0.5, 1.0),
            Anchor::BottomRight => vec2(1.0, 1.0),
        }
    }
}

/// Región rectangular de una textura, en píxeles (origen arriba a la izquierda).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TexRegion {
    /// Columna del borde izquierdo.
    pub x: f32,
    /// Fila del borde superior.
    pub y: f32,
    /// Ancho.
    pub w: f32,
    /// Alto.
    pub h: f32,
}

impl TexRegion {
    /// Crea una región.
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
}

/// Un sprite: una textura (o parte de ella) colocada en el mundo o la pantalla.
///
/// ```ignore
/// ctx.draw.sprite(Sprite::new(nave).at(pos).rotation(angulo).color(Color::RED));
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    /// Textura a dibujar.
    pub texture: TextureId,
    /// Posición del punto `anchor`.
    pub position: Vec2,
    /// Tamaño. `None` = el tamaño en píxeles de la textura (o de `region`).
    pub size: Option<Vec2>,
    /// Rotación en radianes alrededor de `anchor` (antihoraria en el mundo).
    pub rotation: f32,
    /// Tinte: se multiplica por el color de la textura. Blanco = sin cambios.
    pub color: Color,
    /// Punto de referencia.
    pub anchor: Anchor,
    /// Parte de la textura a usar (`None` = completa). Útil con hojas de sprites.
    pub region: Option<TexRegion>,
    /// Espejo horizontal.
    pub flip_x: bool,
    /// Espejo vertical.
    pub flip_y: bool,
    /// Capa. `None` = la capa actual de la [`DrawList`].
    pub layer: Option<i32>,
}

impl Sprite {
    /// Sprite con la textura completa, en el origen.
    pub fn new(texture: TextureId) -> Self {
        Self {
            texture,
            position: Vec2::ZERO,
            size: None,
            rotation: 0.0,
            color: Color::WHITE,
            anchor: Anchor::Center,
            region: None,
            flip_x: false,
            flip_y: false,
            layer: None,
        }
    }

    /// Cambia la posición.
    pub fn at(mut self, position: Vec2) -> Self {
        self.position = position;
        self
    }

    /// Cambia el tamaño.
    pub fn size(mut self, size: Vec2) -> Self {
        self.size = Some(size);
        self
    }

    /// Cambia la rotación (radianes).
    pub fn rotation(mut self, radians: f32) -> Self {
        self.rotation = radians;
        self
    }

    /// Cambia el tinte.
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Cambia el punto de referencia.
    pub fn anchor(mut self, anchor: Anchor) -> Self {
        self.anchor = anchor;
        self
    }

    /// Usa solo una parte de la textura.
    pub fn region(mut self, region: TexRegion) -> Self {
        self.region = Some(region);
        self
    }

    /// Espejo horizontal.
    pub fn flip_x(mut self, flip: bool) -> Self {
        self.flip_x = flip;
        self
    }

    /// Espejo vertical.
    pub fn flip_y(mut self, flip: bool) -> Self {
        self.flip_y = flip;
        self
    }

    /// Capa de dibujo.
    pub fn layer(mut self, layer: i32) -> Self {
        self.layer = Some(layer);
        self
    }
}

/// Un texto.
///
/// ```ignore
/// ctx.draw.text(Text::new("¡Hola!").at(vec2(0.0, 100.0)).size(48.0));
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// Contenido. Admite varias líneas con `\n`.
    pub content: String,
    /// Posición del punto `anchor`.
    pub position: Vec2,
    /// Alto de la letra, en unidades del espacio (píxeles en pantalla).
    pub size: f32,
    /// Color.
    pub color: Color,
    /// Punto de referencia (también decide la alineación de cada línea).
    pub anchor: Anchor,
    /// Fuente.
    pub font: FontId,
    /// Capa. `None` = la capa actual de la [`DrawList`].
    pub layer: Option<i32>,
}

impl Text {
    /// Texto blanco de tamaño 32, centrado en el origen.
    pub fn new(content: impl Into<String>) -> Self {
        Self {
            content: content.into(),
            position: Vec2::ZERO,
            size: 32.0,
            color: Color::WHITE,
            anchor: Anchor::Center,
            font: FontId::DEFAULT,
            layer: None,
        }
    }

    /// Cambia la posición.
    pub fn at(mut self, position: Vec2) -> Self {
        self.position = position;
        self
    }

    /// Cambia el tamaño de letra.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Cambia el color.
    pub fn color(mut self, color: Color) -> Self {
        self.color = color;
        self
    }

    /// Cambia el punto de referencia / alineación.
    pub fn anchor(mut self, anchor: Anchor) -> Self {
        self.anchor = anchor;
        self
    }

    /// Cambia la fuente.
    pub fn font(mut self, font: FontId) -> Self {
        self.font = font;
        self
    }

    /// Capa de dibujo.
    pub fn layer(mut self, layer: i32) -> Self {
        self.layer = Some(layer);
        self
    }
}

/// Qué se dibuja en un cuadrilátero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum QuadSource {
    /// Color sólido.
    Solid,
    /// Disco con bordes suavizados.
    Disk,
    /// Una textura (opcionalmente solo una región).
    Texture(TextureId, Option<TexRegion>),
}

/// Orden de dibujo de un cuadrilátero, tal como la anotó el juego.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct QuadCmd {
    pub space: Space,
    pub layer: i32,
    pub source: QuadSource,
    pub position: Vec2,
    pub size: Option<Vec2>,
    pub rotation: f32,
    pub color: Color,
    pub anchor: Anchor,
    pub flip_x: bool,
    pub flip_y: bool,
}

/// Orden de dibujo de un texto.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextCmd {
    pub space: Space,
    pub layer: i32,
    pub text: Text,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Command {
    Quad(QuadCmd),
    Text(TextCmd),
}

/// Órdenes de dibujo de un cuadro. El runtime la vacía después de dibujar.
#[derive(Debug, Default)]
pub struct DrawList {
    pub(crate) commands: Vec<Command>,
    space: Space,
    layer: i32,
}

impl DrawList {
    /// Espacio en el que se anotan las siguientes órdenes.
    pub fn space(&self) -> Space {
        self.space
    }

    /// Cambia el espacio de las siguientes órdenes (se reinicia a `World` cada cuadro).
    pub fn set_space(&mut self, space: Space) {
        self.space = space;
    }

    /// Capa de las siguientes órdenes.
    pub fn layer(&self) -> i32 {
        self.layer
    }

    /// Cambia la capa de las siguientes órdenes (se reinicia a 0 cada cuadro).
    pub fn set_layer(&mut self, layer: i32) {
        self.layer = layer;
    }

    /// Número de órdenes anotadas.
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// ¿No hay órdenes?
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// Borra todas las órdenes y reinicia espacio y capa.
    pub fn clear(&mut self) {
        self.commands.clear();
        self.space = Space::World;
        self.layer = 0;
    }

    /// Dibuja un sprite.
    pub fn sprite(&mut self, sprite: Sprite) {
        let source = match sprite.texture {
            TextureId::WHITE => QuadSource::Solid,
            TextureId::CIRCLE => QuadSource::Disk,
            texture => QuadSource::Texture(texture, sprite.region),
        };
        self.push_quad(QuadCmd {
            space: self.space,
            layer: sprite.layer.unwrap_or(self.layer),
            source,
            position: sprite.position,
            size: sprite.size,
            rotation: sprite.rotation,
            color: sprite.color,
            anchor: sprite.anchor,
            flip_x: sprite.flip_x,
            flip_y: sprite.flip_y,
        });
    }

    /// Rectángulo relleno, centrado en `center`.
    pub fn rect(&mut self, center: Vec2, size: Vec2, color: Color) {
        self.rect_rotated(center, size, 0.0, color);
    }

    /// Rectángulo relleno y girado `rotation` radianes alrededor de su centro.
    pub fn rect_rotated(&mut self, center: Vec2, size: Vec2, rotation: f32, color: Color) {
        self.push_quad(self.shape(QuadSource::Solid, center, size, rotation, color));
    }

    /// Contorno de un rectángulo centrado en `center`. El grosor crece hacia dentro.
    pub fn rect_outline(&mut self, center: Vec2, size: Vec2, thickness: f32, color: Color) {
        let half = size * 0.5;
        let t = thickness.min(half.x).min(half.y);
        let horizontal = vec2(size.x, t);
        let vertical = vec2(t, size.y - 2.0 * t);
        // En pantalla Y crece hacia abajo, pero el contorno es simétrico: da igual.
        self.rect(center + vec2(0.0, half.y - t * 0.5), horizontal, color);
        self.rect(center - vec2(0.0, half.y - t * 0.5), horizontal, color);
        self.rect(center + vec2(half.x - t * 0.5, 0.0), vertical, color);
        self.rect(center - vec2(half.x - t * 0.5, 0.0), vertical, color);
    }

    /// Círculo relleno.
    pub fn circle(&mut self, center: Vec2, radius: f32, color: Color) {
        let diameter = radius * 2.0;
        self.push_quad(self.shape(QuadSource::Disk, center, Vec2::splat(diameter), 0.0, color));
    }

    /// Línea recta de `a` a `b`.
    pub fn line(&mut self, a: Vec2, b: Vec2, thickness: f32, color: Color) {
        let delta = b - a;
        let length = delta.length();
        if length <= f32::EPSILON {
            return;
        }
        let angle = delta.y.atan2(delta.x);
        self.rect_rotated((a + b) * 0.5, vec2(length, thickness), angle, color);
    }

    /// Texto.
    pub fn text(&mut self, text: Text) {
        if text.content.is_empty() {
            return;
        }
        let layer = text.layer.unwrap_or(self.layer);
        self.commands.push(Command::Text(TextCmd {
            space: self.space,
            layer,
            text,
        }));
    }

    fn shape(
        &self,
        source: QuadSource,
        center: Vec2,
        size: Vec2,
        rotation: f32,
        color: Color,
    ) -> QuadCmd {
        QuadCmd {
            space: self.space,
            layer: self.layer,
            source,
            position: center,
            size: Some(size),
            rotation,
            color,
            anchor: Anchor::Center,
            flip_x: false,
            flip_y: false,
        }
    }

    fn push_quad(&mut self, quad: QuadCmd) {
        self.commands.push(Command::Quad(quad));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn espacio_y_capa_se_aplican_y_se_reinician() {
        let mut list = DrawList::default();
        list.set_layer(3);
        list.set_space(Space::Screen);
        list.rect(Vec2::ZERO, Vec2::ONE, Color::WHITE);
        let Command::Quad(q) = &list.commands[0] else {
            panic!("se esperaba un cuadrilátero");
        };
        assert_eq!((q.space, q.layer), (Space::Screen, 3));

        list.clear();
        assert!(list.is_empty());
        assert_eq!((list.space(), list.layer()), (Space::World, 0));
    }

    #[test]
    fn contorno_son_cuatro_rectangulos() {
        let mut list = DrawList::default();
        list.rect_outline(Vec2::ZERO, vec2(10.0, 10.0), 1.0, Color::WHITE);
        assert_eq!(list.len(), 4);
    }

    #[test]
    fn linea_de_longitud_cero_no_dibuja() {
        let mut list = DrawList::default();
        list.line(Vec2::ONE, Vec2::ONE, 2.0, Color::WHITE);
        list.text(Text::new(""));
        assert!(list.is_empty());
    }

    #[test]
    fn linea_se_orienta_hacia_su_destino() {
        let mut list = DrawList::default();
        list.line(Vec2::ZERO, vec2(0.0, 10.0), 2.0, Color::WHITE);
        let Command::Quad(q) = &list.commands[0] else {
            panic!("se esperaba un cuadrilátero");
        };
        assert_eq!(q.position, vec2(0.0, 5.0));
        assert_eq!(q.size, Some(vec2(10.0, 2.0)));
        assert!((q.rotation - std::f32::consts::FRAC_PI_2).abs() < 1e-6);
    }

    #[test]
    fn el_sprite_respeta_su_propia_capa() {
        let mut list = DrawList::default();
        list.set_layer(1);
        list.sprite(Sprite::new(TextureId(5)).layer(7));
        let Command::Quad(q) = &list.commands[0] else {
            panic!("se esperaba un cuadrilátero");
        };
        assert_eq!(q.layer, 7);
    }
}
