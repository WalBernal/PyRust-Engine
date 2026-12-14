//! `motor bench`: pruebas de rendimiento reproducibles.
//!
//! Cada escenario monta siempre lo mismo (misma cantidad, mismas posiciones
//! iniciales, misma semilla), lo deja calentar un segundo y mide unos
//! segundos con el profiler del motor ([`motor::profile`]). Así se pueden
//! comparar dos versiones del motor, o dos ordenadores, con números.
//!
//! | Escenario   | Ventana | Qué mide                                              |
//! |-------------|---------|-------------------------------------------------------|
//! | `sprites`   | sí      | 50 000 sprites anotados uno a uno que rebotan         |
//! | `entidades` | sí      | 50 000 entidades con sprite; la mitad fuera de cámara |
//! | `scripts`   | no      | 1 000 entidades con un script de Python en `on_update`|
//! | `fisica`    | no      | 1 000 cuerpos que caen y chocan                       |
//!
//! Los escenarios con ventana miden el juego completo, GPU incluida (sin
//! vsync). Los de sin ventana miden solo el trabajo de la CPU, cuadro a
//! cuadro, con el paso de tiempo fijo de 1/60 s.

use std::cell::RefCell;
use std::f32::consts::TAU;
use std::path::PathBuf;
use std::rc::Rc;

use motor::Headless;
use motor::prelude::*;
use motor::profile::{self, Report};
use motor_python::{Project, PythonGame};
use serde_json::{Value, json};

/// Segundos que se descartan al empezar (cargar, compilar shaders...).
const WARMUP_SECS: f32 = 1.0;

/// Un escenario de `motor bench`.
struct Scenario {
    id: &'static str,
    /// ¿Abre una ventana (y mide también la GPU)?
    window: bool,
    /// Cantidad por defecto.
    count: usize,
    summary: &'static str,
}

const SCENARIOS: &[Scenario] = &[
    Scenario {
        id: "sprites",
        window: true,
        count: 50_000,
        summary: "sprites anotados uno a uno (ctx.draw) que rebotan por la pantalla",
    },
    Scenario {
        id: "entidades",
        window: true,
        count: 50_000,
        summary: "entidades del mundo con sprite: la mitad fuera de cámara y 1 de cada 10 con padre",
    },
    Scenario {
        id: "scripts",
        window: false,
        count: 1_000,
        summary: "entidades con un script de Python que las mueve en on_update",
    },
    Scenario {
        id: "fisica",
        window: false,
        count: 1_000,
        summary: "cuerpos dinámicos (círculos) que caen y chocan entre sí",
    },
];

/// Opciones de `motor bench`.
#[derive(Debug, Clone, Default)]
pub struct BenchOptions {
    /// Escenarios a ejecutar (vacío = todos).
    pub scenarios: Vec<String>,
    /// Segundos de medida de cada escenario.
    pub seconds: f32,
    /// Cantidad (sprites, entidades...) en lugar de la de cada escenario.
    pub count: Option<usize>,
    /// Guardar los resultados en JSON.
    pub json: Option<PathBuf>,
    /// Mostrar el desglose por zonas.
    pub detail: bool,
}

/// Resultado de un escenario.
pub struct BenchResult {
    /// Escenario.
    pub id: &'static str,
    /// Cantidad usada.
    pub count: usize,
    /// ¿Con ventana?
    pub window: bool,
    /// Lo medido.
    pub report: Report,
    /// GPU usada (solo con ventana).
    pub gpu: Option<String>,
}

/// Lista de escenarios para la ayuda.
pub fn scenario_help() -> String {
    SCENARIOS
        .iter()
        .map(|s| {
            format!(
                "  {:<10} {} ({}{})",
                s.id,
                s.summary,
                thousands(s.count),
                if s.window {
                    ", con ventana"
                } else {
                    ", sin ventana"
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Ejecuta los escenarios pedidos y muestra los resultados.
pub fn run(options: &BenchOptions) -> Result<Vec<BenchResult>, String> {
    let chosen: Vec<&Scenario> = if options.scenarios.is_empty() {
        SCENARIOS.iter().collect()
    } else {
        options
            .scenarios
            .iter()
            .map(|id| {
                SCENARIOS.iter().find(|s| s.id == id).ok_or_else(|| {
                    format!("no hay ningún escenario «{id}». Hay:\n{}", scenario_help())
                })
            })
            .collect::<Result<_, _>>()?
    };
    if cfg!(debug_assertions) {
        println!(
            "Aviso: este motor está compilado en modo depuración y los números no son\n\
             representativos. Para medir: cargo run --release -p motor_cli -- bench\n"
        );
    }
    let seconds = if options.seconds > 0.0 {
        options.seconds
    } else {
        5.0
    };
    let mut results = Vec::new();
    for scenario in chosen {
        let count = options.count.unwrap_or(scenario.count).max(1);
        println!(
            "▶ {} — {} {} ({:.0} s)…",
            scenario.id,
            thousands(count),
            scenario.summary,
            seconds
        );
        let (report, gpu) = if scenario.window {
            // Cada ventana en su propio proceso: el sistema de ventanas solo
            // deja crear un bucle de eventos por proceso.
            run_window_child(scenario.id, seconds, count)?
        } else {
            run_scenario(scenario.id, seconds, count)?
        };
        if report.is_empty() {
            return Err(format!("{}: no se midió ningún cuadro", scenario.id));
        }
        if options.detail {
            println!("{}", report.to_text());
        }
        results.push(BenchResult {
            id: scenario.id,
            count,
            window: scenario.window,
            report,
            gpu,
        });
    }
    println!("\n{}", results_table(&results));
    if let Some(path) = &options.json {
        let text =
            serde_json::to_string_pretty(&results_json(&results)).map_err(|e| e.to_string())?;
        std::fs::write(path, text + "\n").map_err(|e| format!("{}: {e}", path.display()))?;
        println!("Resultados guardados en {}", path.display());
    }
    Ok(results)
}

/// Ejecuta un escenario en este proceso.
fn run_scenario(id: &str, seconds: f32, count: usize) -> Result<(Report, Option<String>), String> {
    match id {
        "sprites" => run_window(seconds, SpritesBench::new(count)),
        "entidades" => run_window(seconds, EntitiesBench::new(count)),
        "scripts" => Ok((run_python(seconds, &scripts_project(count)?)?, None)),
        "fisica" => Ok((run_python(seconds, &physics_project(count)?)?, None)),
        other => Err(format!("escenario sin implementar: {other}")),
    }
}

/// Prefijo de la línea con el resultado que escribe el proceso hijo.
const CHILD_RESULT: &str = "@motor-bench ";

/// `motor __bench <escenario> <segundos> <cantidad>`: ejecuta un escenario y
/// escribe el resultado en una línea de la salida estándar.
pub fn child_main(args: &[String]) -> Result<(), String> {
    let [id, seconds, count] = args else {
        return Err("uso: motor __bench <escenario> <segundos> <cantidad>".to_owned());
    };
    let seconds: f32 = seconds.parse().map_err(|_| "segundos no válidos")?;
    let count: usize = count.parse().map_err(|_| "cantidad no válida")?;
    let (report, gpu) = run_scenario(id, seconds, count)?;
    let report: Value = serde_json::from_str(&report.to_json()).map_err(|e| e.to_string())?;
    println!("{CHILD_RESULT}{}", json!({ "informe": report, "gpu": gpu }));
    Ok(())
}

fn run_window_child(
    id: &str,
    seconds: f32,
    count: usize,
) -> Result<(Report, Option<String>), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let output = std::process::Command::new(&exe)
        .args(["__bench", id, &seconds.to_string(), &count.to_string()])
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("no se pudo lanzar {}: {e}", exe.display()))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let Some(line) = stdout.lines().find_map(|l| l.strip_prefix(CHILD_RESULT)) else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(8).collect();
        return Err(format!(
            "{id}: el escenario no terminó ({}):\n{}",
            output.status,
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        ));
    };
    let value: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
    let gpu = value["gpu"].as_str().map(str::to_owned);
    Ok((report_from_json(&value["informe"]), gpu))
}

/// Lee un informe escrito con [`Report::to_json`].
fn report_from_json(v: &Value) -> Report {
    let num = |v: &Value| v.as_f64().unwrap_or(0.0) as f32;
    Report {
        frames: v["cuadros"].as_u64().unwrap_or(0) as u32,
        fps: num(&v["fps"]),
        frame_ms: num(&v["cuadro_ms"]),
        frame_max_ms: num(&v["peor_cuadro_ms"]),
        zones: v["zonas"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|z| motor::profile::ZoneReport {
                name: z["nombre"].as_str().unwrap_or_default().to_owned(),
                depth: z["nivel"].as_u64().unwrap_or(0) as u8,
                avg_ms: num(&z["media_ms"]),
                max_ms: num(&z["peor_ms"]),
                calls: num(&z["veces"]),
            })
            .collect(),
        counters: v["contadores"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0)))
            .collect(),
    }
}

/// Tabla de resultados.
fn results_table(results: &[BenchResult]) -> String {
    let mut out = format!(
        "{:<10} {:>9} {:>9} {:>10} {:>9} {:>11}  {}\n",
        "escenario", "cantidad", "FPS", "ms/cuadro", "peor ms", "trabajo ms", "lo que más tarda"
    );
    for r in results {
        // La zona más lenta de las que no tienen otras dentro (lo más concreto).
        let zones = &r.report.zones;
        let busiest = zones
            .iter()
            .enumerate()
            .filter(|(i, z)| zones.get(i + 1).is_none_or(|next| next.depth <= z.depth))
            .map(|(_, z)| z)
            .max_by(|a, b| a.avg_ms.total_cmp(&b.avg_ms))
            .map(|z| format!("{} {:.2} ms", z.name, z.avg_ms))
            .unwrap_or_default();
        out += &format!(
            "{:<10} {:>9} {:>9.0} {:>10.2} {:>9.2} {:>11.2}  {}\n",
            r.id,
            thousands(r.count),
            r.report.fps,
            r.report.frame_ms,
            r.report.frame_max_ms,
            r.report.work_ms(),
            busiest
        );
    }
    out += "(Sin ventana, FPS = los que daría la CPU sola: no hay GPU ni pantalla.)";
    out
}

/// Resultados y datos del equipo en JSON.
fn results_json(results: &[BenchResult]) -> Value {
    let gpu = results.iter().find_map(|r| r.gpu.clone());
    json!({
        "motor": env!("CARGO_PKG_VERSION"),
        "compilacion": if cfg!(debug_assertions) { "debug" } else { "release" },
        "sistema": std::env::consts::OS,
        "cpu": cpu_name(),
        "hilos": std::thread::available_parallelism().map_or(1, usize::from),
        "gpu": gpu,
        "escenarios": results.iter().map(|r| {
            let report: Value = serde_json::from_str(&r.report.to_json()).unwrap_or(Value::Null);
            json!({
                "escenario": r.id,
                "cantidad": r.count,
                "ventana": r.window,
                "informe": report,
            })
        }).collect::<Vec<_>>(),
    })
}

/// Nombre del procesador, si el sistema lo dice.
fn cpu_name() -> Option<String> {
    if let Ok(name) = std::env::var("PROCESSOR_IDENTIFIER") {
        return Some(name);
    }
    let info = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    info.lines()
        .find(|l| l.starts_with("model name"))
        .and_then(|l| l.split(':').nth(1))
        .map(|s| s.trim().to_owned())
}

fn thousands(v: usize) -> String {
    let digits = v.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

// --- Escenarios con ventana ---------------------------------------------------------

/// Donde el escenario deja su informe (y el nombre de la GPU) al terminar.
type Shared = Rc<RefCell<Option<(Report, Option<String>)>>>;

/// Envuelve un escenario con ventana: calienta, mide y se cierra solo.
struct Timed<G> {
    inner: G,
    seconds: f32,
    measuring: bool,
    result: Shared,
}

impl<G: Game> Game for Timed<G> {
    fn start(&mut self, ctx: &mut Context) {
        profile::set_enabled(true);
        self.inner.start(ctx);
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        self.inner.fixed_update(ctx);
    }

    fn update(&mut self, ctx: &mut Context) {
        let t = ctx.time.elapsed_secs() as f32;
        if !self.measuring && t >= WARMUP_SECS {
            self.measuring = true;
            profile::reset();
        }
        if t >= WARMUP_SECS + self.seconds {
            ctx.exit();
        }
        self.inner.update(ctx);
    }

    fn render(&mut self, ctx: &mut Context, alpha: f32) {
        self.inner.render(ctx, alpha);
    }

    fn shutdown(&mut self, ctx: &mut Context) {
        *self.result.borrow_mut() = Some((profile::summary(), ctx.gpu_name()));
        profile::set_enabled(false);
    }
}

fn run_window<G: Game>(seconds: f32, game: G) -> Result<(Report, Option<String>), String> {
    let result = Rc::new(RefCell::new(None));
    let config = AppConfig::new("Motor — bench")
        .with_size(1280, 720)
        .with_vsync(false)
        .with_audio(false)
        .with_hot_reload(false);
    motor::run(
        config,
        Timed {
            inner: game,
            seconds,
            measuring: false,
            result: Rc::clone(&result),
        },
    )
    .map_err(|e| e.to_string())?;
    let measured = result.borrow_mut().take();
    measured.ok_or_else(|| "la ventana se cerró antes de terminar".to_owned())
}

/// Generador pseudoaleatorio fijo (xorshift): siempre los mismos números.
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }
}

/// Un rombo blanco de 32×32 (la textura de los sprites de prueba).
fn diamond_texture(ctx: &mut Context) -> TextureId {
    const SIZE: u32 = 32;
    let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
    let c = SIZE as f32 / 2.0;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let d = (x as f32 + 0.5 - c).abs() + (y as f32 + 0.5 - c).abs();
            let i = ((y * SIZE + x) * 4) as usize;
            pixels[i..i + 3].copy_from_slice(&[255, 255, 255]);
            pixels[i + 3] = ((13.0 - d).clamp(0.0, 1.0) * 255.0) as u8;
        }
    }
    ctx.create_texture(SIZE, SIZE, &pixels, TextureFilter::Linear)
        .unwrap_or(TextureId::WHITE)
}

struct Bouncer {
    pos: Vec2,
    vel: Vec2,
    tint: Color,
}

/// `sprites`: lo que hace un juego en Rust que dibuja todo a mano.
struct SpritesBench {
    count: usize,
    texture: TextureId,
    bouncers: Vec<Bouncer>,
}

impl SpritesBench {
    fn new(count: usize) -> Self {
        Self {
            count,
            texture: TextureId::WHITE,
            bouncers: Vec::new(),
        }
    }
}

impl Game for SpritesBench {
    fn start(&mut self, ctx: &mut Context) {
        self.texture = diamond_texture(ctx);
        ctx.camera = Camera2D::fit(1280.0, 720.0);
        let area = vec2(1280.0, 720.0);
        let mut rng = Rng(0x2545_F491);
        self.bouncers = (0..self.count)
            .map(|_| {
                let angle = rng.next() * TAU;
                Bouncer {
                    pos: (vec2(rng.next(), rng.next()) - 0.5) * area,
                    vel: vec2(angle.cos(), angle.sin()) * (60.0 + rng.next() * 240.0),
                    tint: Color::hsv(rng.next() * 360.0, 0.35, 1.0),
                }
            })
            .collect();
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        let dt = ctx.time.fixed_delta_secs();
        let half = vec2(640.0, 360.0);
        for b in &mut self.bouncers {
            b.pos += b.vel * dt;
            if b.pos.x.abs() > half.x {
                b.pos.x = b.pos.x.clamp(-half.x, half.x);
                b.vel.x = -b.vel.x;
            }
            if b.pos.y.abs() > half.y {
                b.pos.y = b.pos.y.clamp(-half.y, half.y);
                b.vel.y = -b.vel.y;
            }
        }
    }

    fn render(&mut self, ctx: &mut Context, _alpha: f32) {
        for b in &self.bouncers {
            ctx.draw.sprite(
                Sprite::new(self.texture)
                    .at(b.pos)
                    .size(Vec2::splat(16.0))
                    .color(b.tint),
            );
        }
    }
}

/// Velocidad de una entidad del escenario `entidades`.
struct Velocity(Vec2);

/// `entidades`: el mundo del motor (ECS) hace el trabajo: transformaciones,
/// jerarquía, *culling* y dibujo de sprites.
struct EntitiesBench {
    count: usize,
}

impl EntitiesBench {
    fn new(count: usize) -> Self {
        Self { count }
    }
}

/// Mitad del área por la que se mueven: el doble de lo que ve la cámara.
const WORLD_HALF: Vec2 = Vec2::new(1280.0, 720.0);

impl Game for EntitiesBench {
    fn start(&mut self, ctx: &mut Context) {
        let texture = diamond_texture(ctx);
        ctx.camera = Camera2D::fit(1280.0, 720.0);
        let mut rng = Rng(0x9E37_79B9);
        let mut last = None;
        for i in 0..self.count {
            let tint = Color::hsv(rng.next() * 360.0, 0.35, 1.0);
            let mut sprite = SpriteRenderer::new(texture, Vec2::splat(16.0));
            sprite.color = tint;
            match last {
                // 1 de cada 10: hija de la anterior, girando a su alrededor.
                Some(parent) if i % 10 == 9 => {
                    sprite.size = Vec2::splat(8.0);
                    ctx.world
                        .spawn((Transform::from_xy(12.0, 0.0), sprite, Parent(parent)));
                }
                _ => {
                    let angle = rng.next() * TAU;
                    let pos = (vec2(rng.next(), rng.next()) * 2.0 - 1.0) * WORLD_HALF;
                    let vel = vec2(angle.cos(), angle.sin()) * (60.0 + rng.next() * 240.0);
                    last = Some(ctx.world.spawn((
                        Transform::from_xy(pos.x, pos.y),
                        sprite,
                        Velocity(vel),
                    )));
                }
            }
        }
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        let dt = ctx.time.fixed_delta_secs();
        for (t, v) in ctx.world.query_mut::<(&mut Transform, &mut Velocity)>() {
            t.position += v.0 * dt;
            t.rotation += dt;
            if t.position.x.abs() > WORLD_HALF.x {
                t.position.x = t.position.x.clamp(-WORLD_HALF.x, WORLD_HALF.x);
                v.0.x = -v.0.x;
            }
            if t.position.y.abs() > WORLD_HALF.y {
                t.position.y = t.position.y.clamp(-WORLD_HALF.y, WORLD_HALF.y);
                v.0.y = -v.0.y;
            }
        }
    }
}

// --- Escenarios sin ventana (Python) ---------------------------------------------------

/// Un proyecto de Python generado en una carpeta temporal.
struct TempProject {
    root: PathBuf,
}

impl TempProject {
    fn new(name: &str, files: &[(&str, String)]) -> Result<Self, String> {
        let root = std::env::temp_dir().join(format!("motor-bench-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (path, content) in files {
            let full = root.join(path);
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            std::fs::write(&full, content).map_err(|e| format!("{}: {e}", full.display()))?;
        }
        Ok(Self { root })
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn project_json(gravity: [f32; 2]) -> String {
    json!({
        "titulo": "bench",
        "escena": "escenas/bench.json",
        "camara": { "alto": 720 },
        "gravedad": gravity,
        "unidad_fisica": 16,
    })
    .to_string()
}

fn scripts_project(count: usize) -> Result<TempProject, String> {
    let script = "\
from motor import Script, Vec2


class Movil(Script):
    velocidad = 60.0

    def on_start(self):
        self.sentido = 1

    def on_update(self, dt):
        p = self.position
        if p.x > 600:
            self.sentido = -1
        elif p.x < -600:
            self.sentido = 1
        self.position = Vec2(p.x + self.sentido * self.velocidad * dt, p.y)
";
    let side = (count as f32).sqrt().ceil() as usize;
    let entities: Vec<Value> = (0..count)
        .map(|i| {
            let (col, row) = (i % side, i / side);
            json!({
                "posicion": [col as f32 * 12.0 - 600.0, row as f32 * 12.0 - 300.0],
                "componentes": {
                    "sprite": { "forma": "caja", "tamano": [6, 6], "color": "#7ad0ff" },
                    "script": { "clase": "movil.Movil", "velocidad": 40.0 + (i % 7) as f32 * 10.0 },
                },
            })
        })
        .collect();
    let scene = json!({ "nombre": "bench", "entidades": entities }).to_string();
    TempProject::new(
        "scripts",
        &[
            ("proyecto.json", project_json([0.0, 0.0])),
            ("escenas/bench.json", scene),
            ("scripts/movil.py", script.to_owned()),
        ],
    )
}

fn physics_project(count: usize) -> Result<TempProject, String> {
    let mut entities = vec![
        json!({ "nombre": "suelo", "posicion": [0, -340], "componentes": {
            "colisionador": { "forma": "caja", "tamano": [1400, 20] },
            "cuerpo": { "tipo": "fijo" } } }),
        json!({ "nombre": "pared_izq", "posicion": [-700, 0], "componentes": {
            "colisionador": { "forma": "caja", "tamano": [20, 720] },
            "cuerpo": { "tipo": "fijo" } } }),
        json!({ "nombre": "pared_der", "posicion": [700, 0], "componentes": {
            "colisionador": { "forma": "caja", "tamano": [20, 720] },
            "cuerpo": { "tipo": "fijo" } } }),
    ];
    let per_row = 50;
    for i in 0..count {
        let (col, row) = (i % per_row, i / per_row);
        // Filas al tresbolillo para que no caigan en columnas perfectas.
        let x = col as f32 * 24.0 - 590.0 + (row % 2) as f32 * 12.0;
        entities.push(json!({
            "posicion": [x, row as f32 * 24.0 - 200.0],
            "componentes": {
                "sprite": { "forma": "circulo", "tamano": [16, 16], "color": "#ffd166" },
                "colisionador": { "forma": "circulo", "radio": 8, "rebote": 0.2 },
                "cuerpo": { "tipo": "dinamico" },
            },
        }));
    }
    let scene = json!({ "nombre": "bench", "entidades": entities }).to_string();
    TempProject::new(
        "fisica",
        &[
            ("proyecto.json", project_json([0.0, -600.0])),
            ("escenas/bench.json", scene),
        ],
    )
}

/// Simula un proyecto de Python sin ventana y mide cada cuadro.
fn run_python(seconds: f32, project: &TempProject) -> Result<Report, String> {
    let loaded = Project::load(&project.root).map_err(|e| e.to_string())?;
    let config = loaded.app_config(false);
    let mut ctx = Context::headless(&project.root, config.fixed_hz);
    ctx.camera = config.camera;
    let mut sim = Headless::new(ctx, PythonGame::new(loaded));
    profile::set_enabled(true);
    sim.start();
    let dt = 1.0 / 60.0;
    let warmup = (WARMUP_SECS / dt).round() as u32;
    let frames = (seconds / dt).round().max(1.0) as u32;
    sim.frames(warmup, dt);
    profile::reset();
    sim.frames(frames, dt);
    let report = profile::summary();
    profile::set_enabled(false);
    if let Some(error) = sim.game.error() {
        return Err(format!("el escenario falló:\n{error}"));
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_escenarios_sin_ventana_funcionan() {
        let scripts = scripts_project(50).unwrap();
        assert!(scripts.root.join("proyecto.json").is_file());
        let report = run_python(0.25, &scripts).unwrap();
        assert!(report.frames >= 15, "{report:?}");
        let movil = report
            .zone("lógica/update/on_update/Movil")
            .expect("zona del script");
        assert_eq!(movil.calls, 50.0);

        let physics = run_python(0.25, &physics_project(60).unwrap()).unwrap();
        assert!(
            physics.zone("lógica/paso fijo/física").is_some(),
            "{physics:?}"
        );
        assert_eq!(physics.counter("entidades"), Some(63));
    }

    #[test]
    fn la_tabla_y_el_json_de_resultados() {
        let result = BenchResult {
            id: "fisica",
            count: 1000,
            window: false,
            report: Report {
                frames: 10,
                fps: 500.0,
                frame_ms: 2.0,
                frame_max_ms: 3.0,
                zones: Vec::new(),
                counters: Vec::new(),
            },
            gpu: None,
        };
        let table = results_table(std::slice::from_ref(&result));
        assert!(table.contains("fisica"), "{table}");
        assert!(table.contains("1 000"), "{table}");
        let json = results_json(std::slice::from_ref(&result));
        assert_eq!(json["escenarios"][0]["informe"]["fps"], 500);
        assert!(scenario_help().contains("entidades"));

        // El proceso hijo manda el informe en JSON: se lee igual que se escribió.
        let mut report = result.report.clone();
        report.zones.push(motor::profile::ZoneReport {
            name: "física".into(),
            depth: 2,
            avg_ms: 0.5,
            max_ms: 1.25,
            calls: 1.0,
        });
        report.counters.push(("entidades".into(), 1003));
        let back = report_from_json(&serde_json::from_str(&report.to_json()).unwrap());
        assert_eq!(back, report);
    }
}
