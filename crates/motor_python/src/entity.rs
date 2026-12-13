//! `Entity` de Python: un "mando a distancia" para una entidad del mundo.
//!
//! Solo guarda el identificador; cada propiedad lee o escribe el componente
//! correspondiente en el mundo en ese momento.

use motor_core::math::Vec2;
use motor_runtime::Context;
use motor_scene::{
    CharacterController, Entity, GlobalTransform, Name, Parent, PrevTransform, RigidBody,
    SpriteAnimator, SpriteRenderer, Tags, Transform,
};
use pyo3::exceptions::{PyAttributeError, PyRuntimeError};
use pyo3::prelude::*;
use pyo3::types::PyDict;

use crate::color::{PyColor, to_hex};
use crate::host;
use crate::state::{Doomed, ScriptInstance, shared, with_ctx};
use crate::vec2::{PyVec2, V2};

/// Entidad del juego vista desde Python.
#[pyclass(frozen, eq, hash, from_py_object, name = "Entity", module = "motor")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PyEntity {
    bits: u64,
}

impl PyEntity {
    pub(crate) fn new(entity: Entity) -> Self {
        Self {
            bits: entity.to_bits().get(),
        }
    }

    pub(crate) fn entity(&self) -> Option<Entity> {
        Entity::from_bits(self.bits)
    }
}

/// ¿Existe y no está marcada para destruir?
pub(crate) fn is_alive(ctx: &Context, entity: Entity) -> bool {
    ctx.world.contains(entity) && !ctx.world.satisfies::<&Doomed>(entity)
}

fn dead_error() -> PyErr {
    PyRuntimeError::new_err(
        "esta entidad ya no existe (se destruyó). Comprueba `entidad.alive` antes de usarla",
    )
}

fn missing(what: &str, component: &str) -> PyErr {
    PyAttributeError::new_err(format!(
        "la entidad no tiene {what}: añádele el componente '{component}' en la escena o el prefab"
    ))
}

/// Fase del cuadro: ¿estamos en un paso fijo?
pub(crate) fn in_fixed_phase() -> bool {
    host::IN_FIXED.with(std::cell::Cell::get)
}

impl PyEntity {
    /// Ejecuta `f` con el contexto y la entidad (que debe existir).
    fn with<R>(&self, f: impl FnOnce(&mut Context, Entity) -> PyResult<R>) -> PyResult<R> {
        with_ctx(|ctx| {
            let entity = self.entity().ok_or_else(dead_error)?;
            if !ctx.world.contains(entity) {
                return Err(dead_error());
            }
            f(ctx, entity)
        })?
    }

    fn transform(&self) -> PyResult<Transform> {
        self.with(|ctx, e| {
            ctx.world
                .get::<&Transform>(e)
                .map(|t| *t)
                .map_err(|_| missing("posición", "Transform"))
        })
    }

    /// Cambia el `Transform`. Fuera de los pasos fijos, desplaza también la
    /// posición anterior para que el dibujo no "salte" al interpolar.
    fn edit_transform(&self, f: impl FnOnce(&mut Transform)) -> PyResult<()> {
        let fixed = in_fixed_phase();
        self.with(|ctx, e| {
            let Ok((t, prev)) = ctx
                .world
                .query_one_mut::<(&mut Transform, Option<&mut PrevTransform>)>(e)
            else {
                return Err(missing("posición", "Transform"));
            };
            let before = *t;
            f(t);
            if !fixed && let Some(prev) = prev {
                prev.0.position += t.position - before.position;
                prev.0.rotation += t.rotation - before.rotation;
                prev.0.scale += t.scale - before.scale;
            }
            Ok(())
        })
    }

    fn sprite<R>(&self, f: impl FnOnce(&mut SpriteRenderer) -> R) -> PyResult<R> {
        self.with(|ctx, e| {
            let mut sprite = ctx
                .world
                .get::<&mut SpriteRenderer>(e)
                .map_err(|_| missing("sprite", "sprite"))?;
            Ok(f(&mut sprite))
        })
    }
}

#[pymethods]
impl PyEntity {
    /// ¿Sigue existiendo la entidad?
    #[getter]
    fn alive(&self) -> PyResult<bool> {
        with_ctx(|ctx| self.entity().is_some_and(|e| is_alive(ctx, e)))
    }

    /// Número que identifica a la entidad.
    #[getter]
    fn id(&self) -> u64 {
        self.bits
    }

    /// Nombre (o `None`).
    #[getter]
    fn name(&self) -> PyResult<Option<String>> {
        self.with(|ctx, e| Ok(ctx.world.get::<&Name>(e).ok().map(|n| n.0.clone())))
    }

    #[setter]
    fn set_name(&self, name: Option<String>) -> PyResult<()> {
        self.with(|ctx, e| {
            match name {
                Some(n) => {
                    let _ = ctx.world.insert_one(e, Name(n));
                }
                None => {
                    let _ = ctx.world.remove_one::<Name>(e);
                }
            }
            Ok(())
        })
    }

    // --- Transformación ------------------------------------------------------

    /// Posición (relativa al padre si tiene).
    #[getter]
    fn position(&self) -> PyResult<PyVec2> {
        Ok(PyVec2::from_vec(self.transform()?.position))
    }

    #[setter]
    fn set_position(&self, value: V2) -> PyResult<()> {
        self.edit_transform(|t| t.position = value.vec())
    }

    /// Rotación en grados (antihoraria).
    #[getter]
    fn rotation(&self) -> PyResult<f64> {
        Ok(f64::from(self.transform()?.rotation.to_degrees()))
    }

    #[setter]
    fn set_rotation(&self, degrees: f64) -> PyResult<()> {
        self.edit_transform(|t| t.rotation = (degrees as f32).to_radians())
    }

    /// Escala (1, 1 = tamaño normal).
    #[getter]
    fn scale(&self) -> PyResult<PyVec2> {
        Ok(PyVec2::from_vec(self.transform()?.scale))
    }

    #[setter]
    fn set_scale(&self, value: &Bound<'_, PyAny>) -> PyResult<()> {
        let scale = match value.extract::<f64>() {
            Ok(s) => Vec2::splat(s as f32),
            Err(_) => value.extract::<V2>()?.vec(),
        };
        self.edit_transform(|t| t.scale = scale)
    }

    /// Posición en el mundo (teniendo en cuenta a los padres).
    #[getter]
    fn world_position(&self) -> PyResult<PyVec2> {
        self.with(|ctx, e| {
            let p = match ctx.world.get::<&GlobalTransform>(e) {
                Ok(g) => g.0.position,
                Err(_) => ctx
                    .world
                    .get::<&Transform>(e)
                    .map(|t| t.position)
                    .unwrap_or_default(),
            };
            Ok(PyVec2::from_vec(p))
        })
    }

    // --- Física ----------------------------------------------------------------

    /// Velocidad (unidades por segundo) de un personaje o cuerpo dinámico.
    #[getter]
    fn velocity(&self) -> PyResult<PyVec2> {
        self.with(|ctx, e| {
            if let Ok(c) = ctx.world.get::<&CharacterController>(e) {
                return Ok(PyVec2::from_vec(c.velocity));
            }
            if let Some(v) = ctx.physics.velocity(e) {
                return Ok(PyVec2::from_vec(v));
            }
            if let Ok(b) = ctx.world.get::<&RigidBody>(e) {
                return Ok(PyVec2::from_vec(b.velocity));
            }
            Err(missing("velocidad", "personaje' o 'cuerpo"))
        })
    }

    #[setter]
    fn set_velocity(&self, value: V2) -> PyResult<()> {
        let v = value.vec();
        self.with(|ctx, e| {
            if let Ok(mut c) = ctx.world.get::<&mut CharacterController>(e) {
                c.velocity = v;
                return Ok(());
            }
            let Ok(mut body) = ctx.world.get::<&mut RigidBody>(e) else {
                return Err(missing("velocidad", "personaje' o 'cuerpo"));
            };
            body.velocity = v;
            drop(body);
            ctx.physics.set_velocity(e, v);
            Ok(())
        })
    }

    /// Empuja un cuerpo dinámico (cambio de velocidad × masa).
    fn apply_impulse(&self, impulse: V2) -> PyResult<()> {
        self.with(|ctx, e| {
            ctx.physics.apply_impulse(e, impulse.vec());
            Ok(())
        })
    }

    /// ¿El personaje está apoyado en el suelo?
    #[getter]
    fn grounded(&self) -> PyResult<bool> {
        self.character(|c| c.grounded)
    }

    /// ¿El personaje chocó con una pared en el último paso?
    #[getter]
    fn on_wall(&self) -> PyResult<bool> {
        self.character(|c| c.hit_wall)
    }

    /// ¿El personaje chocó con el techo en el último paso?
    #[getter]
    fn on_ceiling(&self) -> PyResult<bool> {
        self.character(|c| c.hit_ceiling)
    }

    /// Entidades que la tocan ahora mismo (sensores y choques).
    fn touching(&self) -> PyResult<Vec<PyEntity>> {
        self.with(|ctx, e| {
            let list = ctx.physics.touching(e);
            Ok(list
                .into_iter()
                .filter(|o| is_alive(ctx, *o))
                .map(PyEntity::new)
                .collect())
        })
    }

    // --- Etiquetas -------------------------------------------------------------

    /// Lista de etiquetas.
    #[getter]
    fn tags(&self) -> PyResult<Vec<String>> {
        self.with(|ctx, e| {
            Ok(ctx
                .world
                .get::<&Tags>(e)
                .map(|t| t.0.clone())
                .unwrap_or_default())
        })
    }

    /// ¿Tiene esta etiqueta?
    fn has_tag(&self, tag: &str) -> PyResult<bool> {
        self.with(|ctx, e| Ok(ctx.world.get::<&Tags>(e).is_ok_and(|t| t.has(tag))))
    }

    /// Añade una etiqueta.
    fn add_tag(&self, tag: String) -> PyResult<()> {
        self.with(|ctx, e| {
            if let Ok(mut tags) = ctx.world.get::<&mut Tags>(e) {
                if !tags.has(&tag) {
                    tags.0.push(tag);
                }
                return Ok(());
            }
            let _ = ctx.world.insert_one(e, Tags(vec![tag]));
            Ok(())
        })
    }

    /// Quita una etiqueta.
    fn remove_tag(&self, tag: &str) -> PyResult<()> {
        self.with(|ctx, e| {
            if let Ok(mut tags) = ctx.world.get::<&mut Tags>(e) {
                tags.0.retain(|t| t != tag);
            }
            Ok(())
        })
    }

    // --- Sprite ------------------------------------------------------------------

    /// Tinte del sprite, como `"#rrggbb"`.
    #[getter]
    fn color(&self) -> PyResult<String> {
        self.sprite(|s| to_hex(s.color))
    }

    #[setter]
    fn set_color(&self, color: PyColor) -> PyResult<()> {
        self.sprite(|s| s.color = color.0)
    }

    /// ¿Se dibuja el sprite?
    #[getter]
    fn visible(&self) -> PyResult<bool> {
        self.sprite(|s| s.visible)
    }

    #[setter]
    fn set_visible(&self, visible: bool) -> PyResult<()> {
        self.sprite(|s| s.visible = visible)
    }

    /// Espejo horizontal del sprite.
    #[getter]
    fn flip_x(&self) -> PyResult<bool> {
        self.sprite(|s| s.flip_x)
    }

    #[setter]
    fn set_flip_x(&self, flip: bool) -> PyResult<()> {
        self.sprite(|s| s.flip_x = flip)
    }

    /// Espejo vertical del sprite.
    #[getter]
    fn flip_y(&self) -> PyResult<bool> {
        self.sprite(|s| s.flip_y)
    }

    #[setter]
    fn set_flip_y(&self, flip: bool) -> PyResult<()> {
        self.sprite(|s| s.flip_y = flip)
    }

    /// Capa de dibujo del sprite (más alta = delante).
    #[getter]
    fn layer(&self) -> PyResult<i32> {
        self.sprite(|s| s.layer)
    }

    #[setter]
    fn set_layer(&self, layer: i32) -> PyResult<()> {
        self.sprite(|s| s.layer = layer)
    }

    /// Tamaño del sprite en el mundo.
    #[getter]
    fn size(&self) -> PyResult<PyVec2> {
        self.sprite(|s| PyVec2::from_vec(s.size))
    }

    #[setter]
    fn set_size(&self, size: V2) -> PyResult<()> {
        self.sprite(|s| s.size = size.vec())
    }

    /// Cuadro de la hoja de sprites que se muestra.
    #[getter]
    fn frame(&self) -> PyResult<u32> {
        self.sprite(|s| s.frame)
    }

    #[setter]
    fn set_frame(&self, frame: u32) -> PyResult<()> {
        self.sprite(|s| s.frame = frame)
    }

    // --- Animación -----------------------------------------------------------------

    /// Reproduce una animación del animador (si no es la que ya suena).
    fn play(&self, animation: &str) -> PyResult<()> {
        self.with(|ctx, e| {
            let mut anim = ctx
                .world
                .get::<&mut SpriteAnimator>(e)
                .map_err(|_| missing("animador", "animador"))?;
            if !anim.animations.contains_key(animation) {
                let mut names: Vec<&str> = anim.animations.keys().map(String::as_str).collect();
                names.sort_unstable();
                return Err(PyAttributeError::new_err(format!(
                    "no hay ninguna animación '{animation}' (hay: {})",
                    names.join(", ")
                )));
            }
            anim.play(animation);
            Ok(())
        })
    }

    /// Nombre de la animación actual.
    #[getter]
    fn animation(&self) -> PyResult<String> {
        self.with(|ctx, e| {
            ctx.world
                .get::<&SpriteAnimator>(e)
                .map(|a| a.current.clone())
                .map_err(|_| missing("animador", "animador"))
        })
    }

    /// ¿Terminó la animación actual? (Siempre `False` si es en bucle.)
    #[getter]
    fn animation_finished(&self) -> PyResult<bool> {
        self.with(|ctx, e| {
            ctx.world
                .get::<&SpriteAnimator>(e)
                .map(|a| a.finished())
                .map_err(|_| missing("animador", "animador"))
        })
    }

    // --- Jerarquía y scripts ----------------------------------------------------------

    /// Entidad padre (o `None`).
    #[getter]
    fn parent(&self) -> PyResult<Option<PyEntity>> {
        self.with(|ctx, e| Ok(ctx.world.get::<&Parent>(e).ok().map(|p| PyEntity::new(p.0))))
    }

    /// Hijos directos.
    #[getter]
    fn children(&self) -> PyResult<Vec<PyEntity>> {
        self.with(|ctx, e| {
            Ok(motor_scene::children(&ctx.world, e)
                .into_iter()
                .filter(|c| is_alive(ctx, *c))
                .map(PyEntity::new)
                .collect())
        })
    }

    /// Script de la entidad (o `None`).
    #[getter]
    fn script(&self, py: Python<'_>) -> PyResult<Option<Py<PyAny>>> {
        self.with(|ctx, e| {
            Ok(ctx
                .world
                .get::<&ScriptInstance>(e)
                .ok()
                .map(|s| s.obj.clone_ref(py)))
        })
    }

    /// Añade un script (una clase que hereda de `Script`) con valores iniciales.
    #[pyo3(signature = (script, **fields))]
    fn add_script(
        &self,
        py: Python<'_>,
        script: &Bound<'_, PyAny>,
        fields: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Py<PyAny>> {
        let entity = self.entity().ok_or_else(dead_error)?;
        host::attach_script(py, entity, script, fields)
    }

    /// Destruye la entidad (y sus hijos) al terminar la fase actual del cuadro.
    fn destroy(&self) -> PyResult<()> {
        let Some(entity) = self.entity() else {
            return Ok(());
        };
        let newly = with_ctx(|ctx| {
            if !is_alive(ctx, entity) {
                return false;
            }
            let _ = ctx.world.insert_one(entity, Doomed);
            true
        })?;
        if newly {
            shared(|s| s.doomed.push(entity));
        }
        Ok(())
    }

    fn __repr__(&self) -> String {
        let label = with_ctx(|ctx| {
            let e = self.entity()?;
            if !ctx.world.contains(e) {
                return Some(format!("#{}, destruida", self.bits));
            }
            Some(match ctx.world.get::<&Name>(e) {
                Ok(n) => format!("'{}'", n.0),
                Err(_) => format!("#{}", self.bits),
            })
        })
        .ok()
        .flatten()
        .unwrap_or_else(|| format!("#{}", self.bits));
        format!("Entity({label})")
    }
}

impl PyEntity {
    fn character<R>(&self, f: impl FnOnce(&CharacterController) -> R) -> PyResult<R> {
        self.with(|ctx, e| {
            ctx.world
                .get::<&CharacterController>(e)
                .map(|c| f(&c))
                .map_err(|_| missing("controlador de personaje", "personaje"))
        })
    }
}
