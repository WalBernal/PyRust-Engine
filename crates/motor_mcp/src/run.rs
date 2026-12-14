//! Ejecutar el juego sin ventana y contar qué pasó.
//!
//! El servidor lanza `motor __ejecutar` y le pasa la petición en JSON por la
//! entrada estándar. Ese proceso simula el juego cuadro a cuadro (pulsando las
//! teclas que se pidan), apunta los `print()`, los mensajes del motor y las
//! posiciones de las entidades que se siguen, y devuelve un informe en JSON.
//! Si un script se cuelga, el servidor lo cierra al pasar el tiempo límite.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use log::Level;
use motor_python::{Project, PythonGame};
use motor_runtime::{Context, Headless};
use serde_json::{Map, Value, json};

use crate::logs;

/// Cuadros por segundo de la simulación.
const FPS: f32 = 60.0;
/// Mensajes que se devuelven como mucho (los demás se cuentan).
const MAX_EVENTS: usize = 150;

/// Una tecla pulsada durante un rato.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyHold {
    /// Nombre de la tecla (`"RIGHT"`, `"SPACE"`, `"D"`...).
    pub key: String,
    /// Desde qué segundo.
    pub from: f32,
    /// Hasta qué segundo.
    pub to: f32,
}

/// Qué ejecutar y qué mirar.
#[derive(Debug, Clone, PartialEq)]
pub struct RunRequest {
    /// Carpeta del proyecto.
    pub root: PathBuf,
    /// Segundos de juego que se simulan.
    pub seconds: f32,
    /// Escena con la que empezar (por defecto, la del proyecto).
    pub scene: Option<String>,
    /// Teclas que se pulsan.
    pub keys: Vec<KeyHold>,
    /// Nombres o etiquetas de las entidades cuya posición se sigue.
    pub follow: Vec<String>,
    /// Cada cuántos segundos se apuntan sus posiciones.
    pub every: f32,
    /// Medir cuánto tarda cada parte del cuadro (y cada script).
    pub profile: bool,
}

fn num(v: &Value, key: &str) -> Option<f32> {
    v.get(key).and_then(Value::as_f64).map(|n| n as f32)
}

impl RunRequest {
    /// Lee la petición con las claves de la herramienta `ejecutar_juego`.
    pub fn from_args(root: &Path, args: &Value) -> Result<Self, String> {
        let seconds = num(args, "segundos").unwrap_or(3.0).clamp(0.05, 120.0);
        let scene = args
            .get("escena")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let mut keys = Vec::new();
        for k in args
            .get("teclas")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let key = k
                .get("tecla")
                .and_then(Value::as_str)
                .ok_or("cada elemento de \"teclas\" necesita \"tecla\" (por ejemplo \"RIGHT\")")?;
            if motor_python::key_codes(key).is_none() {
                return Err(format!(
                    "tecla desconocida: «{key}». Ejemplos: A..Z, 0..9, SPACE, LEFT, RIGHT, UP, DOWN, ENTER, ESCAPE, SHIFT"
                ));
            }
            keys.push(KeyHold {
                key: key.to_owned(),
                from: num(k, "desde").unwrap_or(0.0).max(0.0),
                to: num(k, "hasta").unwrap_or(seconds),
            });
        }
        let follow = args
            .get("seguir")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Ok(Self {
            root: root.to_path_buf(),
            seconds,
            scene,
            keys,
            follow,
            every: num(args, "cada").unwrap_or(0.5).max(1.0 / FPS),
            profile: args.get("perfil").and_then(Value::as_bool).unwrap_or(false),
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "raiz": self.root,
            "segundos": self.seconds,
            "escena": self.scene,
            "teclas": self.keys.iter().map(|k| json!({ "tecla": k.key, "desde": k.from, "hasta": k.to })).collect::<Vec<_>>(),
            "seguir": self.follow,
            "cada": self.every,
            "perfil": self.profile,
        })
    }

    fn from_json(v: &Value) -> Result<Self, String> {
        let root = v
            .get("raiz")
            .and_then(Value::as_str)
            .ok_or("falta \"raiz\"")?;
        Self::from_args(Path::new(root), v)
    }
}

/// Punto de entrada de `motor __ejecutar`: lee la petición de la entrada
/// estándar y escribe el informe en la salida estándar.
pub fn child_main() -> Result<(), String> {
    logs::install();
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let request = RunRequest::from_json(&value)?;
    let report = run_in_process(&request)?;
    let mut out = std::io::stdout();
    writeln!(out, "{report}").map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())
}

fn round1(x: f32) -> f64 {
    (f64::from(x) * 10.0).round() / 10.0
}

fn round2(x: f32) -> f64 {
    (f64::from(x) * 100.0).round() / 100.0
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::Error => "error",
        Level::Warn => "aviso",
        _ => "info",
    }
}

/// Simula el juego en este proceso y devuelve el informe.
pub fn run_in_process(request: &RunRequest) -> Result<Value, String> {
    motor_python::capture_prints().map_err(|e| e.to_string())?;
    let mut project = Project::load(&request.root).map_err(|e| e.to_string())?;
    if let Some(scene) = &request.scene {
        project.scene = scene.clone();
    }
    let config = project.app_config(false);
    let mut ctx = Context::headless(&request.root, config.fixed_hz);
    ctx.camera = config.camera;
    let mut sim = Headless::new(ctx, PythonGame::new(project));

    let mut events: Vec<Value> = Vec::new();
    let mut dropped = 0usize;
    let mut collect = |t: f32, events: &mut Vec<Value>| {
        let lines = motor_python::take_prints()
            .into_iter()
            .map(|l| ("print", l))
            .chain(
                logs::take()
                    .into_iter()
                    .map(|(lvl, l)| (level_name(lvl), l)),
            );
        for (kind, text) in lines {
            if events.len() < MAX_EVENTS {
                events.push(json!({ "t": round2(t), "tipo": kind, "texto": text.trim() }));
            } else {
                dropped += 1;
            }
        }
    };
    logs::take();
    motor_python::take_prints();

    sim.start();
    // Se mide desde aquí: la carga de la escena no cuenta.
    motor_core::profile::set_enabled(request.profile);
    collect(0.0, &mut events);
    let dt = 1.0 / FPS;
    let frames = (request.seconds * FPS).round().max(1.0) as u32;
    let every = (request.every * FPS).round().max(1.0) as u32;
    let codes: Vec<_> = request
        .keys
        .iter()
        .map(|k| motor_python::key_codes(&k.key).unwrap_or_default())
        .collect();
    let mut held = vec![false; request.keys.len()];
    let mut samples = Vec::new();
    let mut failed_at = sim.game.error().map(|_| 0.0);
    let mut elapsed = 0.0;
    if failed_at.is_none() {
        for frame in 0..frames {
            let t = frame as f32 * dt;
            for (i, k) in request.keys.iter().enumerate() {
                let active = t >= k.from && t < k.to;
                if active != held[i] {
                    for &code in &codes[i] {
                        if active {
                            sim.ctx.input.press_key(code);
                        } else {
                            sim.ctx.input.release_key(code);
                        }
                    }
                    held[i] = active;
                }
            }
            sim.frame(dt);
            elapsed = (frame + 1) as f32 * dt;
            collect(elapsed, &mut events);
            if !request.follow.is_empty() && (frame + 1) % every == 0 {
                samples.push(sample(&sim.ctx, &request.follow, elapsed));
            }
            if sim.game.error().is_some() {
                failed_at = Some(elapsed);
                break;
            }
        }
    }
    let entities: Vec<Value> = motor_python::entities(&sim.ctx)
        .into_iter()
        .map(|e| {
            json!({
                "nombre": e.name,
                "etiquetas": e.tags,
                "posicion": [round1(e.position[0]), round1(e.position[1])],
                "rotacion": round1(e.rotation),
                "script": e.script,
                "campos": e.fields,
            })
        })
        .collect();
    let performance = if request.profile {
        let summary = motor_core::profile::summary();
        motor_core::profile::set_enabled(false);
        serde_json::from_str(&summary.to_json()).unwrap_or(Value::Null)
    } else {
        Value::Null
    };
    Ok(json!({
        "ok": failed_at.is_none(),
        "rendimiento": performance,
        "segundos": round2(elapsed),
        "fallo_en": failed_at.map(round2),
        "error": sim.game.error(),
        "eventos": events,
        "eventos_omitidos": dropped,
        "muestras": samples,
        "entidades": entities,
    }))
}

/// Posiciones de las entidades seguidas (por nombre o por etiqueta).
fn sample(ctx: &Context, follow: &[String], t: f32) -> Value {
    let mut found = Map::new();
    for e in motor_python::entities(ctx) {
        let matched = follow
            .iter()
            .any(|f| e.name.as_deref() == Some(f) || e.tags.contains(f));
        if matched {
            let mut label = e
                .name
                .clone()
                .unwrap_or_else(|| format!("#{}", e.id & 0xffff_ffff));
            if found.contains_key(&label) {
                label = format!("{label}#{}", e.id & 0xffff_ffff);
            }
            found.insert(label, json!([round1(e.position[0]), round1(e.position[1])]));
        }
    }
    json!({ "t": round2(t), "posiciones": found })
}

/// Lanza `motor __ejecutar` y espera el informe (como mucho `timeout`).
pub fn run_child(
    motor_exe: &Path,
    request: &RunRequest,
    timeout: Duration,
) -> Result<Value, String> {
    let mut child = Command::new(motor_exe)
        .arg("__ejecutar")
        .current_dir(&request.root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("no se pudo lanzar {}: {e}", motor_exe.display()))?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin
            .write_all(request.to_json().to_string().as_bytes())
            .map_err(|e| e.to_string())?;
    }
    let out = read_in_background(child.stdout.take());
    let err = read_in_background(child.stderr.take());
    let deadline = Instant::now() + timeout;
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "el juego no terminó en {} s y se cerró. ¿Hay un bucle que no acaba \
                 (por ejemplo un `while` cuya condición nunca cambia) en algún script?",
                timeout.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let out = out.join().unwrap_or_default();
    let err = err.join().unwrap_or_default();
    match serde_json::from_str::<Value>(out.trim()) {
        Ok(report) => Ok(report),
        Err(_) => {
            let tail: Vec<&str> = err.lines().rev().take(15).collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            Err(format!(
                "el motor se cerró sin terminar ({status}). Últimos mensajes:\n{}",
                tail.join("\n")
            ))
        }
    }
}

fn read_in_background(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut p) = pipe {
            let mut bytes = Vec::new();
            let _ = p.read_to_end(&mut bytes);
            text = String::from_utf8_lossy(&bytes).into_owned();
        }
        text
    })
}

/// El informe en texto, para el agente.
pub fn format_report(report: &Value, request: &RunRequest) -> String {
    let mut out = String::new();
    let seconds = report
        .get("segundos")
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    if report.get("ok").and_then(Value::as_bool).unwrap_or(false) {
        out.push_str(&format!(
            "✅ El juego funcionó {seconds:.2} s sin errores.\n"
        ));
    } else {
        let at = report
            .get("fallo_en")
            .and_then(Value::as_f64)
            .unwrap_or(0.0);
        out.push_str(&format!("❌ El juego falló a los {at:.2} s.\n"));
        if let Some(e) = report.get("error").and_then(Value::as_str) {
            out.push_str(&format!("\n{e}\n"));
        }
    }
    if !request.keys.is_empty() {
        let keys: Vec<String> = request
            .keys
            .iter()
            .map(|k| format!("{} de {:.2} a {:.2} s", k.key, k.from, k.to))
            .collect();
        out.push_str(&format!("Teclas pulsadas: {}.\n", keys.join(", ")));
    }
    // El error ya se mostró arriba: no repetirlo en la salida.
    let error = report.get("error").and_then(Value::as_str).map(str::trim);
    let events: Vec<Value> = report
        .get("eventos")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.get("texto").and_then(Value::as_str).map(str::trim) != error)
        .collect();
    if !events.is_empty() {
        out.push_str("\nSalida (print y mensajes del motor):\n");
        for e in &events {
            let t = e.get("t").and_then(Value::as_f64).unwrap_or(0.0);
            let kind = e.get("tipo").and_then(Value::as_str).unwrap_or("");
            let text = e.get("texto").and_then(Value::as_str).unwrap_or("");
            out.push_str(&format!("  {t:6.2} s  {kind:<5}  {text}\n"));
        }
        let dropped = report
            .get("eventos_omitidos")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        if dropped > 0 {
            out.push_str(&format!("  ... y {dropped} mensajes más\n"));
        }
    }
    let samples = report
        .get("muestras")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !request.follow.is_empty() {
        out.push_str(&format!(
            "\nPosiciones de {} (x, y) cada {:.2} s:\n",
            request.follow.join(", "),
            request.every
        ));
        if samples.iter().all(|s| {
            s.get("posiciones")
                .and_then(Value::as_object)
                .is_none_or(Map::is_empty)
        }) {
            out.push_str("  (no se encontró ninguna entidad con ese nombre o etiqueta)\n");
        }
        for s in &samples {
            let t = s.get("t").and_then(Value::as_f64).unwrap_or(0.0);
            let parts: Vec<String> = s
                .get("posiciones")
                .and_then(Value::as_object)
                .map(|m| {
                    m.iter()
                        .map(|(k, v)| format!("{k} ({}, {})", v[0], v[1]))
                        .collect()
                })
                .unwrap_or_default();
            out.push_str(&format!("  {t:6.2} s  {}\n", parts.join(" · ")));
        }
    }
    let entities = report
        .get("entidades")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    out.push_str(&format!("\nEntidades al final ({}):\n", entities.len()));
    for e in entities.iter().take(60) {
        let name = e
            .get("nombre")
            .and_then(Value::as_str)
            .unwrap_or("(sin nombre)");
        let tags: Vec<&str> = e
            .get("etiquetas")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let pos = &e["posicion"];
        let mut line = format!("  - {name}");
        if !tags.is_empty() {
            line.push_str(&format!(" [{}]", tags.join(", ")));
        }
        line.push_str(&format!(" en ({}, {})", pos[0], pos[1]));
        if let Some(script) = e.get("script").and_then(Value::as_str) {
            line.push_str(&format!(" · {script}"));
            if let Some(fields) = e.get("campos").and_then(Value::as_object)
                && !fields.is_empty()
            {
                line.push_str(&format!(" {}", Value::Object(fields.clone())));
            }
        }
        out.push_str(&line);
        out.push('\n');
    }
    if entities.len() > 60 {
        out.push_str(&format!("  ... y {} más\n", entities.len() - 60));
    }
    out
}

/// Presupuesto de un cuadro a 60 FPS (ms).
const BUDGET_MS: f64 = 1000.0 / 60.0;

/// El informe de rendimiento en texto, para el agente: cuánto tarda cada
/// parte y qué scripts son los más lentos.
pub fn format_performance(report: &Value) -> String {
    let perf = &report["rendimiento"];
    let mut out = String::new();
    if report.get("ok").and_then(Value::as_bool) == Some(false) {
        let at = report["fallo_en"].as_f64().unwrap_or(0.0);
        out.push_str(&format!(
            "❌ El juego falló a los {at:.2} s: lo medido es solo hasta ahí.\n"
        ));
        if let Some(e) = report["error"].as_str() {
            out.push_str(&format!("\n{e}\n\n"));
        }
    }
    let frames = perf["cuadros"].as_u64().unwrap_or(0);
    if frames == 0 {
        out.push_str("No se llegó a medir ningún cuadro.\n");
        return out;
    }
    let frame_ms = perf["cuadro_ms"].as_f64().unwrap_or(0.0);
    let worst = perf["peor_cuadro_ms"].as_f64().unwrap_or(0.0);
    out.push_str(&format!(
        "Rendimiento de la lógica y los scripts ({frames} cuadros sin ventana; la GPU no se mide aquí):\n\
         - Media: {frame_ms:.2} ms por cuadro ({:.0} % del presupuesto de {BUDGET_MS:.1} ms para 60 FPS).\n\
         - Peor cuadro: {worst:.2} ms.\n",
        frame_ms / BUDGET_MS * 100.0
    ));
    let zones: Vec<&Value> = perf["zonas"].as_array().into_iter().flatten().collect();
    out.push_str("\nTiempo por parte (ms por cuadro, media / peor; ×N = veces por cuadro):\n");
    for z in zones
        .iter()
        .filter(|z| z["nivel"].as_u64().unwrap_or(0) <= 4)
    {
        let depth = z["nivel"].as_u64().unwrap_or(0) as usize;
        let calls = z["veces"].as_f64().unwrap_or(0.0);
        let times = if calls >= 1.5 {
            format!(" ×{calls:.0}")
        } else {
            String::new()
        };
        out.push_str(&format!(
            "  {}{}{times}: {:.3} / {:.3}\n",
            "  ".repeat(depth),
            z["nombre"].as_str().unwrap_or("?"),
            z["media_ms"].as_f64().unwrap_or(0.0),
            z["peor_ms"].as_f64().unwrap_or(0.0)
        ));
    }

    // Scripts: las zonas que cuelgan de on_update / on_fixed_update son clases.
    let mut scripts: Vec<(String, f64, f64, f64)> = Vec::new();
    for (i, z) in zones.iter().enumerate() {
        let name = z["nombre"].as_str().unwrap_or("");
        if name != "on_update" && name != "on_fixed_update" {
            continue;
        }
        let depth = z["nivel"].as_u64().unwrap_or(0);
        for c in zones[i + 1..]
            .iter()
            .take_while(|c| c["nivel"].as_u64().unwrap_or(0) > depth)
            .filter(|c| c["nivel"].as_u64().unwrap_or(0) == depth + 1)
        {
            let class = c["nombre"].as_str().unwrap_or("?");
            let label = format!("{class}.{name}");
            scripts.push((
                label,
                c["media_ms"].as_f64().unwrap_or(0.0),
                c["peor_ms"].as_f64().unwrap_or(0.0),
                c["veces"].as_f64().unwrap_or(0.0),
            ));
        }
    }
    scripts.sort_by(|a, b| b.1.total_cmp(&a.1));
    if !scripts.is_empty() {
        out.push_str("\nScripts más lentos (ms por cuadro, todas sus entidades juntas):\n");
        for (label, avg, max, calls) in scripts.iter().take(8) {
            let each = if *calls > 0.0 {
                avg / calls * 1000.0
            } else {
                0.0
            };
            let count = if (*calls - 1.0).abs() < 0.05 {
                "1 entidad".to_owned()
            } else {
                format!("{calls:.0} entidades")
            };
            out.push_str(&format!(
                "  - {label}: {avg:.3} ms (peor {max:.3}) · {count} · {each:.1} µs cada una\n"
            ));
        }
    }
    if let Some(counters) = perf["contadores"].as_object().filter(|c| !c.is_empty()) {
        let parts: Vec<String> = counters.iter().map(|(k, v)| format!("{k}: {v}")).collect();
        out.push_str(&format!("\nAl final: {}.\n", parts.join(" · ")));
    }

    // Pistas.
    let mut hints = Vec::new();
    if frame_ms > BUDGET_MS * 0.5 {
        hints.push(
            "La lógica ya usa más de la mitad del cuadro: con la GPU encima puede no llegar a 60 FPS.",
        );
    }
    if scripts.first().is_some_and(|s| s.1 > BUDGET_MS * 0.25) {
        hints.push(
            "Un script se lleva mucho tiempo: busca bucles sobre muchas entidades en cada \
             on_update (por ejemplo Scene.find_all dentro de on_update) y guarda el resultado \
             en on_start, o haz el trabajo cada pocos cuadros.",
        );
    }
    if worst > frame_ms * 4.0 && worst > 8.0 {
        hints.push(
            "Hay cuadros sueltos mucho más lentos que la media (tirones): mira qué pasa en ese \
             momento (cargar una escena, crear muchas entidades de golpe...).",
        );
    }
    if !hints.is_empty() {
        out.push_str("\nPistas:\n");
        for h in hints {
            out.push_str(&format!("  - {h}\n"));
        }
    }
    out
}

/// Abre el juego con ventana, guarda una captura a los `seconds` segundos y
/// devuelve el PNG.
pub fn screenshot(
    motor_exe: &Path,
    root: &Path,
    scene: Option<&str>,
    seconds: f32,
) -> Result<Vec<u8>, String> {
    static COUNT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join("motor_mcp");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("captura-{}-{n}.png", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let mut cmd = Command::new(motor_exe);
    cmd.arg("run").arg(root).arg("--sin-recarga");
    if let Some(scene) = scene {
        cmd.arg("--escena").arg(scene);
    }
    let frame = (seconds.clamp(0.1, 60.0) * FPS).round() as u32;
    let mut child = cmd
        .env("MOTOR_SCREENSHOT", &path)
        .env("MOTOR_SCREENSHOT_FRAME", frame.to_string())
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("no se pudo lanzar {}: {e}", motor_exe.display()))?;
    let err = read_in_background(child.stderr.take());
    let deadline = Instant::now() + Duration::from_secs_f32(30.0 + seconds * 2.0);
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let err = err.join().unwrap_or_default();
    let png = std::fs::read(&path).map_err(|_| {
        let tail: Vec<&str> = err.lines().rev().take(10).collect();
        format!(
            "no se pudo hacer la captura (¿hay pantalla y tarjeta gráfica?). Mensajes:\n{}",
            tail.into_iter().rev().collect::<Vec<_>>().join("\n")
        )
    })?;
    let _ = std::fs::remove_file(&path);
    Ok(png)
}
