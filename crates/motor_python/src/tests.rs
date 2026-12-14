//! Pruebas con Python de verdad: proyectos temporales que se ejecutan sin
//! ventana ([`Headless`]) cuadro a cuadro.

use std::path::PathBuf;
use std::sync::Mutex;

use motor_runtime::{Context, Headless, KeyCode};
use pyo3::prelude::*;

use crate::host::{PythonGame, init_python};
use crate::project::Project;

/// Python es global en el proceso: las pruebas se ejecutan de una en una.
static PYTHON: Mutex<()> = Mutex::new(());

const DT: f32 = 1.0 / 60.0;

struct TempProject {
    dir: PathBuf,
}

impl TempProject {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir()
            .join("motor_python_pruebas")
            .join(format!("{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (path, content) in files {
            let full = dir.join(path);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, content).unwrap();
        }
        Self { dir }
    }

    fn write(&self, path: &str, content: &str) {
        std::fs::write(self.dir.join(path), content).unwrap();
    }

    fn sim(&self) -> Headless<PythonGame> {
        let project = Project::load(&self.dir).unwrap();
        let ctx = Context::headless(&self.dir, 60);
        let mut sim = Headless::new(ctx, PythonGame::new(project));
        sim.start();
        sim
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn project_json(scene: &str) -> String {
    format!(r#"{{ "titulo": "Prueba", "escena": "{scene}", "gravedad": [0, 0] }}"#)
}

/// Evalúa una expresión de Python con el módulo `motor` importado.
fn eval<T: for<'a, 'py> FromPyObject<'a, 'py>>(code: &str) -> T {
    init_python().unwrap();
    Python::attach(|py| {
        let globals = pyo3::types::PyDict::new(py);
        py.run(c"from motor import *", Some(&globals), None)
            .unwrap();
        let code = std::ffi::CString::new(code).unwrap();
        match py.eval(&code, Some(&globals), None) {
            Ok(v) => v.extract::<T>().map_err(Into::into).unwrap(),
            Err(e) => panic!("{code:?}: {e}"),
        }
    })
}

fn position(sim: &mut Headless<PythonGame>, name: &str) -> (f32, f32) {
    let entity = sim
        .ctx
        .world
        .query::<(motor_scene::Entity, &motor_scene::Name)>()
        .iter()
        .find(|(_, n)| n.0 == name)
        .map(|(e, _)| e)
        .unwrap_or_else(|| panic!("no existe '{name}'"));
    let t = sim
        .ctx
        .world
        .get::<&motor_scene::Transform>(entity)
        .unwrap();
    (t.position.x, t.position.y)
}

fn assert_no_error(sim: &Headless<PythonGame>) {
    if let Some(e) = sim.game.error() {
        panic!("error inesperado:\n{e}");
    }
}

#[test]
fn vec2_se_comporta_como_un_vector() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    assert!(eval::<bool>("Vec2(1, 2) + (3, 4) == Vec2(4, 6)"));
    assert!(eval::<bool>("2 * Vec2(1, 2) - Vec2(1, 1) == (1, 3)"));
    assert!(eval::<bool>("Vec2(3, 4).length() == 5"));
    assert!(eval::<bool>("Vec2(10, 0).normalized() == Vec2.RIGHT"));
    assert!(eval::<bool>("abs(Vec2(0, 1).rotated(90).x + 1) < 1e-9"));
    assert_eq!(eval::<String>("repr(Vec2(1.5, 2))"), "Vec2(1.5, 2)");
    assert!(eval::<bool>("tuple(Vec2(1, 2)) == (1.0, 2.0)"));
    assert!(eval::<bool>(
        "len({Vec2(1, 2), Vec2(1, 2), Vec2(2, 1)}) == 2"
    ));
    assert!(eval::<bool>("Key.SPACE == 'SPACE' and Key.DIGIT_1 == '1'"));
    // Constructor flexible: vacío, copia de otro vector o tupla.
    assert!(eval::<bool>(
        "Vec2() == Vec2.ZERO and Vec2(Vec2(1, 2)) == Vec2(1, 2) and Vec2((3, 4)) == Vec2(3, 4)"
    ));
    init_python().unwrap();
    Python::attach(|py| {
        let globals = pyo3::types::PyDict::new(py);
        py.run(c"from motor import *", Some(&globals), None)
            .unwrap();
        let err = py.eval(c"Vec2(5)", Some(&globals), None).unwrap_err();
        assert!(err.to_string().contains("dos números"), "{err}");
        let err = py.eval(c"Vec2('a', 1)", Some(&globals), None).unwrap_err();
        assert!(err.to_string().contains("debe ser un número"), "{err}");
    });
}

#[test]
fn ciclo_de_vida_de_los_scripts_e_input() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    let p = TempProject::new(
        "ciclo",
        &[
            ("proyecto.json", &project_json("escenas/a.json")),
            (
                "escenas/a.json",
                r##"{ "entidades": [
                    { "nombre": "jugador", "posicion": [10, 0],
                      "componentes": {
                        "sprite": { "tamano": [8, 8], "color": "#00ff00" },
                        "script": { "clase": "ciclo_jugador.Jugador", "velocidad": 120 }
                      } }
                ] }"##,
            ),
            (
                "scripts/ciclo_jugador.py",
                r#"
from motor import Script, Input, Key, Scene

class Jugador(Script):
    velocidad = 60.0

    def on_start(self):
        self.iniciado = True
        self.cuadros = 0
        self.entity.color = "rojo"

    def on_update(self, dt):
        self.cuadros += 1
        if Input.key_down(Key.D):
            self.position += (self.velocidad * dt, 0)
"#,
            ),
        ],
    );
    let mut sim = p.sim();
    assert_no_error(&sim);
    sim.frames(10, DT);
    assert_eq!(position(&mut sim, "jugador"), (10.0, 0.0));

    sim.ctx.input.press_key(KeyCode::KeyD);
    sim.frames(60, DT);
    assert_no_error(&sim);
    let (x, _) = position(&mut sim, "jugador");
    assert!((x - 130.0).abs() < 0.5, "x = {x}");

    let (frames, speed, color): (u32, f64, String) = crate::state::enter(&mut sim.ctx, || {
        Python::attach(|py| {
            let e = py
                .import("motor")
                .unwrap()
                .getattr("Scene")
                .unwrap()
                .call_method1("find", ("jugador",))
                .unwrap();
            let s = e.getattr("script").unwrap();
            (
                s.getattr("cuadros").unwrap().extract().unwrap(),
                s.getattr("velocidad").unwrap().extract().unwrap(),
                e.getattr("color").unwrap().extract().unwrap(),
            )
        })
    });
    assert_eq!(frames, 70);
    assert_eq!(speed, 120.0, "el valor del JSON sustituye al de la clase");
    assert_eq!(color, "#e53935");
}

#[test]
fn colisiones_creacion_y_destruccion() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    let p = TempProject::new(
        "colisiones",
        &[
            ("proyecto.json", &project_json("escenas/a.json")),
            (
                "prefabs/moneda.json",
                r#"{ "componentes": {
                    "colisionador": { "forma": "circulo", "radio": 4, "sensor": true },
                    "etiquetas": ["moneda"]
                } }"#,
            ),
            (
                "escenas/a.json",
                r#"{ "entidades": [
                    { "nombre": "jugador", "componentes": {
                        "colisionador": { "forma": "caja", "tamano": [10, 10] },
                        "personaje": { "gravedad": 0 },
                        "script": "col_jugador"
                    } },
                    { "nombre": "juego", "componentes": { "script": "col_juego.Juego" } }
                ] }"#,
            ),
            (
                "scripts/col_jugador.py",
                r#"
from motor import Script, Scene

class Jugador(Script):
    def on_start(self):
        self.monedas = 0
        self.velocity = (60, 0)

    def on_collision(self, otra):
        if otra.has_tag("moneda"):
            self.monedas += 1
            otra.destroy()
"#,
            ),
            (
                "scripts/col_juego.py",
                r#"
from motor import Script, Scene

destruidas = []

class Moneda(Script):
    def on_destroy(self):
        destruidas.append(self.entity.id)

class Juego(Script):
    def on_start(self):
        for i in range(3):
            Scene.spawn("moneda", (20 + 20 * i, 0), script=Moneda)
        self.total = len(Scene.find_all("moneda"))
"#,
            ),
        ],
    );
    let mut sim = p.sim();
    assert_no_error(&sim);
    sim.frames(90, DT);
    assert_no_error(&sim);

    let (coins, total, left, destroyed): (u32, u32, usize, usize) =
        crate::state::enter(&mut sim.ctx, || {
            Python::attach(|py| {
                let m = py.import("motor").unwrap();
                let scene = m.getattr("Scene").unwrap();
                let jugador = scene.call_method1("find", ("jugador",)).unwrap();
                let juego = scene.call_method1("find", ("juego",)).unwrap();
                let left: Vec<Bound<'_, PyAny>> = scene
                    .call_method1("find_all", ("moneda",))
                    .unwrap()
                    .extract()
                    .unwrap();
                let destroyed = py
                    .import("col_juego")
                    .unwrap()
                    .getattr("destruidas")
                    .unwrap()
                    .len()
                    .unwrap();
                (
                    jugador
                        .getattr("script")
                        .unwrap()
                        .getattr("monedas")
                        .unwrap()
                        .extract()
                        .unwrap(),
                    juego
                        .getattr("script")
                        .unwrap()
                        .getattr("total")
                        .unwrap()
                        .extract()
                        .unwrap(),
                    left.len(),
                    destroyed,
                )
            })
        });
    assert_eq!(total, 3);
    assert_eq!(coins, 3, "recoge las tres monedas al pasar por encima");
    assert_eq!(left, 0);
    assert_eq!(destroyed, 3, "on_destroy se llama una vez por moneda");
}

#[test]
fn los_errores_pausan_y_se_explican() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    let p = TempProject::new(
        "errores",
        &[
            ("proyecto.json", &project_json("escenas/a.json")),
            (
                "escenas/a.json",
                r#"{ "entidades": [ { "nombre": "x", "componentes": { "script": "err_malo" } } ] }"#,
            ),
            (
                "scripts/err_malo.py",
                "from motor import Script\n\nclass Malo(Script):\n    def on_update(self, dt):\n        self.vida = vidaa - 1\n",
            ),
        ],
    );
    let mut sim = p.sim();
    assert_no_error(&sim);
    sim.frame(DT);
    let error = sim.game.error().expect("debería haber un error").to_owned();
    assert!(
        error.contains("scripts/err_malo.py, línea 5, en on_update"),
        "{error}"
    );
    assert!(error.contains("NameError"), "{error}");
    assert!(error.contains("Pista:"), "{error}");
    assert!(!error.contains("<motor>"), "sin ruido del motor: {error}");
    assert!(sim.ctx.paused);

    // Al corregir y recargar, el juego sigue.
    p.write(
        "scripts/err_malo.py",
        "from motor import Script\n\nclass Malo(Script):\n    vida = 3\n    def on_update(self, dt):\n        self.vida = self.vida - 1\n",
    );
    sim.game.reload_code(&mut sim.ctx);
    sim.frames(2, DT);
    assert_no_error(&sim);
    assert!(!sim.ctx.paused);
}

#[test]
fn errores_de_campos_y_de_escena() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    let p = TempProject::new(
        "campos",
        &[
            ("proyecto.json", &project_json("escenas/a.json")),
            (
                "escenas/a.json",
                r#"{ "entidades": [ { "componentes": { "script": { "clase": "campos_s", "velocidd": 3 } } } ] }"#,
            ),
            (
                "scripts/campos_s.py",
                "from motor import Script\n\nclass S(Script):\n    velocidad = 1\n",
            ),
        ],
    );
    let sim = p.sim();
    let error = sim.game.error().expect("campo mal escrito").to_owned();
    assert!(error.contains("no tiene el campo 'velocidd'"), "{error}");

    let p = TempProject::new(
        "escena_mala",
        &[
            ("proyecto.json", &project_json("escenas/a.json")),
            (
                "escenas/a.json",
                r#"{ "entidades": [ { "componentes": { "volar": {} } } ] }"#,
            ),
        ],
    );
    let sim = p.sim();
    let error = sim.game.error().expect("componente desconocido").to_owned();
    assert!(error.contains("Error en la escena"), "{error}");
    assert!(error.contains("volar"), "{error}");

    let p = TempProject::new(
        "sin_script",
        &[
            ("proyecto.json", &project_json("escenas/a.json")),
            (
                "escenas/a.json",
                r#"{ "entidades": [ { "componentes": { "script": "no_existe" } } ] }"#,
            ),
        ],
    );
    let sim = p.sim();
    let error = sim.game.error().expect("script que no existe").to_owned();
    assert!(
        error.contains("crea el archivo scripts/no_existe.py"),
        "{error}"
    );
}

#[test]
fn recarga_en_caliente_conserva_el_estado() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    let p = TempProject::new(
        "recarga",
        &[
            ("proyecto.json", &project_json("escenas/a.json")),
            (
                "escenas/a.json",
                r#"{ "entidades": [ { "nombre": "c", "componentes": { "script": "rec_contador" } } ] }"#,
            ),
            (
                "scripts/rec_contador.py",
                "from motor import Script\n\nclass Contador(Script):\n    def on_start(self):\n        self.n = 0\n    def on_update(self, dt):\n        self.n += 1\n        self.entity.position = (self.n, 0)\n",
            ),
        ],
    );
    let mut sim = p.sim();
    sim.frames(5, DT);
    assert_eq!(position(&mut sim, "c"), (5.0, 0.0));

    // Nuevo código: ahora suma 10 por cuadro. El contador (estado) se conserva.
    p.write(
        "scripts/rec_contador.py",
        "from motor import Script\n\nclass Contador(Script):\n    def on_start(self):\n        self.n = 0\n    def on_update(self, dt):\n        self.n += 10\n        self.entity.position = (self.n, 0)\n",
    );
    sim.game.reload_code(&mut sim.ctx);
    sim.frames(2, DT);
    assert_no_error(&sim);
    assert_eq!(position(&mut sim, "c"), (25.0, 0.0));

    // Un error de sintaxis no rompe nada: se muestra y se conserva el código viejo.
    p.write(
        "scripts/rec_contador.py",
        "from motor import Script\n\nclass Contador(Script)\n    pass\n",
    );
    sim.game.reload_code(&mut sim.ctx);
    let error = sim.game.error().expect("error de sintaxis").to_owned();
    assert!(error.contains("rec_contador.py, línea 3"), "{error}");
    assert!(error.contains("SyntaxError"), "{error}");
}

#[test]
fn el_stub_coincide_con_el_modulo() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    init_python().unwrap();
    let stub = crate::STUB;
    // Nombres de nivel superior y miembros de clase declarados en el stub.
    let mut classes: Vec<(String, Vec<String>)> = Vec::new();
    let mut globals = Vec::new();
    for line in stub.lines() {
        if let Some(rest) = line.strip_prefix("class ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            classes.push((name, Vec::new()));
        } else if let Some(rest) = line.strip_prefix("    def ") {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !name.starts_with("__")
                && let Some((_, members)) = classes.last_mut()
            {
                members.push(name);
            }
        } else if line.starts_with("    ") && !line.starts_with("     ") {
            let name: String = line
                .trim()
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if line.trim().starts_with(&format!("{name}:"))
                && let Some((_, members)) = classes.last_mut()
            {
                members.push(name);
            }
        } else if !line.starts_with(' ') && line.contains(": _") {
            globals.push(line.split(':').next().unwrap().to_owned());
        }
    }
    assert!(classes.len() >= 10 && globals.len() == 9);

    Python::attach(|py| {
        let m = py.import("motor").unwrap();
        let all: Vec<String> = m.getattr("__all__").unwrap().extract().unwrap();
        for name in &all {
            let declared = classes.iter().any(|(c, _)| c == name) || globals.contains(name);
            assert!(declared, "'{name}' existe en motor pero falta en motor.pyi");
        }
        for (class, members) in &classes {
            // Para los objetos globales se mira su clase: leer una propiedad
            // fuera del juego daría error.
            let target = if let Some(global) = class.strip_prefix('_') {
                m.getattr(global).unwrap().get_type().into_any()
            } else {
                m.getattr(class.as_str())
                    .unwrap_or_else(|_| panic!("motor.pyi declara {class}, que no existe"))
            };
            for member in members {
                assert!(
                    target.hasattr(member.as_str()).unwrap(),
                    "motor.pyi declara {class}.{member}, que no existe"
                );
            }
        }
        for name in &globals {
            assert!(all.contains(name), "'{name}' falta en motor.__all__");
        }
    });
}

#[test]
fn revisar_sintaxis_sin_ejecutar() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    let check = |code: &str| crate::check_syntax(code, "scripts/prueba.py").unwrap();
    assert_eq!(check("x = 1\nprint(x)\n"), None);
    // No se ejecuta: un error en tiempo de ejecución no cuenta.
    assert_eq!(check("1 / 0\nnombre_que_no_existe()\n"), None);

    let e = check("class A:\n    def f(self)\n        pass\n").unwrap();
    assert_eq!(e.line, 2);
    assert_eq!(e.message, "falta ':' al final de la línea");

    let e = check("x = (1,\ny = 2\n").unwrap();
    assert!(e.message.contains("nunca se cierra"), "{e:?}");

    let e = check("if True:\nprint(1)\n").unwrap();
    assert_eq!(e.line, 2);
    assert!(e.message.starts_with("falta sangría"), "{e:?}");

    let e = check("x = 1\n    y = 2\n").unwrap();
    assert_eq!(
        (e.line, e.message.as_str()),
        (
            2,
            "sangría inesperada: esta línea tiene espacios de más al principio"
        )
    );

    let e = check("s = \"hola\n").unwrap();
    assert_eq!(e.message, "faltan las comillas que cierran el texto");
}

#[test]
fn inspeccionar_un_juego_sin_ventana() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    let p = TempProject::new(
        "inspeccion",
        &[
            ("proyecto.json", &project_json("escenas/a.json")),
            (
                "escenas/a.json",
                r#"{ "entidades": [
                    { "nombre": "guardia", "posicion": [0, 0], "componentes": {
                        "etiquetas": ["enemigo"],
                        "script": { "clase": "insp_guardia.Guardia", "velocidad": 30 } } },
                    { "posicion": [5, 5], "componentes": {} }
                ] }"#,
            ),
            (
                "scripts/insp_guardia.py",
                r#"
from motor import Script, Vec2

class Guardia(Script):
    velocidad = 10.0
    destino = Vec2(1, 2)

    def on_start(self):
        self.vueltas = 0
        print("hola", "mundo")

    def on_update(self, dt):
        self.position += Vec2(self.velocidad * dt, 0)
        if self.position.x > 15 and self.vueltas == 0:
            self.vueltas = 1
            print("vuelta")
"#,
            ),
        ],
    );
    crate::capture_prints().unwrap();
    let mut sim = p.sim();
    sim.frames(60, DT);
    assert_no_error(&sim);
    assert_eq!(crate::take_prints(), ["hola mundo", "vuelta"]);
    assert!(crate::take_prints().is_empty());
    let all = crate::entities(&sim.ctx);
    // La entidad sin nombre, etiquetas ni script no aparece.
    assert_eq!(all.len(), 1, "{all:?}");
    let g = &all[0];
    assert_eq!(g.name.as_deref(), Some("guardia"));
    assert_eq!(g.tags, ["enemigo"]);
    assert_eq!(g.script.as_deref(), Some("insp_guardia.Guardia"));
    assert!((g.position[0] - 30.0).abs() < 1.0, "{:?}", g.position);
    assert_eq!(g.fields["velocidad"], 30);
    assert_eq!(g.fields["vueltas"], 1);
    assert_eq!(g.fields["destino"], serde_json::json!([1.0, 2.0]));
    assert!(crate::key_codes("space").is_some() && crate::key_codes("nada").is_none());
}

#[test]
fn interfaz_de_juego_con_teclado_y_raton() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    let p = TempProject::new(
        "interfaz",
        &[
            ("proyecto.json", &project_json("escenas/a.json")),
            (
                "escenas/a.json",
                r#"{ "entidades": [ { "nombre": "menu", "componentes": { "script": "ui_menu.Menu" } } ] }"#,
            ),
            (
                "scripts/ui_menu.py",
                r#"
from motor import Script, UI, Vec2

class Menu(Script):
    def on_start(self):
        self.elegido = None
        self.clics = 0
        self.vida = 3

    def on_update(self, dt):
        e = UI.menu(["Jugar", "Opciones", "Salir"], title="Prueba")
        if e is not None:
            self.elegido = e
        UI.bar((10, 10), (200, 20), self.vida, 5, anchor="top_left", text=f"{self.vida}/5")
        UI.panel(UI.center, (100, 100), border="blanco")
        UI.label("hola", (5, 5), anchor="top_left")
        if UI.button("Más", (1000, 600), (100, 40)):
            self.clics += 1
"#,
            ),
        ],
    );
    let mut sim = p.sim();
    sim.frames(2, DT);
    assert_no_error(&sim);
    let field = |sim: &mut Headless<PythonGame>, name: &str| -> String {
        let all = crate::entities(&sim.ctx);
        all[0].fields[name].to_string()
    };
    // Teclado: abajo dos veces y Enter → "Salir" (2).
    for key in [KeyCode::ArrowDown, KeyCode::ArrowDown, KeyCode::Enter] {
        sim.ctx.input.press_key(key);
        sim.frames(1, DT);
        sim.ctx.input.release_key(key);
        sim.frames(1, DT);
    }
    assert_eq!(field(&mut sim, "elegido"), "2");
    // Ratón: clic (pulsar y soltar) sobre el botón «Más».
    sim.ctx.input.set_mouse_position(1000.0, 600.0);
    sim.frames(1, DT);
    sim.ctx.input.press_button(motor_runtime::MouseButton::Left);
    sim.frames(1, DT);
    assert_eq!(
        field(&mut sim, "clics"),
        "0",
        "cuenta al soltar, no al pulsar"
    );
    sim.ctx
        .input
        .release_button(motor_runtime::MouseButton::Left);
    sim.frames(1, DT);
    assert_eq!(field(&mut sim, "clics"), "1");
    // Pulsar fuera y soltar dentro no es un clic.
    sim.ctx.input.set_mouse_position(10.0, 600.0);
    sim.ctx.input.press_button(motor_runtime::MouseButton::Left);
    sim.frames(1, DT);
    sim.ctx.input.set_mouse_position(1000.0, 600.0);
    sim.ctx
        .input
        .release_button(motor_runtime::MouseButton::Left);
    sim.frames(1, DT);
    assert_eq!(field(&mut sim, "clics"), "1");
    assert_no_error(&sim);
}
#[test]
fn guardar_y_cargar_partidas() {
    let _lock = PYTHON.lock().unwrap_or_else(|e| e.into_inner());
    let p = TempProject::new(
        "guardado",
        &[
            ("proyecto.json", &project_json("escenas/a.json")),
            (
                "escenas/a.json",
                r#"{ "entidades": [ { "nombre": "g", "componentes": { "script": "guarda.Guarda" } } ] }"#,
            ),
            (
                "scripts/guarda.py",
                r#"
from motor import Save, Script, Vec2

class Guarda(Script):
    def on_start(self):
        self.antes = Save.load("record", "nada")
        Save.store("record", {"tiempo": 12.5, "pos": Vec2(1, 2), "nombre": "Ñandú"})
        self.despues = Save.load("record")
        self.existe = Save.exists("record")
        Save.delete("record")
        self.borrado = not Save.exists("record")
        try:
            Save.store("../fuera", 1)
            self.rechazado = False
        except ValueError:
            self.rechazado = True
"#,
            ),
        ],
    );
    let mut sim = p.sim();
    sim.frames(1, DT);
    assert_no_error(&sim);
    let fields = &crate::entities(&sim.ctx)[0].fields;
    assert_eq!(fields["antes"], "nada");
    assert_eq!(
        fields["despues"],
        serde_json::json!({ "tiempo": 12.5, "pos": [1.0, 2.0], "nombre": "Ñandú" })
    );
    assert_eq!(fields["existe"], true);
    assert_eq!(fields["borrado"], true);
    assert_eq!(fields["rechazado"], true);
}
