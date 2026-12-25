//! El anfitrión de los scripts: crea las instancias de Python, les entrega
//! los eventos (`on_start`, `on_update`, `on_collision`...), destruye
//! entidades, cambia de escena y recarga el código al guardarlo.
//!
//! [`PythonGame`] implementa [`Game`]: el runtime lo trata como cualquier
//! otro juego escrito en Rust.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::CString;
use std::path::Path;
use std::sync::Arc;

use motor_core::Color;
use motor_core::math::{Vec2, vec2};
use motor_core::profile;
use motor_render::{Anchor, Space, Text};
use motor_runtime::{Context, Game, KeyCode};
use motor_scene::{Entity, GlobalTransform, Physics, Transform};
use pyo3::exceptions::{PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PyModule, PyString};
use serde_json::Value;

use crate::api::from_json;
use crate::entity::{PyEntity, is_alive};
use crate::project::Project;
use crate::state::{
    Contacts, Doomed, SceneInfo, ScriptInstance, ScriptSpec, enter, hooks, reset_shared, shared,
    with_ctx,
};

/// Código Python del módulo `motor` (la clase `Script` y utilidades).
pub const MOTOR_PY: &str = include_str!("motor.py");

thread_local! {
    /// ¿Estamos dentro de un paso fijo? (Lo usa `Entity.position`.)
    pub(crate) static IN_FIXED: Cell<bool> = const { Cell::new(false) };
    /// Campos dados desde Python (`Scene.spawn(..., campo=valor)`) para el
    /// script de un prefab que aún no se ha creado.
    static PENDING_FIELDS: RefCell<HashMap<Entity, Py<PyDict>>> = RefCell::new(HashMap::new());
}

/// Guarda campos para el script (aún sin crear) de `entity`.
pub(crate) fn set_pending_fields(entity: Entity, fields: Py<PyDict>) {
    PENDING_FIELDS.with_borrow_mut(|m| m.insert(entity, fields));
}

// --- Intérprete -----------------------------------------------------------------------

/// Arranca Python (una vez por proceso) y registra los módulos `_motor` y `motor`.
pub fn init_python() -> PyResult<()> {
    Python::initialize();
    Python::attach(|py| {
        let sys = py.import("sys")?;
        let modules = sys.getattr("modules")?;
        if modules.contains("motor")? {
            return Ok(());
        }
        sys.setattr("dont_write_bytecode", true)?;
        // Que cada `print()` salga en el momento (aunque la salida no sea una
        // terminal) y que los acentos no rompan la consola de Windows.
        for stream in ["stdout", "stderr"] {
            let s = sys.getattr(stream)?;
            if !s.is_none() && s.hasattr("reconfigure")? {
                let kwargs = PyDict::new(py);
                kwargs.set_item("line_buffering", true)?;
                kwargs.set_item("errors", "replace")?;
                s.call_method("reconfigure", (), Some(&kwargs))?;
            }
        }
        let native = PyModule::new(py, "_motor")?;
        crate::module::init(&native)?;
        modules.set_item("_motor", native)?;
        let code = CString::new(MOTOR_PY).map_err(|e| PyValueError::new_err(e.to_string()))?;
        PyModule::from_code(py, &code, c"<motor>", c"motor")?;
        Ok(())
    })
}

/// Indica a Python la carpeta del proyecto (para `import` y los errores).
fn set_project_root(py: Python<'_>, root: &Path) -> PyResult<()> {
    motor(py)?.call_method1("_set_root", (root.to_string_lossy().into_owned(),))?;
    Ok(())
}

fn motor(py: Python<'_>) -> PyResult<Bound<'_, PyModule>> {
    py.import("motor")
}

// --- Scripts --------------------------------------------------------------------------

fn hooks_of(py: Python<'_>, cls: &Bound<'_, PyAny>) -> PyResult<u32> {
    motor(py)?.call_method1("_hooks", (cls,))?.extract()
}

/// Nombre de una clase de Python (para el profiler).
fn class_name(cls: &Bound<'_, PyAny>) -> Arc<str> {
    cls.getattr("__name__")
        .and_then(|n| n.extract::<String>())
        .map_or_else(|_| Arc::from("Script"), Arc::from)
}

/// Crea la instancia de un script para `entity` y llama a su `on_start`.
pub(crate) fn attach_script(
    py: Python<'_>,
    entity: Entity,
    script: &Bound<'_, PyAny>,
    fields: Option<&Bound<'_, PyDict>>,
) -> PyResult<Py<PyAny>> {
    let m = motor(py)?;
    let cls = if script.is_instance_of::<PyString>() {
        m.call_method1("_resolve", (script,))?
    } else {
        script.clone()
    };
    let fields = match fields {
        Some(f) => f.clone(),
        None => PyDict::new(py),
    };
    let obj = m.call_method1("_create", (&cls, PyEntity::new(entity), fields))?;
    let hooks = hooks_of(py, &cls)?;
    let class_name = class_name(&cls);
    let obj_ref = obj.clone().unbind();
    with_ctx(|ctx| {
        if !is_alive(ctx, entity) {
            return Err(PyRuntimeError::new_err("la entidad ya no existe"));
        }
        if ctx.world.satisfies::<&ScriptInstance>(entity) {
            return Err(PyRuntimeError::new_err(
                "la entidad ya tiene un script (solo se permite uno por entidad)",
            ));
        }
        let _ = ctx.world.insert_one(
            entity,
            ScriptInstance {
                obj: obj_ref,
                hooks,
                started: false,
                class_name,
            },
        );
        Ok(())
    })??;
    start_script(py, entity)?;
    Ok(obj.unbind())
}

/// Llama a `on_start` si aún no se llamó.
fn start_script(py: Python<'_>, entity: Entity) -> PyResult<()> {
    let target = with_ctx(|ctx| {
        let mut s = ctx.world.get::<&mut ScriptInstance>(entity).ok()?;
        if s.started {
            return None;
        }
        s.started = true;
        (s.hooks & hooks::START != 0).then(|| s.obj.clone_ref(py))
    })?;
    if let Some(obj) = target {
        obj.call_method0(py, "on_start")?;
    }
    Ok(())
}

/// Crea los scripts indicados en JSON que aún no existen y llama a sus `on_start`.
pub(crate) fn instantiate_pending(py: Python<'_>) -> PyResult<()> {
    let pending: Vec<(Entity, ScriptSpec)> = with_ctx(|ctx| {
        let mut list: Vec<(Entity, ScriptSpec)> = ctx
            .world
            .query::<(Entity, &ScriptSpec)>()
            .without::<&ScriptInstance>()
            .iter()
            .map(|(e, s)| (e, s.clone()))
            .collect();
        list.sort_by_key(|(e, _)| e.id());
        list
    })?;
    if pending.is_empty() {
        return Ok(());
    }
    let _z = profile::zone("crear scripts");
    let m = motor(py)?;
    let mut created = Vec::new();
    for (entity, spec) in pending {
        let still_needed = with_ctx(|ctx| {
            is_alive(ctx, entity) && !ctx.world.satisfies::<&ScriptInstance>(entity)
        })?;
        if !still_needed {
            continue;
        }
        let cls = m.call_method1("_resolve", (&spec.class,))?;
        let fields = from_json(py, &Value::Object(spec.fields.clone()))?;
        if let Some(extra) = PENDING_FIELDS.with_borrow_mut(|m| m.remove(&entity)) {
            fields.call_method1("update", (extra,))?;
        }
        let obj = m.call_method1("_create", (&cls, PyEntity::new(entity), fields))?;
        let hooks = hooks_of(py, &cls)?;
        let class_name = class_name(&cls);
        let obj = obj.unbind();
        with_ctx(|ctx| {
            let _ = ctx.world.remove_one::<ScriptSpec>(entity);
            let _ = ctx.world.insert_one(
                entity,
                ScriptInstance {
                    obj,
                    hooks,
                    started: false,
                    class_name,
                },
            );
        })?;
        created.push(entity);
    }
    for entity in created {
        start_script(py, entity)?;
    }
    Ok(())
}

/// Un script vivo: su entidad, la instancia de Python y el nombre de su clase.
type LiveScript = (Entity, Py<PyAny>, Arc<str>);

/// Scripts vivos que tienen alguno de los `wanted` métodos, ordenados,
/// con el nombre de su clase.
fn scripts_with(py: Python<'_>, wanted: u32) -> PyResult<Vec<LiveScript>> {
    with_ctx(|ctx| {
        let mut list: Vec<LiveScript> = ctx
            .world
            .query::<(Entity, &ScriptInstance)>()
            .without::<&Doomed>()
            .iter()
            .filter(|(_, s)| s.hooks & wanted != 0 && s.started)
            .map(|(e, s)| (e, s.obj.clone_ref(py), s.class_name.clone()))
            .collect();
        list.sort_by_key(|(e, _, _)| e.id());
        list
    })
}

fn alive(entity: Entity) -> PyResult<bool> {
    with_ctx(|ctx| is_alive(ctx, entity))
}

/// Entrega los eventos de colisión que empezaron o terminaron.
fn collision_events(py: Python<'_>) -> PyResult<()> {
    let watchers = scripts_with(py, hooks::COLLISION | hooks::COLLISION_END)?;
    if watchers.is_empty() {
        return Ok(());
    }
    let _z = profile::zone("colisiones");
    let mut events: Vec<(Entity, Py<PyAny>, &'static str, Entity)> = Vec::new();
    with_ctx(|ctx| {
        for (entity, obj, _) in &watchers {
            let now: Vec<Entity> = ctx
                .physics
                .touching(*entity)
                .into_iter()
                .filter(|o| is_alive(ctx, *o))
                .collect();
            let before = ctx
                .world
                .get::<&Contacts>(*entity)
                .map(|c| c.0.clone())
                .unwrap_or_default();
            for o in now.iter().filter(|o| !before.contains(o)) {
                events.push((*entity, obj.clone_ref(py), "on_collision", *o));
            }
            for o in before.iter().filter(|o| !now.contains(o)) {
                events.push((*entity, obj.clone_ref(py), "on_collision_end", *o));
            }
            let _ = ctx.world.insert_one(*entity, Contacts(now));
        }
    })?;
    let hooks_of_entity = |entity: Entity| -> PyResult<u32> {
        with_ctx(|ctx| {
            ctx.world
                .get::<&ScriptInstance>(entity)
                .map_or(0, |s| s.hooks)
        })
    };
    for (entity, obj, method, other) in events {
        let wanted = if method == "on_collision" {
            hooks::COLLISION
        } else {
            hooks::COLLISION_END
        };
        if !alive(entity)? || hooks_of_entity(entity)? & wanted == 0 {
            continue;
        }
        obj.call_method1(py, method, (PyEntity::new(other),))?;
    }
    Ok(())
}

/// Destruye las entidades marcadas (y sus hijos), llamando a `on_destroy`.
fn flush_doomed(py: Python<'_>) -> PyResult<()> {
    let mut first_error = None;
    loop {
        let doomed = shared(|s| std::mem::take(&mut s.doomed));
        if doomed.is_empty() {
            break;
        }
        let _z = profile::zone("destruir");
        let (all, callbacks) = with_ctx(|ctx| {
            let mut all = Vec::new();
            for e in doomed {
                for d in motor_scene::descendants(&ctx.world, e) {
                    if !all.contains(&d) && ctx.world.contains(d) {
                        let _ = ctx.world.insert_one(d, Doomed);
                        all.push(d);
                    }
                }
            }
            let callbacks: Vec<Py<PyAny>> = all
                .iter()
                .filter_map(|e| {
                    let s = ctx.world.get::<&ScriptInstance>(*e).ok()?;
                    (s.started && s.hooks & hooks::DESTROY != 0).then(|| s.obj.clone_ref(py))
                })
                .collect();
            (all, callbacks)
        })?;
        for obj in callbacks {
            if let Err(e) = obj.call_method0(py, "on_destroy")
                && first_error.is_none()
            {
                first_error = Some(e);
            }
        }
        with_ctx(|ctx| {
            for e in all {
                let _ = ctx.world.despawn(e);
            }
        })?;
    }
    first_error.map_or(Ok(()), Err)
}

/// Paso fijo: colisiones, `on_fixed_update` y destrucciones.
fn fixed_phase(py: Python<'_>, dt: f32) -> PyResult<()> {
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            IN_FIXED.with(|f| f.set(false));
        }
    }
    IN_FIXED.with(|f| f.set(true));
    let _reset = Reset;

    instantiate_pending(py)?;
    collision_events(py)?;
    let scripts = scripts_with(py, hooks::FIXED_UPDATE)?;
    if !scripts.is_empty() {
        let _z = profile::zone("on_fixed_update");
        for (entity, obj, name) in scripts {
            if alive(entity)? {
                let _z = profile::zone_named(&name);
                obj.call_method1(py, "on_fixed_update", (dt,))?;
            }
        }
    }
    flush_doomed(py)
}

/// Cuadro: `on_update` y destrucciones.
fn update_phase(py: Python<'_>, dt: f32) -> PyResult<()> {
    instantiate_pending(py)?;
    let scripts = scripts_with(py, hooks::UPDATE)?;
    if !scripts.is_empty() {
        let _z = profile::zone("on_update");
        for (entity, obj, name) in scripts {
            if alive(entity)? {
                let _z = profile::zone_named(&name);
                obj.call_method1(py, "on_update", (dt,))?;
            }
        }
    }
    flush_doomed(py)
}

// --- Escenas -----------------------------------------------------------------------

/// Error al arrancar o al ejecutar el juego.
pub(crate) enum Failure {
    /// Excepción de Python (con su traza).
    Python(PyErr),
    /// Error al cargar una escena (JSON, prefab, imagen...).
    Scene(String),
}

impl From<PyErr> for Failure {
    fn from(e: PyErr) -> Self {
        Failure::Python(e)
    }
}

/// Borra el mundo y carga `path` (relativa a la carpeta del proyecto).
fn load_scene_now(py: Python<'_>, path: &str, background: Color) -> Result<(), Failure> {
    // Avisar a los scripts que se van.
    for (_, obj, _) in scripts_with(py, hooks::DESTROY)? {
        obj.call_method0(py, "on_destroy")?;
    }
    PENDING_FIELDS.with_borrow_mut(HashMap::clear);
    shared(|s| {
        s.follow = None;
        s.camera_bounds = None;
        s.doomed.clear();
        s.scene = SceneInfo {
            path: Some(path.to_owned()),
            ..SceneInfo::default()
        };
    });
    let loaded = with_ctx(|ctx| {
        ctx.clear_world();
        ctx.clear_color = background;
        ctx.load_scene(path)
    })?
    .map_err(|e| Failure::Scene(e.to_string()))?;

    let bounds = loaded.bounds;
    shared(|s| {
        s.camera_bounds = bounds;
        s.scene = SceneInfo {
            path: Some(path.to_owned()),
            name: loaded.name.clone(),
            properties: loaded.properties.clone(),
            bounds,
        };
    });
    with_ctx(|ctx| {
        if let Some(bg) = loaded.background {
            ctx.clear_color = bg;
        }
        ctx.camera.position = bounds.map_or(Vec2::ZERO, |b| b.center());
    })?;
    instantiate_pending(py)?;
    Ok(())
}

/// Lee el componente `script` del JSON: `"modulo.Clase"` o
/// `{ "clase": "modulo.Clase", "campo": valor, ... }`.
fn parse_script_component(value: &Value) -> Result<ScriptSpec, String> {
    match value {
        Value::String(class) => Ok(ScriptSpec {
            class: class.clone(),
            fields: serde_json::Map::new(),
        }),
        Value::Object(map) => {
            let mut fields = map.clone();
            let Some(Value::String(class)) = fields.remove("clase") else {
                return Err(
                    "falta \"clase\": escribe { \"clase\": \"modulo.Clase\", ... }".to_owned(),
                );
            };
            Ok(ScriptSpec { class, fields })
        }
        _ => Err("se esperaba \"modulo.Clase\" o { \"clase\": ..., campos... }".to_owned()),
    }
}

// --- PythonGame ----------------------------------------------------------------------

/// Un juego escrito en Python: carga la escena inicial del proyecto y
/// ejecuta los scripts de sus entidades.
pub struct PythonGame {
    project: Project,
    error: Option<String>,
    /// ¿Se cargó bien la última escena? Si no, al guardar se reintenta.
    scene_ok: bool,
    /// Posición "suave" de la cámara al seguir (antes de ajustarla a píxeles).
    camera_smooth: Option<Vec2>,
    background: Color,
    /// Última vez que se envió una fotografía `@motor-estado` al IDE.
    last_inspect: Option<std::time::Instant>,
}

impl PythonGame {
    /// Prepara el juego de un proyecto ya leído.
    pub fn new(project: Project) -> Self {
        let background = project
            .background
            .as_deref()
            .and_then(crate::color::parse_color_str)
            .unwrap_or(Color::srgb_u8(24, 24, 37));
        Self {
            project,
            error: None,
            scene_ok: false,
            camera_smooth: None,
            background,
            last_inspect: None,
        }
    }

    /// Último error mostrado (o `None` si todo va bien).
    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn root(&self) -> &Path {
        &self.project.root
    }

    /// Registra un fallo: lo muestra en pantalla y pausa el juego.
    fn fail(&mut self, ctx: &mut Context, failure: Failure) {
        let text = match failure {
            Failure::Scene(msg) => {
                self.scene_ok = false;
                format!("Error en la escena:\n{msg}")
            }
            Failure::Python(err) => Python::attach(|py| format_python_error(py, &err)),
        };
        log::error!("\n{text}");
        self.error = Some(text);
        ctx.paused = true;
    }

    /// Ejecuta `f` con Python y el contexto prestado; si falla, lo muestra.
    fn run(
        &mut self,
        ctx: &mut Context,
        f: impl FnOnce(Python<'_>) -> Result<(), Failure>,
    ) -> bool {
        let result = {
            let _watch = crate::watchdog::Watch::start();
            enter(ctx, || Python::attach(f))
        };
        match result {
            Ok(()) => true,
            Err(e) => {
                self.fail(ctx, e);
                false
            }
        }
    }

    fn load_scene(&mut self, ctx: &mut Context, path: &str) {
        let path = path.to_owned();
        let background = self.background;
        self.camera_smooth = None;
        self.error = None;
        self.scene_ok = true;
        if self.run(ctx, |py| load_scene_now(py, &path, background)) {
            log::info!("escena {path} lista");
        }
    }

    /// Recarga el código Python cambiado sin perder el estado de los scripts.
    pub(crate) fn reload_code(&mut self, ctx: &mut Context) {
        log::info!("recargando scripts...");
        let had_error = self.error.take().is_some();
        let ok = self.run(ctx, |py| {
            let m = motor(py)?;
            m.call_method0("_unload_user_modules")?;
            let scripts = scripts_with(py, u32::MAX)?;
            for (entity, obj, _) in scripts {
                let swapped: bool = m.call_method1("_swap_class", (&obj,))?.extract()?;
                if swapped {
                    let cls = obj.bind(py).get_type();
                    let hooks = hooks_of(py, cls.as_any())?;
                    let name = class_name(cls.as_any());
                    with_ctx(|ctx| {
                        if let Ok(mut s) = ctx.world.get::<&mut ScriptInstance>(entity) {
                            s.hooks = hooks;
                            s.class_name = name;
                        }
                    })?;
                }
            }
            Ok(())
        });
        if ok {
            log::info!("scripts recargados");
            if had_error && !self.scene_ok {
                self.reload_scene(ctx);
            }
        }
    }

    fn reload_scene(&mut self, ctx: &mut Context) {
        let path = shared(|s| s.scene.path.clone()).unwrap_or_else(|| self.project.scene.clone());
        self.load_scene(ctx, &path);
    }

    /// Cambios en disco: código → recargar clases; escena o prefabs → recargar escena.
    fn hot_reload(&mut self, ctx: &mut Context) {
        let changed = ctx.changed_assets().to_vec();
        if changed.is_empty() {
            return;
        }
        if changed.iter().any(|p| p.ends_with(".py")) {
            self.reload_code(ctx);
        }
        let scene = shared(|s| s.scene.path.clone()).map(|p| p.replace('\\', "/"));
        let scene_changed = changed.iter().any(|p| {
            p.ends_with(".json") && (Some(p) == scene.as_ref() || p.starts_with("prefabs/"))
        });
        if scene_changed {
            log::info!("la escena cambió: recargando");
            self.reload_scene(ctx);
        }
    }

    fn follow_camera(&mut self, ctx: &mut Context) {
        let (follow, bounds) = shared(|s| (s.follow, s.camera_bounds));
        let dt = ctx.time.delta_secs();
        let mut pos = self.camera_smooth.unwrap_or(ctx.camera.position);
        // Si el juego movió la cámara a mano, partir de ahí.
        if self
            .camera_smooth
            .is_some_and(|s| (s - ctx.camera.position).length() > 2.0)
        {
            pos = ctx.camera.position;
        }
        if let Some(f) = follow {
            if is_alive(ctx, f.entity) {
                let target = ctx
                    .world
                    .get::<&GlobalTransform>(f.entity)
                    .map(|g| g.0.position)
                    .or_else(|_| ctx.world.get::<&Transform>(f.entity).map(|t| t.position));
                if let Ok(target) = target {
                    pos = if f.speed <= 0.0 {
                        target
                    } else {
                        pos + (target - pos) * (1.0 - (-f.speed * dt).exp())
                    };
                }
            } else {
                shared(|s| s.follow = None);
            }
        } else if self.camera_smooth.is_none() {
            pos = ctx.camera.position;
        }
        if let Some(b) = bounds {
            let half = ctx.visible_world_size() * 0.5;
            let clamp_axis = |p: f32, min: f32, max: f32, h: f32| {
                if max - min <= 2.0 * h {
                    (min + max) * 0.5
                } else {
                    p.clamp(min + h, max - h)
                }
            };
            pos = vec2(
                clamp_axis(pos.x, b.min.x, b.max.x, half.x),
                clamp_axis(pos.y, b.min.y, b.max.y, half.y),
            );
        }
        self.camera_smooth = Some(pos);
        ctx.camera.position = if self.project.pixel_art {
            let ppu = ctx
                .camera
                .pixels_per_unit(ctx.window_size())
                .max(f32::EPSILON);
            (pos * ppu).round() / ppu
        } else {
            pos
        };
    }

    fn draw_error(&self, ctx: &mut Context) {
        let Some(error) = &self.error else {
            return;
        };
        let (w, h) = ctx.window_size();
        let (w, h) = (w as f32, h as f32);
        let scale = (h / 720.0).clamp(0.75, 2.5);
        let (space, layer) = (ctx.draw.space(), ctx.draw.layer());
        ctx.draw.set_space(Space::Screen);
        ctx.draw.set_layer(i32::MAX - 10);
        ctx.draw.rect(
            vec2(w * 0.5, h * 0.5),
            vec2(w, h),
            Color::srgb_u8(18, 12, 20).with_alpha(0.92),
        );
        let margin = 32.0 * scale;
        ctx.draw.text(
            Text::new("El juego se detuvo por un error")
                .at(vec2(margin, margin))
                .size(30.0 * scale)
                .color(Color::srgb_u8(255, 110, 110))
                .anchor(Anchor::TopLeft),
        );
        let max_chars = ((w - 2.0 * margin) / (9.5 * scale)).max(20.0) as usize;
        let body: Vec<String> = error
            .lines()
            .take(30)
            .map(|l| {
                if l.chars().count() > max_chars {
                    let cut: String = l.chars().take(max_chars.saturating_sub(1)).collect();
                    format!("{cut}…")
                } else {
                    l.to_owned()
                }
            })
            .collect();
        ctx.draw.text(
            Text::new(body.join("\n"))
                .at(vec2(margin, margin + 56.0 * scale))
                .size(19.0 * scale)
                .color(Color::srgb_u8(240, 236, 228))
                .anchor(Anchor::TopLeft),
        );
        ctx.draw.text(
            Text::new("Corrige el archivo y guárdalo para continuar  ·  F5: reiniciar la escena")
                .at(vec2(margin, h - margin))
                .size(18.0 * scale)
                .color(Color::srgb_u8(150, 200, 255))
                .anchor(Anchor::BottomLeft),
        );
        ctx.draw.set_space(space);
        ctx.draw.set_layer(layer);
    }
}

/// Convierte una excepción en un texto amable (solo con los archivos del alumno).
fn format_python_error(py: Python<'_>, err: &PyErr) -> String {
    let formatted = motor(py).and_then(|m| {
        m.call_method1("_format_error", (err.value(py),))?
            .extract::<String>()
    });
    formatted.unwrap_or_else(|_| err.to_string())
}

impl Game for PythonGame {
    fn start(&mut self, ctx: &mut Context) {
        let root = self.root().to_path_buf();
        reset_shared(root.clone());
        ctx.physics = Physics::new(
            Vec2::from(self.project.gravity),
            self.project.physics_unit.max(1.0),
        );
        if self.project.pixel_art {
            ctx.assets.default_filter = motor_render::TextureFilter::Nearest;
        }
        ctx.clear_color = self.background;
        ctx.components.register_with("script", |v, b, _| {
            b.add(parse_script_component(v)?);
            Ok(())
        });
        if let Err(e) = init_python() {
            self.fail(ctx, Failure::Python(e));
            return;
        }
        let limit = self.project.time_limit();
        let modules = self
            .project
            .classroom
            .as_ref()
            .and_then(|c| c.modules.clone());
        let ok = Python::attach(|py| {
            set_project_root(py, &root)?;
            crate::watchdog::configure(py, limit)?;
            motor(py)?.call_method1("_set_allowed_modules", (modules,))?;
            Ok::<(), PyErr>(())
        });
        if let Err(e) = ok {
            self.fail(ctx, Failure::Python(e));
            return;
        }
        let scene = self.project.scene.clone();
        self.load_scene(ctx, &scene);
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        if self.error.is_some() {
            return;
        }
        // (En la pausa del IDE el bucle solo llama aquí al dar un paso.)
        let dt = ctx.time.fixed_delta_secs();
        self.run(ctx, |py| Ok(fixed_phase(py, dt)?));
    }

    fn update(&mut self, ctx: &mut Context) {
        self.hot_reload(ctx);
        if ctx.input.key_pressed(KeyCode::F5) {
            log::info!("F5: reiniciando la escena");
            self.reload_scene(ctx);
        }
        // En la pausa del IDE los scripts también se detienen (salvo al dar un paso).
        let frozen = ctx.debug_paused && !ctx.debug_step;
        if self.error.is_none() && !frozen {
            let dt = if ctx.debug_step {
                ctx.time.fixed_delta_secs()
            } else {
                ctx.time.delta_secs()
            };
            self.run(ctx, |py| Ok(update_phase(py, dt)?));
        }
        if let Some(path) = shared(|s| s.pending_scene.take()) {
            self.load_scene(ctx, &path);
        }
        self.follow_camera(ctx);
        ctx.paused = self.error.is_some() || shared(|s| s.user_paused);
        self.emit_inspect(ctx);
    }

    fn render(&mut self, ctx: &mut Context, _alpha: f32) {
        self.draw_error(ctx);
    }
}

impl PythonGame {
    fn emit_inspect(&mut self, ctx: &Context) {
        if !ctx.inspect_stream {
            self.last_inspect = None;
            return;
        }
        let due = ctx.debug_step
            || self
                .last_inspect
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(250));
        if !due {
            return;
        }
        self.last_inspect = Some(std::time::Instant::now());
        let list: Vec<Value> = crate::inspect::entities(ctx)
            .into_iter()
            .map(|e| {
                serde_json::json!({
                    "id": e.id,
                    "nombre": e.name,
                    "etiquetas": e.tags,
                    "posicion": e.position,
                    "rotacion": e.rotation,
                    "script": e.script,
                    "campos": e.fields,
                })
            })
            .collect();
        if let Ok(json) = serde_json::to_string(&list) {
            use std::io::Write;
            let mut out = std::io::stdout().lock();
            let _ = out
                .write_all(format!("@motor-estado {json}\n").as_bytes())
                .and_then(|()| out.flush());
        }
    }
}
