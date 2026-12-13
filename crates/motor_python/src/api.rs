//! Objetos globales de Python: `Input`, `Draw`, `Camera`, `Scene`, `Time`,
//! `Audio` y `Game`. Cada uno es la única instancia de una clase sin estado
//! que lee y escribe el contexto del cuadro actual.

use motor_core::math::{Rect, Vec2};
use motor_render::{Anchor, Space, Sprite, Text};
use motor_runtime::Context;
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict};
use serde_json::{Map, Value, json};

use crate::color::{PyColor, to_hex};
use crate::entity::{PyEntity, is_alive};
use crate::host;
use crate::keys::{key_codes_or_err, mouse_button};
use crate::state::{Follow, ScriptSpec, shared, with_ctx};
use crate::vec2::{PyVec2, V2};

// --- Utilidades ------------------------------------------------------------------

pub(crate) fn parse_anchor(name: &str) -> PyResult<Anchor> {
    Ok(match name.trim().to_lowercase().as_str() {
        "center" | "centro" => Anchor::Center,
        "top" | "arriba" => Anchor::Top,
        "bottom" | "abajo" => Anchor::Bottom,
        "left" | "izquierda" => Anchor::Left,
        "right" | "derecha" => Anchor::Right,
        "top_left" | "arriba_izquierda" => Anchor::TopLeft,
        "top_right" | "arriba_derecha" => Anchor::TopRight,
        "bottom_left" | "abajo_izquierda" => Anchor::BottomLeft,
        "bottom_right" | "abajo_derecha" => Anchor::BottomRight,
        _ => {
            return Err(PyValueError::new_err(format!(
                "ancla desconocida '{name}' (usa \"center\", \"top_left\", \"bottom\"...)"
            )));
        }
    })
}

/// Dibuja en el espacio y la capa pedidos, y deja la lista como estaba.
fn draw_in(
    screen: bool,
    layer: Option<i32>,
    f: impl FnOnce(&mut Context) -> PyResult<()>,
) -> PyResult<()> {
    with_ctx(|ctx| {
        let (space, old_layer) = (ctx.draw.space(), ctx.draw.layer());
        ctx.draw
            .set_space(if screen { Space::Screen } else { Space::World });
        if let Some(l) = layer {
            ctx.draw.set_layer(l);
        }
        let result = f(ctx);
        ctx.draw.set_space(space);
        ctx.draw.set_layer(old_layer);
        result
    })?
}

fn color_or_white(c: Option<PyColor>) -> motor_core::Color {
    c.map_or(motor_core::Color::WHITE, |c| c.0)
}

/// Convierte un objeto de Python (dict, lista...) a JSON.
pub(crate) fn to_json(py: Python<'_>, obj: &Bound<'_, PyAny>) -> PyResult<Value> {
    let text: String = py
        .import("motor")?
        .getattr("_to_json")?
        .call1((obj,))?
        .extract()?;
    serde_json::from_str(&text).map_err(|e| PyValueError::new_err(e.to_string()))
}

/// Convierte JSON a un objeto de Python.
pub(crate) fn from_json<'py>(py: Python<'py>, value: &Value) -> PyResult<Bound<'py, PyAny>> {
    py.import("json")?
        .getattr("loads")?
        .call1((value.to_string(),))
}

fn rect_tuple(r: Rect) -> (PyVec2, PyVec2) {
    (PyVec2::from_vec(r.min), PyVec2::from_vec(r.max))
}

// --- Input -------------------------------------------------------------------------

/// Teclado y ratón.
#[pyclass(frozen, name = "_Input", module = "motor")]
pub struct InputApi;

fn any_key(
    ctx: &Context,
    key: &str,
    test: fn(&motor_runtime::Input, motor_runtime::KeyCode) -> bool,
) -> PyResult<bool> {
    Ok(key_codes_or_err(key)?
        .into_iter()
        .any(|k| test(&ctx.input, k)))
}

#[pymethods]
impl InputApi {
    /// ¿Está pulsada la tecla?
    fn key_down(&self, key: &str) -> PyResult<bool> {
        with_ctx(|ctx| any_key(ctx, key, motor_runtime::Input::key_down))?
    }

    /// ¿Se pulsó la tecla en este cuadro?
    fn key_pressed(&self, key: &str) -> PyResult<bool> {
        with_ctx(|ctx| any_key(ctx, key, motor_runtime::Input::key_pressed))?
    }

    /// ¿Se soltó la tecla en este cuadro?
    fn key_released(&self, key: &str) -> PyResult<bool> {
        with_ctx(|ctx| any_key(ctx, key, motor_runtime::Input::key_released))?
    }

    /// -1, 0 o 1 según qué tecla de las dos esté pulsada.
    fn axis(&self, negative: &str, positive: &str) -> PyResult<f64> {
        let neg = self.key_down(negative)?;
        let pos = self.key_down(positive)?;
        Ok(f64::from(i8::from(pos) - i8::from(neg)))
    }

    /// Dirección de movimiento (longitud 0 o 1). Sin argumentos usa WASD y
    /// las flechas a la vez.
    #[pyo3(signature = (left = None, right = None, down = None, up = None))]
    fn vector(
        &self,
        left: Option<&str>,
        right: Option<&str>,
        down: Option<&str>,
        up: Option<&str>,
    ) -> PyResult<PyVec2> {
        let custom = left.is_some() || right.is_some() || down.is_some() || up.is_some();
        let pressed = |keys: &[&str]| -> PyResult<bool> {
            for k in keys {
                if self.key_down(k)? {
                    return Ok(true);
                }
            }
            Ok(false)
        };
        let dir = |key: Option<&str>, defaults: [&'static str; 2]| -> PyResult<bool> {
            match key {
                Some(k) => pressed(&[k]),
                None if custom => Ok(false),
                None => pressed(&defaults),
            }
        };
        let x =
            f32::from(i8::from(dir(right, ["D", "RIGHT"])?) - i8::from(dir(left, ["A", "LEFT"])?));
        let y = f32::from(i8::from(dir(up, ["W", "UP"])?) - i8::from(dir(down, ["S", "DOWN"])?));
        Ok(PyVec2::from_vec(Vec2::new(x, y).normalize_or_zero()))
    }

    /// ¿Se pulsó cualquier tecla en este cuadro?
    fn any_key_pressed(&self) -> PyResult<bool> {
        with_ctx(|ctx| {
            crate::keys::key_names()
                .iter()
                .filter_map(|(_, v)| crate::keys::key_codes(v))
                .flatten()
                .any(|k| ctx.input.key_pressed(k))
        })
    }

    /// Posición del ratón en el mundo.
    fn mouse_position(&self) -> PyResult<PyVec2> {
        with_ctx(|ctx| PyVec2::from_vec(ctx.mouse_world()))
    }

    /// Posición del ratón en la ventana (píxeles, Y hacia abajo).
    fn mouse_screen(&self) -> PyResult<PyVec2> {
        with_ctx(|ctx| {
            let (x, y) = ctx.input.mouse_position();
            PyVec2::from_vec(Vec2::new(x, y))
        })
    }

    /// ¿Está pulsado el botón del ratón?
    #[pyo3(signature = (button = "LEFT"))]
    fn mouse_down(&self, button: &str) -> PyResult<bool> {
        let b = mouse_button(button)?;
        with_ctx(|ctx| ctx.input.mouse_down(b))
    }

    /// ¿Se pulsó el botón del ratón en este cuadro?
    #[pyo3(signature = (button = "LEFT"))]
    fn mouse_pressed(&self, button: &str) -> PyResult<bool> {
        let b = mouse_button(button)?;
        with_ctx(|ctx| ctx.input.mouse_pressed(b))
    }

    /// ¿Se soltó el botón del ratón en este cuadro?
    #[pyo3(signature = (button = "LEFT"))]
    fn mouse_released(&self, button: &str) -> PyResult<bool> {
        let b = mouse_button(button)?;
        with_ctx(|ctx| ctx.input.mouse_released(b))
    }

    /// Movimiento de la rueda en este cuadro (positivo = hacia arriba).
    fn scroll(&self) -> PyResult<f64> {
        with_ctx(|ctx| f64::from(ctx.input.scroll_delta()))
    }
}

// --- Draw ------------------------------------------------------------------------------

/// Dibujo inmediato (dura un cuadro: llámalo en cada `on_update`).
#[pyclass(frozen, name = "_Draw", module = "motor")]
pub struct DrawApi;

#[pymethods]
impl DrawApi {
    /// Rectángulo relleno centrado en `center`.
    #[pyo3(signature = (center, size, color = None, rotation = 0.0, screen = false, layer = None))]
    fn rect(
        &self,
        center: V2,
        size: V2,
        color: Option<PyColor>,
        rotation: f64,
        screen: bool,
        layer: Option<i32>,
    ) -> PyResult<()> {
        draw_in(screen, layer, |ctx| {
            ctx.draw.rect_rotated(
                center.vec(),
                size.vec(),
                (rotation as f32).to_radians(),
                color_or_white(color),
            );
            Ok(())
        })
    }

    /// Contorno de un rectángulo.
    #[pyo3(signature = (center, size, color = None, thickness = 1.0, screen = false, layer = None))]
    fn rect_outline(
        &self,
        center: V2,
        size: V2,
        color: Option<PyColor>,
        thickness: f64,
        screen: bool,
        layer: Option<i32>,
    ) -> PyResult<()> {
        draw_in(screen, layer, |ctx| {
            ctx.draw.rect_outline(
                center.vec(),
                size.vec(),
                thickness as f32,
                color_or_white(color),
            );
            Ok(())
        })
    }

    /// Círculo relleno.
    #[pyo3(signature = (center, radius, color = None, screen = false, layer = None))]
    fn circle(
        &self,
        center: V2,
        radius: f64,
        color: Option<PyColor>,
        screen: bool,
        layer: Option<i32>,
    ) -> PyResult<()> {
        draw_in(screen, layer, |ctx| {
            ctx.draw
                .circle(center.vec(), radius as f32, color_or_white(color));
            Ok(())
        })
    }

    /// Línea recta.
    #[pyo3(signature = (start, end, color = None, thickness = 1.0, screen = false, layer = None))]
    fn line(
        &self,
        start: V2,
        end: V2,
        color: Option<PyColor>,
        thickness: f64,
        screen: bool,
        layer: Option<i32>,
    ) -> PyResult<()> {
        draw_in(screen, layer, |ctx| {
            ctx.draw.line(
                start.vec(),
                end.vec(),
                thickness as f32,
                color_or_white(color),
            );
            Ok(())
        })
    }

    /// Texto. `anchor` decide qué punto del texto queda en `position`.
    #[pyo3(signature = (text, position, size = 16.0, color = None, anchor = "center", screen = false, layer = None))]
    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        text: &Bound<'_, PyAny>,
        position: V2,
        size: f64,
        color: Option<PyColor>,
        anchor: &str,
        screen: bool,
        layer: Option<i32>,
    ) -> PyResult<()> {
        let content = text.str()?.to_string();
        let anchor = parse_anchor(anchor)?;
        draw_in(screen, layer, |ctx| {
            ctx.draw.text(
                Text::new(content)
                    .at(position.vec())
                    .size(size as f32)
                    .color(color_or_white(color))
                    .anchor(anchor),
            );
            Ok(())
        })
    }

    /// Imagen de la carpeta del proyecto. `size=None` = su tamaño en píxeles.
    #[pyo3(signature = (path, position, size = None, rotation = 0.0, color = None, flip_x = false, anchor = "center", screen = false, layer = None))]
    #[allow(clippy::too_many_arguments)]
    fn image(
        &self,
        path: &str,
        position: V2,
        size: Option<V2>,
        rotation: f64,
        color: Option<PyColor>,
        flip_x: bool,
        anchor: &str,
        screen: bool,
        layer: Option<i32>,
    ) -> PyResult<()> {
        let anchor = parse_anchor(anchor)?;
        draw_in(screen, layer, |ctx| {
            let texture = ctx
                .texture(path)
                .map_err(|e| PyRuntimeError::new_err(format!("{path}: {e}")))?;
            let mut sprite = Sprite::new(texture)
                .at(position.vec())
                .rotation((rotation as f32).to_radians())
                .color(color_or_white(color))
                .anchor(anchor)
                .flip_x(flip_x);
            if let Some(s) = size {
                sprite = sprite.size(s.vec());
            }
            ctx.draw.sprite(sprite);
            Ok(())
        })
    }
}

// --- Camera ---------------------------------------------------------------------------

/// Cámara del mundo.
#[pyclass(frozen, name = "_Camera", module = "motor")]
pub struct CameraApi;

#[pymethods]
impl CameraApi {
    /// Punto del mundo que se ve en el centro de la pantalla.
    #[getter]
    fn position(&self) -> PyResult<PyVec2> {
        with_ctx(|ctx| PyVec2::from_vec(ctx.camera.position))
    }

    #[setter]
    fn set_position(&self, value: V2) -> PyResult<()> {
        with_ctx(|ctx| ctx.camera.position = value.vec())
    }

    /// Acercamiento (2 = todo el doble de grande).
    #[getter]
    fn zoom(&self) -> PyResult<f64> {
        with_ctx(|ctx| f64::from(ctx.camera.zoom))
    }

    #[setter]
    fn set_zoom(&self, zoom: f64) -> PyResult<()> {
        if zoom <= 0.0 {
            return Err(PyValueError::new_err("el zoom debe ser mayor que 0"));
        }
        with_ctx(|ctx| ctx.camera.zoom = zoom as f32)
    }

    /// Sigue a una entidad (`None` = dejar de seguir). `speed` = rapidez con
    /// la que la alcanza (0 = pegada a ella).
    #[pyo3(signature = (entity, speed = 8.0))]
    fn follow(&self, entity: Option<PyEntity>, speed: f64) -> PyResult<()> {
        let follow = match entity {
            Some(e) => Some(Follow {
                entity: e
                    .entity()
                    .ok_or_else(|| PyValueError::new_err("entidad no válida"))?,
                speed: speed.max(0.0) as f32,
            }),
            None => None,
        };
        // Al empezar a seguir, saltar directamente al objetivo.
        if let Some(f) = follow {
            with_ctx(|ctx| {
                if let Ok(t) = ctx.world.get::<&motor_scene::Transform>(f.entity) {
                    ctx.camera.position = t.position;
                }
            })?;
        }
        shared(|s| s.follow = follow);
        Ok(())
    }

    /// Límites que la cámara no muestra por fuera: `(min, max)` o `None`.
    /// Al cargar una escena con mapa de tiles se ajustan al mapa.
    #[getter]
    fn bounds(&self) -> Option<(PyVec2, PyVec2)> {
        shared(|s| s.camera_bounds.map(rect_tuple))
    }

    #[setter]
    fn set_bounds(&self, bounds: Option<(V2, V2)>) {
        shared(|s| {
            s.camera_bounds = bounds.map(|(a, b)| Rect::from_corners(a.vec(), b.vec()));
        });
    }

    /// Rectángulo visible del mundo: `(min, max)`.
    #[getter]
    fn visible_rect(&self) -> PyResult<(PyVec2, PyVec2)> {
        with_ctx(|ctx| rect_tuple(ctx.visible_world_rect()))
    }

    /// Convierte un punto de la pantalla (píxeles) al mundo.
    fn screen_to_world(&self, point: V2) -> PyResult<PyVec2> {
        with_ctx(|ctx| PyVec2::from_vec(ctx.screen_to_world(point.vec())))
    }

    /// Convierte un punto del mundo a la pantalla (píxeles).
    fn world_to_screen(&self, point: V2) -> PyResult<PyVec2> {
        with_ctx(|ctx| PyVec2::from_vec(ctx.world_to_screen(point.vec())))
    }
}

// --- Scene ----------------------------------------------------------------------------

/// Escena actual: entidades, carga de niveles y consultas.
#[pyclass(frozen, name = "_Scene", module = "motor")]
pub struct SceneApi;

#[pymethods]
impl SceneApi {
    /// Cambia de escena al terminar este cuadro.
    fn load(&self, path: String) {
        shared(|s| s.pending_scene = Some(path));
    }

    /// Vuelve a cargar la escena actual (al terminar este cuadro).
    fn reload(&self) -> PyResult<()> {
        let path = shared(|s| s.scene.path.clone())
            .ok_or_else(|| PyRuntimeError::new_err("no hay ninguna escena cargada"))?;
        shared(|s| s.pending_scene = Some(path));
        Ok(())
    }

    /// Crea una entidad: desde un prefab, con componentes como en el JSON, con
    /// un script (clase que hereda de `Script`) y los valores de sus campos.
    #[pyo3(signature = (prefab = None, position = None, *, name = None, script = None, components = None, tags = None, **fields))]
    #[allow(clippy::too_many_arguments)]
    fn spawn(
        &self,
        py: Python<'_>,
        prefab: Option<String>,
        position: Option<V2>,
        name: Option<String>,
        script: Option<&Bound<'_, PyAny>>,
        components: Option<&Bound<'_, PyAny>>,
        tags: Option<Vec<String>>,
        fields: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<PyEntity> {
        let mut def = Map::new();
        if let Some(p) = prefab {
            def.insert("prefab".into(), Value::String(p));
        }
        if let Some(n) = name {
            def.insert("nombre".into(), Value::String(n));
        }
        if let Some(p) = position {
            let v = p.vec();
            def.insert("posicion".into(), json!([v.x, v.y]));
        }
        let mut comps = match components {
            Some(c) => match to_json(py, c)? {
                Value::Object(m) => m,
                _ => {
                    return Err(PyValueError::new_err(
                        "components debe ser un diccionario: {\"sprite\": {...}, ...}",
                    ));
                }
            },
            None => Map::new(),
        };
        if let Some(t) = tags {
            comps.insert("etiquetas".into(), json!(t));
        }
        if !comps.is_empty() {
            def.insert("componentes".into(), Value::Object(comps));
        }
        let def = Value::Object(def);

        let (entity, _) = with_ctx(|ctx| ctx.spawn_json(&def))?
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        let fields = fields.filter(|f| !f.is_empty());
        if let Some(cls) = script {
            host::attach_script(py, entity, cls, fields)?;
        } else if let Some(f) = fields {
            // Campos para el script que trae el prefab (se aplican antes de on_start).
            let has_script = with_ctx(|ctx| ctx.world.satisfies::<&ScriptSpec>(entity))?;
            if !has_script {
                let names: Vec<String> = f.keys().iter().map(|k| k.to_string()).collect();
                with_ctx(|ctx| motor_scene::despawn_recursive(&mut ctx.world, entity))?;
                return Err(PyValueError::new_err(format!(
                    "parámetros desconocidos: {}. Los campos son para un script: pásalo con \
                     script=Clase o usa un prefab que tenga \"script\"",
                    names.join(", ")
                )));
            }
            host::set_pending_fields(entity, f.clone().unbind());
        }
        host::instantiate_pending(py)?;
        Ok(PyEntity::new(entity))
    }

    /// Primera entidad con ese nombre (o `None`).
    fn find(&self, name: &str) -> PyResult<Option<PyEntity>> {
        with_ctx(|ctx| {
            let found = ctx
                .world
                .query::<(motor_scene::Entity, &motor_scene::Name)>()
                .iter()
                .filter(|(_, n)| n.0 == name)
                .map(|(e, _)| e)
                .min_by_key(|e| e.id());
            found.filter(|e| is_alive(ctx, *e)).map(PyEntity::new)
        })
    }

    /// Entidades con una etiqueta.
    fn find_all(&self, tag: &str) -> PyResult<Vec<PyEntity>> {
        with_ctx(|ctx| {
            let mut list: Vec<motor_scene::Entity> = ctx
                .world
                .query::<(motor_scene::Entity, &motor_scene::Tags)>()
                .iter()
                .filter(|(_, t)| t.has(tag))
                .map(|(e, _)| e)
                .collect();
            list.retain(|e| is_alive(ctx, *e));
            list.sort_by_key(|e| e.id());
            list.into_iter().map(PyEntity::new).collect()
        })
    }

    /// Todas las entidades.
    fn entities(&self) -> PyResult<Vec<PyEntity>> {
        with_ctx(|ctx| {
            let mut list: Vec<motor_scene::Entity> = ctx.world.iter().map(|e| e.entity()).collect();
            list.retain(|e| is_alive(ctx, *e));
            list.sort_by_key(|e| e.id());
            list.into_iter().map(PyEntity::new).collect()
        })
    }

    /// Nombre de la escena.
    #[getter]
    fn name(&self) -> String {
        shared(|s| s.scene.name.clone())
    }

    /// Ruta del archivo de la escena (o `None`).
    #[getter]
    fn path(&self) -> Option<String> {
        shared(|s| s.scene.path.clone())
    }

    /// Datos libres de la escena (`"propiedades"` en el JSON).
    #[getter]
    fn properties<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let props = shared(|s| s.scene.properties.clone());
        from_json(py, &Value::Object(props))
    }

    /// Rectángulo del mapa de tiles: `(min, max)` o `None`.
    #[getter]
    fn bounds(&self) -> Option<(PyVec2, PyVec2)> {
        shared(|s| s.scene.bounds.map(rect_tuple))
    }

    /// Lanza un rayo y devuelve `(entidad, punto)` de lo primero sólido que toca, o `None`.
    #[pyo3(signature = (origin, direction, distance = 10000.0))]
    fn raycast(
        &self,
        origin: V2,
        direction: V2,
        distance: f64,
    ) -> PyResult<Option<(PyEntity, PyVec2)>> {
        with_ctx(|ctx| {
            ctx.physics
                .raycast(origin.vec(), direction.vec(), distance as f32)
                .map(|(e, p)| (PyEntity::new(e), PyVec2::from_vec(p)))
        })
    }

    /// Gravedad del mundo (unidades por segundo²).
    #[getter]
    fn gravity(&self) -> PyResult<PyVec2> {
        with_ctx(|ctx| PyVec2::from_vec(ctx.physics.gravity))
    }

    #[setter]
    fn set_gravity(&self, value: V2) -> PyResult<()> {
        with_ctx(|ctx| ctx.physics.gravity = value.vec())
    }

    /// Color de fondo.
    #[getter]
    fn background(&self) -> PyResult<String> {
        with_ctx(|ctx| to_hex(ctx.clear_color))
    }

    #[setter]
    fn set_background(&self, color: PyColor) -> PyResult<()> {
        with_ctx(|ctx| ctx.clear_color = color.0)
    }
}

// --- Time ------------------------------------------------------------------------------

/// Reloj del juego.
#[pyclass(frozen, name = "_Time", module = "motor")]
pub struct TimeApi;

#[pymethods]
impl TimeApi {
    /// Segundos que duró el último cuadro.
    #[getter]
    fn delta(&self) -> PyResult<f64> {
        with_ctx(|ctx| f64::from(ctx.time.delta_secs()))
    }

    /// Segundos de cada paso fijo (`on_fixed_update`).
    #[getter]
    fn fixed_delta(&self) -> PyResult<f64> {
        with_ctx(|ctx| f64::from(ctx.time.fixed_delta_secs()))
    }

    /// Segundos desde que empezó el juego.
    #[getter]
    fn elapsed(&self) -> PyResult<f64> {
        with_ctx(|ctx| ctx.time.elapsed_secs())
    }

    /// Número de cuadro.
    #[getter]
    fn frame(&self) -> PyResult<u64> {
        with_ctx(|ctx| ctx.time.frame_count())
    }

    /// Cuadros por segundo.
    #[getter]
    fn fps(&self) -> PyResult<f64> {
        with_ctx(|ctx| f64::from(ctx.fps()))
    }
}

// --- Audio -----------------------------------------------------------------------------

/// Sonido y música.
#[pyclass(frozen, name = "_Audio", module = "motor")]
pub struct AudioApi;

fn load_sound(ctx: &mut Context, path: &str) -> PyResult<motor_audio::SoundId> {
    ctx.sound(path)
        .map_err(|e| PyRuntimeError::new_err(format!("no se pudo cargar el sonido {path}: {e}")))
}

#[pymethods]
impl AudioApi {
    /// Reproduce un sonido (WAV u OGG). `pitch` 2 = una octava más agudo.
    #[pyo3(signature = (path, volume = 1.0, pitch = 1.0))]
    fn play(&self, path: &str, volume: f64, pitch: f64) -> PyResult<()> {
        with_ctx(|ctx| {
            let id = load_sound(ctx, path)?;
            ctx.audio.play_with(id, volume as f32, pitch as f32);
            Ok(())
        })?
    }

    /// Música de fondo en bucle (sustituye a la anterior).
    #[pyo3(signature = (path, volume = 0.6))]
    fn play_music(&self, path: &str, volume: f64) -> PyResult<()> {
        with_ctx(|ctx| {
            let id = load_sound(ctx, path)?;
            ctx.audio.play_music(id, volume as f32);
            Ok(())
        })?
    }

    /// Para la música.
    fn stop_music(&self) -> PyResult<()> {
        with_ctx(|ctx| ctx.audio.stop_music())
    }

    /// Volumen general (0..1).
    #[getter]
    fn volume(&self) -> PyResult<f64> {
        with_ctx(|ctx| f64::from(ctx.audio.volume()))
    }

    #[setter]
    fn set_volume(&self, volume: f64) -> PyResult<()> {
        with_ctx(|ctx| ctx.audio.set_volume(volume.clamp(0.0, 1.0) as f32))
    }
}

// --- Game ------------------------------------------------------------------------------

/// La ventana y el juego en sí.
#[pyclass(frozen, name = "_Game", module = "motor")]
pub struct GameApi;

#[pymethods]
impl GameApi {
    /// Cierra el juego.
    fn quit(&self) -> PyResult<()> {
        with_ctx(Context::exit)
    }

    /// Título de la ventana.
    #[getter]
    fn title(&self) -> PyResult<String> {
        with_ctx(|ctx| ctx.title().to_owned())
    }

    #[setter]
    fn set_title(&self, title: String) -> PyResult<()> {
        with_ctx(|ctx| ctx.set_title(title))
    }

    /// Pausa: la física, las animaciones y `on_fixed_update` se detienen;
    /// `on_update` sigue (para poder quitar la pausa).
    #[getter]
    fn paused(&self) -> bool {
        shared(|s| s.user_paused)
    }

    #[setter]
    fn set_paused(&self, paused: bool) {
        shared(|s| s.user_paused = paused);
    }

    /// Tamaño de la ventana en píxeles: `(ancho, alto)`.
    #[getter]
    fn window_size(&self) -> PyResult<(u32, u32)> {
        with_ctx(|ctx| ctx.window_size())
    }

    /// Guarda una captura del próximo cuadro en un PNG.
    fn screenshot(&self, path: &str) -> PyResult<()> {
        let full = shared(|s| s.root.join(path));
        with_ctx(|ctx| ctx.screenshot(full))
    }
}
