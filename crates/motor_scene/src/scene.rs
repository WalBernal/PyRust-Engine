//! Escenas y prefabs en JSON.
//!
//! Una **escena** describe un nivel: un mapa de tiles dibujado con caracteres
//! y una lista de entidades. Un **prefab** es una entidad "plantilla"
//! guardada aparte (por ejemplo `prefabs/moneda.json`) que se puede colocar
//! muchas veces. Ejemplo mínimo:
//!
//! ```json
//! {
//!   "nombre": "Nivel 1",
//!   "fondo": "#8fd3ff",
//!   "tilemap": {
//!     "imagen": "tiles.png",
//!     "tile": [16, 16],
//!     "leyenda": {
//!       "#": { "tile": 0, "solido": true },
//!       "o": { "prefab": "moneda" },
//!       "P": { "prefab": "jugador" }
//!     },
//!     "filas": [
//!       "..........",
//!       ".P...o....",
//!       "##########"
//!     ]
//!   },
//!   "entidades": [
//!     { "prefab": "meta", "posicion": [150, 40] }
//!   ],
//!   "propiedades": { "siguiente": "nivel2.json" }
//! }
//! ```
//!
//! Los componentes se leen con un [`ComponentRegistry`]: trae los del motor
//! (`sprite`, `animador`, `colisionador`, `cuerpo`, `personaje`, `etiquetas`)
//! y el juego puede registrar los suyos con [`ComponentRegistry::register`].

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use hecs::{Entity, EntityBuilder, World};
use motor_core::Color;
use motor_core::math::{Rect, Vec2, vec2};
use motor_render::{Anchor, Animation, SpriteSheet, TextureId};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::components::{
    GlobalTransform, Name, Parent, PrevTransform, SpriteAnimator, SpriteRenderer, Tags, Transform,
};
use crate::physics::{BodyKind, CharacterController, Collider, RigidBody, Shape};
use crate::tilemap::TileMap;

/// Límite de prefabs anidados (un prefab basado en otro...).
const MAX_PREFAB_DEPTH: usize = 16;

/// Lo que la escena necesita del sistema de assets.
pub trait SceneAssets {
    /// Carga (o reutiliza) una textura y devuelve su id y su tamaño en píxeles.
    fn texture(&mut self, path: &str) -> Result<(TextureId, (u32, u32)), String>;
    /// Devuelve el JSON de un prefab por su nombre.
    fn prefab(&mut self, name: &str) -> Result<Value, String>;
}

/// Error al cargar una escena.
#[derive(Debug)]
pub enum SceneError {
    /// El JSON está mal escrito o no tiene la forma esperada.
    Json(serde_json::Error),
    /// Falta un archivo (imagen, prefab...).
    Asset(String),
    /// El contenido no es válido (componente desconocido, carácter sin leyenda...).
    Invalid(String),
}

impl fmt::Display for SceneError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SceneError::Json(e) => write!(f, "JSON no válido: {e}"),
            SceneError::Asset(e) => write!(f, "no se pudo cargar: {e}"),
            SceneError::Invalid(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SceneError {}

impl From<serde_json::Error> for SceneError {
    fn from(e: serde_json::Error) -> Self {
        SceneError::Json(e)
    }
}

/// Resultado de cargar una escena.
#[derive(Debug, Clone, Default)]
pub struct LoadedScene {
    /// Nombre de la escena.
    pub name: String,
    /// Color de fondo, si la escena lo indica.
    pub background: Option<Color>,
    /// Todas las entidades creadas.
    pub entities: Vec<Entity>,
    /// Entidades con nombre.
    pub named: HashMap<String, Entity>,
    /// Rectángulo que ocupa el mapa de tiles (útil para limitar la cámara).
    pub bounds: Option<Rect>,
    /// Datos libres para el juego (`"propiedades"` en el JSON).
    pub properties: Map<String, Value>,
}

impl LoadedScene {
    /// Entidad por nombre.
    pub fn get(&self, name: &str) -> Option<Entity> {
        self.named.get(name).copied()
    }

    /// Lee una propiedad con el tipo que quieras.
    pub fn property<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        self.properties
            .get(key)
            .and_then(|v| serde_json::from_value(v.clone()).ok())
    }
}

// --- Registro de componentes ---------------------------------------------------

type Loader = Box<dyn Fn(&Value, &mut EntityBuilder, &mut dyn SceneAssets) -> Result<(), String>>;

/// Traduce nombres de componentes del JSON a componentes de Rust.
pub struct ComponentRegistry {
    loaders: BTreeMap<String, Loader>,
}

impl fmt::Debug for ComponentRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.loaders.keys()).finish()
    }
}

impl Default for ComponentRegistry {
    fn default() -> Self {
        let mut r = Self {
            loaders: BTreeMap::new(),
        };
        r.register_with("sprite", load_sprite);
        r.register_with("animador", load_animator);
        r.register_with("colisionador", load_collider);
        r.register_with("cuerpo", load_body);
        r.register_with("personaje", |v, b, _| {
            let def: CharacterDef = parse(v)?;
            b.add(CharacterController {
                gravity_scale: def.gravedad,
                ..CharacterController::default()
            });
            Ok(())
        });
        r.register_with("etiquetas", |v, b, _| {
            b.add(Tags(parse(v)?));
            Ok(())
        });
        r
    }
}

impl ComponentRegistry {
    /// Registra un componente propio que se lee directamente con serde.
    ///
    /// ```ignore
    /// #[derive(serde::Deserialize)]
    /// struct Moneda { valor: u32 }
    /// registry.register::<Moneda>("moneda");
    /// // En el JSON: "componentes": { "moneda": { "valor": 5 } }
    /// ```
    pub fn register<T: DeserializeOwned + hecs::Component>(&mut self, name: &str) {
        self.register_with(name, |v, b, _| {
            b.add(parse::<T>(v)?);
            Ok(())
        });
    }

    /// Registra un componente con una función de carga a medida.
    pub fn register_with(
        &mut self,
        name: &str,
        loader: impl Fn(&Value, &mut EntityBuilder, &mut dyn SceneAssets) -> Result<(), String>
        + 'static,
    ) {
        self.loaders.insert(name.to_owned(), Box::new(loader));
    }

    /// Nombres de los componentes registrados.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.loaders.keys().map(String::as_str)
    }

    fn load(
        &self,
        name: &str,
        value: &Value,
        builder: &mut EntityBuilder,
        assets: &mut dyn SceneAssets,
    ) -> Result<(), String> {
        let Some(loader) = self.loaders.get(name) else {
            let known: Vec<&str> = self.names().collect();
            return Err(format!(
                "componente desconocido '{name}' (disponibles: {})",
                known.join(", ")
            ));
        };
        loader(value, builder, assets)
    }
}

fn parse<T: DeserializeOwned>(value: &Value) -> Result<T, String> {
    T::deserialize(value).map_err(|e| e.to_string())
}

// --- Formato del archivo -----------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneFile {
    #[serde(default)]
    nombre: String,
    #[serde(default)]
    fondo: Option<ColorDef>,
    #[serde(default)]
    tilemap: Option<TileMapDef>,
    #[serde(default)]
    entidades: Vec<EntityDef>,
    #[serde(default)]
    propiedades: Map<String, Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct EntityDef {
    #[serde(default)]
    prefab: Option<String>,
    #[serde(default)]
    nombre: Option<String>,
    #[serde(default)]
    posicion: Option<[f32; 2]>,
    /// En grados.
    #[serde(default)]
    rotacion: Option<f32>,
    #[serde(default)]
    escala: Option<[f32; 2]>,
    #[serde(default)]
    componentes: Map<String, Value>,
    #[serde(default)]
    hijos: Vec<EntityDef>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TileMapDef {
    imagen: String,
    /// Tamaño de un tile en la imagen, en píxeles.
    tile: [u32; 2],
    /// Tamaño de un tile en el mundo (por defecto, el ancho en píxeles).
    #[serde(default)]
    tamano: Option<f32>,
    #[serde(default)]
    posicion: [f32; 2],
    #[serde(default = "default_tile_layer")]
    capa: i32,
    leyenda: BTreeMap<String, LegendDef>,
    filas: Vec<String>,
}

fn default_tile_layer() -> i32 {
    -10
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct LegendDef {
    #[serde(default)]
    tile: Option<u32>,
    #[serde(default)]
    solido: bool,
    #[serde(default)]
    prefab: Option<String>,
    #[serde(default)]
    componentes: Map<String, Value>,
}

/// Color en JSON: `"#rrggbb"`, `"#rrggbbaa"`, `[r, g, b]` o `[r, g, b, a]` (0..1, sRGB).
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
enum ColorDef {
    Hex(String),
    Rgb([f32; 3]),
    Rgba([f32; 4]),
}

impl ColorDef {
    fn to_color(&self) -> Result<Color, String> {
        match self {
            ColorDef::Rgb([r, g, b]) => Ok(Color::srgb(*r, *g, *b)),
            ColorDef::Rgba([r, g, b, a]) => Ok(Color::srgb(*r, *g, *b).with_alpha(*a)),
            ColorDef::Hex(s) => parse_hex(s).ok_or_else(|| format!("color no válido: '{s}'")),
        }
    }
}

fn parse_hex(s: &str) -> Option<Color> {
    Color::from_hex(s)
}

fn parse_anchor(s: &str) -> Result<Anchor, String> {
    Ok(match s {
        "centro" => Anchor::Center,
        "arriba" => Anchor::Top,
        "abajo" => Anchor::Bottom,
        "izquierda" => Anchor::Left,
        "derecha" => Anchor::Right,
        "arriba_izquierda" => Anchor::TopLeft,
        "arriba_derecha" => Anchor::TopRight,
        "abajo_izquierda" => Anchor::BottomLeft,
        "abajo_derecha" => Anchor::BottomRight,
        _ => {
            return Err(format!(
                "ancla desconocida '{s}' (usa centro, abajo, arriba_izquierda...)"
            ));
        }
    })
}

// --- Componentes del motor ---------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SpriteDef {
    /// Sin imagen, el sprite es una forma de color (`forma`).
    #[serde(default)]
    imagen: Option<String>,
    /// `"caja"` (por defecto) o `"circulo"`; solo se usa sin `imagen`.
    #[serde(default)]
    forma: Option<String>,
    #[serde(default)]
    tamano: Option<[f32; 2]>,
    #[serde(default)]
    color: Option<ColorDef>,
    #[serde(default)]
    capa: i32,
    #[serde(default)]
    ancla: Option<String>,
    /// Tamaño de cada cuadro si la imagen es una hoja de sprites.
    #[serde(default)]
    cuadro: Option<[u32; 2]>,
    #[serde(default)]
    indice: u32,
    #[serde(default)]
    voltear_x: bool,
    #[serde(default = "yes")]
    visible: bool,
}

fn yes() -> bool {
    true
}

fn one() -> f32 {
    1.0
}

fn load_sprite(
    v: &Value,
    b: &mut EntityBuilder,
    assets: &mut dyn SceneAssets,
) -> Result<(), String> {
    let def: SpriteDef = parse(v)?;
    let (texture, tex_size) = match (&def.imagen, def.forma.as_deref()) {
        (Some(_), Some(_)) => return Err("usa 'imagen' o 'forma', no las dos".to_owned()),
        (Some(path), None) => assets.texture(path)?,
        (None, shape) => {
            let texture = match shape.unwrap_or("caja") {
                "caja" => TextureId::WHITE,
                "circulo" => TextureId::CIRCLE,
                other => {
                    return Err(format!("forma desconocida '{other}' (usa caja o circulo)"));
                }
            };
            if def.tamano.is_none() {
                return Err("un sprite sin 'imagen' necesita 'tamano'".to_owned());
            }
            if def.cuadro.is_some() {
                return Err("'cuadro' solo tiene sentido con 'imagen'".to_owned());
            }
            (texture, (1, 1))
        }
    };
    let sheet = def
        .cuadro
        .map(|[w, h]| SpriteSheet::new(texture, tex_size, w, h));
    let pixel_size = def.cuadro.unwrap_or([tex_size.0, tex_size.1]);
    let mut sprite = SpriteRenderer::new(
        texture,
        def.tamano
            .map_or(vec2(pixel_size[0] as f32, pixel_size[1] as f32), Vec2::from),
    );
    sprite.sheet = sheet;
    sprite.frame = def.indice;
    sprite.layer = def.capa;
    sprite.flip_x = def.voltear_x;
    sprite.visible = def.visible;
    if let Some(c) = &def.color {
        sprite.color = c.to_color()?;
    }
    if let Some(a) = &def.ancla {
        sprite.anchor = parse_anchor(a)?;
    }
    b.add(sprite);
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AnimatorDef {
    animaciones: BTreeMap<String, AnimDef>,
    #[serde(default)]
    inicial: Option<String>,
    #[serde(default = "one")]
    velocidad: f32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct AnimDef {
    desde: u32,
    cuadros: u32,
    fps: f32,
    #[serde(default = "yes")]
    bucle: bool,
}

fn load_animator(v: &Value, b: &mut EntityBuilder, _: &mut dyn SceneAssets) -> Result<(), String> {
    let def: AnimatorDef = parse(v)?;
    let current = def
        .inicial
        .or_else(|| def.animaciones.keys().next().cloned())
        .unwrap_or_default();
    let animations = def
        .animaciones
        .into_iter()
        .map(|(name, a)| {
            let anim = if a.bucle {
                Animation::looping(a.desde, a.cuadros, a.fps)
            } else {
                Animation::once(a.desde, a.cuadros, a.fps)
            };
            (name, anim)
        })
        .collect();
    b.add(SpriteAnimator {
        animations,
        current,
        time: 0.0,
        speed: def.velocidad,
    });
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ColliderDef {
    #[serde(default = "default_shape")]
    forma: String,
    #[serde(default)]
    tamano: Option<[f32; 2]>,
    #[serde(default)]
    radio: Option<f32>,
    #[serde(default)]
    alto: Option<f32>,
    #[serde(default)]
    desplazamiento: [f32; 2],
    #[serde(default)]
    sensor: bool,
    #[serde(default)]
    friccion: Option<f32>,
    #[serde(default)]
    rebote: f32,
}

fn default_shape() -> String {
    "caja".to_owned()
}

fn load_collider(v: &Value, b: &mut EntityBuilder, _: &mut dyn SceneAssets) -> Result<(), String> {
    let def: ColliderDef = parse(v)?;
    let need = |field: Option<f32>, name: &str| {
        field.ok_or_else(|| format!("la forma '{}' necesita '{name}'", def.forma))
    };
    let shape = match def.forma.as_str() {
        "caja" => Shape::Box {
            size: Vec2::from(def.tamano.ok_or("la forma 'caja' necesita 'tamano'")?),
        },
        "circulo" => Shape::Circle {
            radius: need(def.radio, "radio")?,
        },
        "capsula" => Shape::Capsule {
            height: need(def.alto, "alto")?,
            radius: need(def.radio, "radio")?,
        },
        other => {
            return Err(format!(
                "forma desconocida '{other}' (usa caja, circulo o capsula)"
            ));
        }
    };
    let mut collider = Collider::new(shape);
    collider.offset = Vec2::from(def.desplazamiento);
    collider.sensor = def.sensor;
    collider.restitution = def.rebote;
    if let Some(f) = def.friccion {
        collider.friction = f;
    }
    b.add(collider);
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BodyDef {
    #[serde(default = "default_body")]
    tipo: String,
    #[serde(default = "one")]
    gravedad: f32,
    #[serde(default)]
    sin_rotacion: bool,
    #[serde(default)]
    velocidad: [f32; 2],
}

fn default_body() -> String {
    "dinamico".to_owned()
}

fn load_body(v: &Value, b: &mut EntityBuilder, _: &mut dyn SceneAssets) -> Result<(), String> {
    let def: BodyDef = parse(v)?;
    let kind = match def.tipo.as_str() {
        "dinamico" => BodyKind::Dynamic,
        "fijo" => BodyKind::Fixed,
        "cinematico" => BodyKind::Kinematic,
        other => {
            return Err(format!(
                "tipo de cuerpo desconocido '{other}' (usa dinamico, fijo o cinematico)"
            ));
        }
    };
    b.add(RigidBody {
        kind,
        gravity_scale: def.gravedad,
        lock_rotation: def.sin_rotacion,
        velocity: Vec2::from(def.velocidad),
    });
    Ok(())
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CharacterDef {
    #[serde(default = "one")]
    gravedad: f32,
}

// --- Carga ---------------------------------------------------------------------

/// Carga una escena desde texto JSON y crea sus entidades en `world`.
pub fn load_scene(
    world: &mut World,
    json: &str,
    registry: &ComponentRegistry,
    assets: &mut dyn SceneAssets,
) -> Result<LoadedScene, SceneError> {
    let file: SceneFile = serde_json::from_str(json)?;
    let mut loaded = LoadedScene {
        name: file.nombre,
        background: file
            .fondo
            .map(|c| c.to_color())
            .transpose()
            .map_err(SceneError::Invalid)?,
        properties: file.propiedades,
        ..LoadedScene::default()
    };

    let mut spawner = Spawner {
        world,
        registry,
        assets,
        out: &mut loaded,
    };
    if let Some(map) = file.tilemap {
        spawner.tilemap(map)?;
    }
    for def in file.entidades {
        spawner.entity(def, None)?;
    }
    Ok(loaded)
}

/// Crea una entidad a partir de un prefab en una posición.
pub fn spawn_prefab(
    world: &mut World,
    prefab: &str,
    position: Vec2,
    registry: &ComponentRegistry,
    assets: &mut dyn SceneAssets,
) -> Result<Entity, SceneError> {
    let mut scratch = LoadedScene::default();
    let mut spawner = Spawner {
        world,
        registry,
        assets,
        out: &mut scratch,
    };
    spawner.entity(
        EntityDef {
            prefab: Some(prefab.to_owned()),
            posicion: Some(position.to_array()),
            ..EntityDef::default()
        },
        None,
    )
}

/// Crea una entidad (con sus hijos) a partir de su descripción en JSON, con
/// el mismo formato que las entidades de una escena:
/// `{ "prefab": "moneda", "nombre": "...", "posicion": [x, y], "componentes": {...} }`.
///
/// Devuelve la entidad principal y todas las creadas (ella primero, luego sus hijos).
pub fn spawn_entity(
    world: &mut World,
    def: &Value,
    registry: &ComponentRegistry,
    assets: &mut dyn SceneAssets,
) -> Result<(Entity, Vec<Entity>), SceneError> {
    let def: EntityDef = serde_json::from_value(def.clone())
        .map_err(|e| SceneError::Invalid(format!("entidad no válida: {e}")))?;
    let mut created = LoadedScene::default();
    let mut spawner = Spawner {
        world,
        registry,
        assets,
        out: &mut created,
    };
    let entity = spawner.entity(def, None)?;
    Ok((entity, created.entities))
}

struct Spawner<'a> {
    world: &'a mut World,
    registry: &'a ComponentRegistry,
    assets: &'a mut dyn SceneAssets,
    out: &'a mut LoadedScene,
}

impl Spawner<'_> {
    fn tilemap(&mut self, def: TileMapDef) -> Result<(), SceneError> {
        let (texture, tex_size) = self
            .assets
            .texture(&def.imagen)
            .map_err(SceneError::Asset)?;
        let sheet = SpriteSheet::new(texture, tex_size, def.tile[0], def.tile[1]);
        let tile_size = def.tamano.unwrap_or(def.tile[0] as f32);
        let rows = def.filas.len();
        let cols = def
            .filas
            .iter()
            .map(|r| r.chars().count())
            .max()
            .unwrap_or(0);

        let mut legend: HashMap<char, LegendDef> = HashMap::new();
        for (key, entry) in def.leyenda {
            let mut chars = key.chars();
            let (Some(c), None) = (chars.next(), chars.next()) else {
                return Err(SceneError::Invalid(format!(
                    "las claves de la leyenda deben ser un solo carácter y '{key}' no lo es"
                )));
            };
            legend.insert(c, entry);
        }

        let origin = Vec2::from(def.posicion);
        let mut map = TileMap::new(sheet, tile_size, cols, rows);
        map.layer = def.capa;
        let mut spawns = Vec::new();
        for (row, line) in def.filas.iter().enumerate() {
            for (col, c) in line.chars().enumerate() {
                if (c == '.' || c == ' ') && !legend.contains_key(&c) {
                    continue;
                }
                let Some(entry) = legend.get(&c) else {
                    return Err(SceneError::Invalid(format!(
                        "el carácter '{c}' (fila {}, columna {}) no está en la leyenda",
                        row + 1,
                        col + 1
                    )));
                };
                map.set(col, row, entry.tile, entry.solido);
                if entry.prefab.is_some() || !entry.componentes.is_empty() {
                    spawns.push((entry.clone(), origin + map.cell_center(col, row)));
                }
            }
        }

        let bounds = map.local_bounds().translated(origin);
        let entity = self.world.spawn((
            Transform::from_position(origin),
            GlobalTransform(Transform::from_position(origin)),
            Name("tilemap".to_owned()),
            map,
        ));
        self.out.entities.push(entity);
        self.out.named.insert("tilemap".to_owned(), entity);
        self.out.bounds = Some(bounds);

        for (entry, position) in spawns {
            self.entity(
                EntityDef {
                    prefab: entry.prefab,
                    posicion: Some(position.to_array()),
                    componentes: entry.componentes,
                    ..EntityDef::default()
                },
                None,
            )?;
        }
        Ok(())
    }

    fn entity(&mut self, def: EntityDef, parent: Option<Entity>) -> Result<Entity, SceneError> {
        let def = self.resolve_prefab(def, 0)?;
        let label = def
            .nombre
            .clone()
            .or_else(|| def.prefab.clone())
            .unwrap_or_else(|| "(sin nombre)".to_owned());

        let transform = Transform {
            position: def.posicion.map_or(Vec2::ZERO, Vec2::from),
            rotation: def.rotacion.unwrap_or(0.0).to_radians(),
            scale: def.escala.map_or(Vec2::ONE, Vec2::from),
        };
        let mut builder = EntityBuilder::new();
        builder.add(transform);
        builder.add(PrevTransform(transform));
        builder.add(GlobalTransform(transform));
        if let Some(name) = &def.nombre {
            builder.add(Name(name.clone()));
        }
        if let Some(parent) = parent {
            builder.add(Parent(parent));
        }
        for (name, value) in &def.componentes {
            self.registry
                .load(name, value, &mut builder, self.assets)
                .map_err(|e| {
                    SceneError::Invalid(format!("entidad '{label}', componente '{name}': {e}"))
                })?;
        }

        let entity = self.world.spawn(builder.build());
        self.out.entities.push(entity);
        if let Some(name) = def.nombre {
            self.out.named.insert(name, entity);
        }
        for child in def.hijos {
            self.entity(child, Some(entity))?;
        }
        Ok(entity)
    }

    /// Si la entidad usa un prefab, combina el prefab con lo que la entidad cambia.
    fn resolve_prefab(&mut self, def: EntityDef, depth: usize) -> Result<EntityDef, SceneError> {
        let Some(prefab) = def.prefab.clone() else {
            return Ok(def);
        };
        if depth >= MAX_PREFAB_DEPTH {
            return Err(SceneError::Invalid(format!(
                "demasiados prefabs anidados (¿'{prefab}' se usa a sí mismo?)"
            )));
        }
        let base_json = self.assets.prefab(&prefab).map_err(SceneError::Asset)?;
        let base: EntityDef = serde_json::from_value(base_json)
            .map_err(|e| SceneError::Invalid(format!("prefab '{prefab}': {e}")))?;
        let base = self.resolve_prefab(base, depth + 1)?;

        let mut components = base.componentes;
        for (name, value) in def.componentes {
            match (components.get_mut(&name), value) {
                (Some(Value::Object(old)), Value::Object(new)) => old.extend(new),
                (_, value) => {
                    components.insert(name, value);
                }
            }
        }
        let mut hijos = base.hijos;
        hijos.extend(def.hijos);
        Ok(EntityDef {
            prefab: def.prefab,
            nombre: def.nombre.or(base.nombre),
            posicion: def.posicion.or(base.posicion),
            rotacion: def.rotacion.or(base.rotacion),
            escala: def.escala.or(base.escala),
            componentes: components,
            hijos,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[derive(Default)]
    struct FakeAssets {
        prefabs: HashMap<String, Value>,
    }

    impl SceneAssets for FakeAssets {
        fn texture(&mut self, path: &str) -> Result<(TextureId, (u32, u32)), String> {
            match path {
                "tiles.png" => Ok((TextureId::from_raw(1), (64, 16))),
                "jugador.png" => Ok((TextureId::from_raw(2), (96, 32))),
                _ => Err(format!("no existe {path}")),
            }
        }
        fn prefab(&mut self, name: &str) -> Result<Value, String> {
            self.prefabs
                .get(name)
                .cloned()
                .ok_or_else(|| format!("no existe el prefab {name}"))
        }
    }

    fn assets() -> FakeAssets {
        let mut a = FakeAssets::default();
        a.prefabs.insert(
            "jugador".into(),
            json!({
                "nombre": "jugador",
                "componentes": {
                    "sprite": { "imagen": "jugador.png", "cuadro": [32, 32], "capa": 5 },
                    "colisionador": { "forma": "caja", "tamano": [14, 26] },
                    "personaje": {},
                    "etiquetas": ["jugador"]
                }
            }),
        );
        a.prefabs.insert(
            "moneda".into(),
            json!({
                "componentes": {
                    "colisionador": { "forma": "circulo", "radio": 5, "sensor": true },
                    "etiquetas": ["moneda"]
                }
            }),
        );
        a.prefabs.insert(
            "moneda_dorada".into(),
            json!({ "prefab": "moneda", "componentes": { "colisionador": { "radio": 8 } } }),
        );
        a
    }

    #[test]
    fn carga_un_nivel_con_tilemap_y_prefabs() {
        let json = r##"{
            "nombre": "Prueba",
            "fondo": "#ff8000",
            "tilemap": {
                "imagen": "tiles.png",
                "tile": [16, 16],
                "leyenda": {
                    "=": { "tile": 0, "solido": true },
                    "o": { "prefab": "moneda" },
                    "P": { "prefab": "jugador" }
                },
                "filas": [
                    ".P..o",
                    "====="
                ]
            },
            "entidades": [ { "prefab": "moneda_dorada", "nombre": "especial", "posicion": [100, 50] } ],
            "propiedades": { "siguiente": "nivel2.json" }
        }"##;
        let mut world = World::new();
        let scene = load_scene(
            &mut world,
            json,
            &ComponentRegistry::default(),
            &mut assets(),
        )
        .unwrap();

        assert_eq!(scene.name, "Prueba");
        assert_eq!(scene.entities.len(), 4); // tilemap + jugador + 2 monedas
        assert_eq!(
            scene.property::<String>("siguiente").as_deref(),
            Some("nivel2.json")
        );
        assert_eq!(scene.bounds.unwrap().max, vec2(80.0, 32.0));

        let jugador = scene.get("jugador").unwrap();
        assert_eq!(
            world.get::<&Transform>(jugador).unwrap().position,
            vec2(24.0, 24.0)
        );
        let sprite = *world.get::<&SpriteRenderer>(jugador).unwrap();
        assert_eq!(sprite.size, vec2(32.0, 32.0));
        assert_eq!(sprite.layer, 5);
        assert!(world.get::<&CharacterController>(jugador).is_ok());

        let especial = scene.get("especial").unwrap();
        let collider = *world.get::<&Collider>(especial).unwrap();
        assert_eq!(collider.shape, Shape::Circle { radius: 8.0 });
        assert!(
            collider.sensor,
            "la herencia conserva los campos que no se cambian"
        );
        assert!(world.get::<&Tags>(especial).unwrap().has("moneda"));

        let map = world
            .get::<&TileMap>(scene.get("tilemap").unwrap())
            .unwrap();
        assert!(map.is_solid(0, 1));
        assert!(!map.is_solid(1, 0));
    }

    #[test]
    fn los_errores_explican_que_falla() {
        let registry = ComponentRegistry::default();
        let mut world = World::new();

        let err = load_scene(
            &mut world,
            r#"{ "entidades": [ { "nombre": "x", "componentes": { "volar": {} } } ] }"#,
            &registry,
            &mut assets(),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("componente desconocido 'volar'"), "{err}");

        let err = load_scene(
            &mut world,
            r#"{ "tilemap": { "imagen": "tiles.png", "tile": [16,16], "leyenda": {}, "filas": ["..X"] } }"#,
            &registry,
            &mut assets(),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("'X' (fila 1, columna 3)"), "{err}");

        let err = load_scene(
            &mut world,
            r#"{ "nombr": "typo" }"#,
            &registry,
            &mut assets(),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("nombr"), "{err}");
    }

    #[test]
    fn componentes_propios_e_hijos() {
        #[derive(Debug, Deserialize, PartialEq)]
        struct Vida {
            puntos: u32,
        }
        let mut registry = ComponentRegistry::default();
        registry.register::<Vida>("vida");
        let mut world = World::new();
        let scene = load_scene(
            &mut world,
            r#"{ "entidades": [ {
                "nombre": "nave", "posicion": [10, 0], "componentes": { "vida": { "puntos": 3 } },
                "hijos": [ { "nombre": "canon", "posicion": [0, 5] } ]
            } ] }"#,
            &registry,
            &mut assets(),
        )
        .unwrap();
        let nave = scene.get("nave").unwrap();
        let canon = scene.get("canon").unwrap();
        assert_eq!(*world.get::<&Vida>(nave).unwrap(), Vida { puntos: 3 });
        assert_eq!(world.get::<&Parent>(canon).unwrap().0, nave);
    }

    #[test]
    fn sprites_sin_imagen_y_entidades_desde_json() {
        let registry = ComponentRegistry::default();
        let mut world = World::new();
        let (e, all) = spawn_entity(
            &mut world,
            &json!({
                "nombre": "bloque",
                "posicion": [3, 4],
                "componentes": { "sprite": { "forma": "circulo", "tamano": [8, 8], "color": "#ff0000" } },
                "hijos": [ { "nombre": "ojo" } ]
            }),
            &registry,
            &mut assets(),
        )
        .unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0], e);
        let sprite = *world.get::<&SpriteRenderer>(e).unwrap();
        assert_eq!(sprite.texture, TextureId::CIRCLE);
        assert_eq!(sprite.size, vec2(8.0, 8.0));

        let err = spawn_entity(
            &mut world,
            &json!({ "componentes": { "sprite": { "forma": "caja" } } }),
            &registry,
            &mut assets(),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("necesita 'tamano'"), "{err}");
    }

    #[test]
    fn colores() {
        assert_eq!(parse_hex("#ffffff"), Some(Color::WHITE));
        assert_eq!(
            parse_hex("#00000080").map(|c| (c.a * 255.0).round()),
            Some(128.0)
        );
        assert_eq!(parse_hex("fff"), None);
        assert_eq!(parse_hex("#ggg000"), None);
    }
}
