//! Ejecuta el juego (`motor run`) en otro proceso y recoge lo que escribe.
//!
//! El juego abre su propia ventana. Mientras corre, guardar en el IDE aplica
//! los cambios al momento gracias a la recarga en caliente del motor.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

use crate::live::{self, LiveState};
use crate::perf::{self, Perf, Sample};

/// Tipo de línea de la consola (decide su color).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// Salida del juego (`print`).
    Output,
    /// Mensaje informativo del motor.
    Info,
    /// Aviso.
    Warning,
    /// Error (y las líneas que lo explican).
    Error,
    /// Mensaje del propio IDE.
    System,
}

/// Una línea de la consola.
#[derive(Debug, Clone, PartialEq)]
pub struct ConsoleLine {
    /// Texto (sin la fecha del log).
    pub text: String,
    /// Tipo.
    pub kind: LineKind,
    /// Archivo y línea a los que apunta (`scripts/heroe.py, línea 12`).
    pub location: Option<(String, usize)>,
    /// Viene de la revisión del IDE (no del juego).
    pub from_check: bool,
}

#[derive(Default)]
struct Shared {
    lines: Vec<ConsoleLine>,
    /// Informes de rendimiento del juego (no van a la consola).
    perf: Perf,
    /// Fotografías del inspector en vivo (`@motor-estado`).
    live: LiveState,
    /// La última línea fue un error: las siguientes con sangría también lo son.
    in_error: bool,
}

/// El juego en marcha (o detenido) y su consola.
pub struct GameRunner {
    exe: PathBuf,
    child: Option<Child>,
    /// Para mandarle órdenes al juego (`pausa`, `seguir`, `paso`).
    control: Option<ChildStdin>,
    paused: bool,
    /// ¿Se le pide al juego que mida su rendimiento?
    profiling: bool,
    /// ¿Se le pide al juego que envíe estado de entidades (`@motor-estado`)?
    inspecting: bool,
    /// ¿Hitboxes visibles en el juego (`F2` / `debug`)?
    debug_hitboxes: bool,
    /// Otra orden de `motor` en marcha (como `export`).
    task: Option<Child>,
    shared: Arc<Mutex<Shared>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
}

/// Que los procesos hijos no abran una consola en Windows.
fn no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

impl GameRunner {
    /// `exe` es el ejecutable `motor`.
    pub fn new(exe: PathBuf) -> Self {
        Self {
            exe,
            child: None,
            control: None,
            paused: false,
            profiling: false,
            inspecting: false,
            debug_hitboxes: false,
            task: None,
            shared: Arc::default(),
            repaint: Arc::new(|| {}),
        }
    }

    /// Función que despierta la interfaz cuando llega una línea nueva.
    pub fn set_repaint(&mut self, f: impl Fn() + Send + Sync + 'static) {
        self.repaint = Arc::new(f);
    }

    /// ¿Está corriendo?
    pub fn is_running(&mut self) -> bool {
        self.poll();
        self.child.is_some()
    }

    /// Arranca el juego del proyecto (y detiene el anterior si lo había).
    pub fn start(&mut self, root: &Path, scene: Option<&str>) -> Result<(), String> {
        self.stop();
        let mut cmd = Command::new(&self.exe);
        cmd.arg("run").arg(root);
        if let Some(scene) = scene {
            cmd.arg("--escena").arg(scene);
        }
        cmd.stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::piped())
            .env("MOTOR_CONTROL", "1")
            // Las capturas automáticas son del IDE, no del juego.
            .env_remove("MOTOR_SCREENSHOT")
            .env_remove("MOTOR_SCREENSHOT_FRAME");
        no_window(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("no se pudo ejecutar {}: {e}", self.exe.display()))?;
        let what = scene.map_or_else(|| "el juego".to_owned(), |s| format!("la escena {s}"));
        self.system(format!("▶ Ejecutando {what}…"));
        if let Some(out) = child.stdout.take() {
            spawn_reader(out, self.shared.clone(), self.repaint.clone());
        }
        if let Some(err) = child.stderr.take() {
            spawn_reader(err, self.shared.clone(), self.repaint.clone());
        }
        self.control = child.stdin.take();
        self.paused = false;
        self.child = Some(child);
        {
            let mut s = self.lock();
            s.perf = Perf::default();
            s.live.clear();
        }
        if self.profiling {
            self.send("perfil");
        }
        if self.inspecting {
            self.send("inspeccionar");
        }
        if self.debug_hitboxes {
            self.send("debug");
        }
        Ok(())
    }

    /// Lanza otra orden de `motor` (como `export`) con su salida en la consola.
    pub fn start_task(&mut self, args: &[OsString]) -> Result<(), String> {
        if self.task.is_some() {
            return Err("espera a que termine lo que está en marcha".to_owned());
        }
        let mut cmd = Command::new(&self.exe);
        cmd.args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());
        no_window(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("no se pudo ejecutar {}: {e}", self.exe.display()))?;
        if let Some(out) = child.stdout.take() {
            spawn_reader(out, self.shared.clone(), self.repaint.clone());
        }
        if let Some(err) = child.stderr.take() {
            spawn_reader(err, self.shared.clone(), self.repaint.clone());
        }
        self.task = Some(child);
        Ok(())
    }

    /// ¿Hay una orden en marcha?
    pub fn task_running(&self) -> bool {
        self.task.is_some()
    }

    /// Si la orden terminó: `Some(true)` si salió bien.
    pub fn finish_task(&mut self) -> Option<bool> {
        let done = match self.task.as_mut()?.try_wait() {
            Ok(None) => return None,
            Ok(Some(status)) => status.success(),
            Err(_) => false,
        };
        self.task = None;
        Some(done)
    }

    /// ¿Está el juego en pausa (desde el IDE)?
    pub fn is_paused(&self) -> bool {
        self.child.is_some() && self.paused
    }

    /// Pausa o reanuda el juego.
    pub fn toggle_pause(&mut self) {
        let paused = !self.paused;
        if self.send(if paused { "pausa" } else { "seguir" }) {
            self.paused = paused;
        }
    }

    /// Avanza un paso (y deja el juego en pausa).
    pub fn step(&mut self) {
        if self.send("paso") {
            self.paused = true;
        }
    }

    /// Pide al juego (también al que se lance después) que mida su rendimiento.
    pub fn set_profiling(&mut self, on: bool) {
        if on != self.profiling {
            self.profiling = on;
            self.send(if on { "perfil" } else { "perfil no" });
        }
    }

    /// Pide al juego que envíe fotografías de sus entidades y variables en vivo.
    pub fn set_inspecting(&mut self, on: bool) {
        if on != self.inspecting {
            self.inspecting = on;
            self.send(if on { "inspeccionar" } else { "inspeccionar no" });
        }
    }

    /// Muestra u oculta los contornos de hitboxes en el juego en marcha (`F2`).
    pub fn set_debug_hitboxes(&mut self, on: bool) {
        if on != self.debug_hitboxes {
            self.debug_hitboxes = on;
            self.send(if on { "debug" } else { "debug no" });
        }
    }

    /// ¿Está activado el overlay de hitboxes en el juego?
    pub fn debug_hitboxes(&self) -> bool {
        self.debug_hitboxes
    }

    /// Copia de los informes de rendimiento recibidos.
    pub fn perf(&self) -> Perf {
        self.lock().perf.clone()
    }

    /// Copia del estado de entidades del inspector en vivo.
    pub fn live(&self) -> LiveState {
        self.lock().live.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn send(&mut self, command: &str) -> bool {
        let Some(stdin) = &mut self.control else {
            return false;
        };
        writeln!(stdin, "{command}")
            .and_then(|()| stdin.flush())
            .is_ok()
    }

    /// Cierra el juego.
    pub fn stop(&mut self) {
        self.control = None;
        self.paused = false;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
            self.system("⏹ Juego detenido".to_owned());
        }
    }

    /// Comprueba si el juego terminó solo.
    pub fn poll(&mut self) {
        if let Some(child) = &mut self.child
            && let Ok(Some(status)) = child.try_wait()
        {
            self.child = None;
            self.control = None;
            self.paused = false;
            let msg = if status.success() {
                "■ El juego se cerró".to_owned()
            } else {
                format!("■ El juego terminó con un error ({status})")
            };
            self.system(msg);
        }
    }

    /// Añade un mensaje del IDE a la consola.
    pub fn system(&self, text: String) {
        let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        s.in_error = false;
        s.lines.push(ConsoleLine {
            text,
            kind: LineKind::System,
            location: None,
            from_check: false,
        });
    }

    /// Añade una línea cualquiera a la consola.
    pub fn push(&self, line: ConsoleLine) {
        let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        s.in_error = false;
        s.lines.push(line);
    }

    /// Copia de las líneas de la consola.
    pub fn lines(&self) -> Vec<ConsoleLine> {
        self.shared
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .lines
            .clone()
    }

    /// Número de líneas (para saber si llegó algo nuevo).
    pub fn line_count(&self) -> usize {
        self.shared.lock().map_or(0, |s| s.lines.len())
    }

    /// Vacía la consola.
    pub fn clear(&self) {
        let mut s = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        s.lines.clear();
        s.in_error = false;
    }
}

impl Drop for GameRunner {
    fn drop(&mut self) {
        for mut child in [self.child.take(), self.task.take()].into_iter().flatten() {
            let _ = child.kill();
        }
    }
}

fn spawn_reader(
    stream: impl Read + Send + 'static,
    shared: Arc<Mutex<Shared>>,
    repaint: Arc<dyn Fn() + Send + Sync>,
) {
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::new();
        while reader.read_until(b'\n', &mut buf).is_ok_and(|n| n > 0) {
            let raw = String::from_utf8_lossy(&buf);
            let raw = raw.trim_end_matches(['\r', '\n']);
            if raw.starts_with(perf::PREFIX) {
                if let Some(sample) = Sample::parse(raw) {
                    shared
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .perf
                        .push(sample);
                    repaint();
                }
                buf.clear();
                continue;
            }
            if raw.starts_with(live::PREFIX) {
                if shared
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .live
                    .parse_and_update(raw)
                {
                    repaint();
                }
                buf.clear();
                continue;
            }
            {
                let mut s = shared.lock().unwrap_or_else(|e| e.into_inner());
                let line = parse_line(raw, s.in_error);
                s.in_error = line.kind == LineKind::Error;
                const MAX_LINES: usize = 5000;
                if s.lines.len() >= MAX_LINES {
                    s.lines.drain(..1000);
                }
                s.lines.push(line);
            }
            repaint();
            buf.clear();
        }
    });
}

/// Interpreta una línea del juego: tipo (por la etiqueta del log) y ubicación.
pub fn parse_line(raw: &str, after_error: bool) -> ConsoleLine {
    // Formato de env_logger: "[2026-12-13T15:54:57Z ERROR modulo] mensaje"
    let (kind, text) = if raw.starts_with('[')
        && let Some(close) = raw.find(']')
    {
        let header = &raw[1..close];
        let message = raw[close + 1..].trim_start().to_owned();
        let kind = if header.contains(" ERROR") {
            LineKind::Error
        } else if header.contains(" WARN") {
            LineKind::Warning
        } else {
            LineKind::Info
        };
        (kind, message)
    } else if after_error && (raw.starts_with(' ') || raw.is_empty()) {
        (LineKind::Error, raw.to_owned())
    } else {
        (LineKind::Output, raw.to_owned())
    };
    let location = find_location(&text);
    ConsoleLine {
        text,
        kind,
        location,
        from_check: false,
    }
}

/// Busca "ruta.py, línea N" en el texto.
pub fn find_location(text: &str) -> Option<(String, usize)> {
    let marker = ".py, línea ";
    let at = text.find(marker)?;
    let start = text[..at]
        .rfind(|c: char| c.is_whitespace() || c == '"' || c == '(')
        .map_or(0, |i| i + 1);
    let path = text[start..at + 3].replace('\\', "/");
    let digits: String = text[at + marker.len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    Some((path, digits.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interpreta_las_lineas_del_juego() {
        let l = parse_line(
            "[2026-12-13T15:54:57.417Z ERROR motor_python::host] ",
            false,
        );
        assert_eq!(l.kind, LineKind::Error);
        let l = parse_line("    scripts/heroe.py, línea 51, en on_update:", true);
        assert_eq!(l.kind, LineKind::Error);
        assert_eq!(l.location, Some(("scripts/heroe.py".to_owned(), 51)));
        let l = parse_line("PILOTO 37: a la gema", true);
        assert_eq!(
            l.kind,
            LineKind::Output,
            "sin sangría ya no es parte del error"
        );
        let l = parse_line(
            "[2026-12-13T15:53:29Z INFO  motor_runtime::context] escena lista",
            false,
        );
        assert_eq!((l.kind, l.text.as_str()), (LineKind::Info, "escena lista"));
        let l = parse_line("[x WARN  m] cuidado", false);
        assert_eq!(l.kind, LineKind::Warning);
        assert_eq!(
            find_location("File \"C:\\juego\\scripts\\a.py, línea 3"),
            Some(("C:/juego/scripts/a.py".to_owned(), 3))
        );
        assert_eq!(find_location("nada que ver"), None);
    }

    #[test]
    fn los_informes_de_rendimiento_no_van_a_la_consola() {
        let shared: Arc<Mutex<Shared>> = Arc::default();
        let text = "hola\n@motor-perfil {\"fps\":59.5,\"cuadro_ms\":16.8,\"trabajo_ms\":2.0,\"zonas\":[]}\nadiós\n";
        let (tx, rx) = std::sync::mpsc::channel();
        spawn_reader(
            std::io::Cursor::new(text.as_bytes().to_vec()),
            shared.clone(),
            Arc::new(move || {
                let _ = tx.send(());
            }),
        );
        for _ in 0..3 {
            rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        }
        let s = shared.lock().unwrap();
        let texts: Vec<&str> = s.lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(texts, ["hola", "adiós"]);
        assert_eq!(s.perf.last.as_ref().map(|p| p.fps), Some(59.5));
        assert_eq!(s.perf.history.len(), 1);
    }
}
