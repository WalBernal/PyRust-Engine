//! *Profiler*: cuánto tarda cada parte del cuadro.
//!
//! Para que un juego vaya a 60 FPS, cada cuadro tiene que estar listo en
//! 16,7 ms. Si va lento, lo primero es **medir** dónde se va el tiempo antes
//! de cambiar nada. Este módulo lo hace con *zonas*:
//!
//! ```
//! use motor_core::profile;
//!
//! profile::set_enabled(true);
//! {
//!     let _z = profile::zone("física");
//!     // ... trabajo ...
//! } // la zona termina aquí, al soltar `_z`
//! profile::end_frame(std::time::Duration::from_millis(16));
//! ```
//!
//! Las zonas se pueden anidar (`lógica` → `scripts` → `Jugador`) y el informe
//! ([`report`]) da, para cada una, la media de milisegundos por cuadro, el
//! peor cuadro y cuántas veces se entró por cuadro. El motor ya mide sus
//! partes (lógica, física, scripts, dibujo, GPU...); el juego puede añadir las
//! suyas.
//!
//! Desactivado, medir cuesta una comprobación de un booleano. Con la
//! característica `tracy` de Cargo, las zonas también se envían al profiler
//! [Tracy](https://github.com/wolfpld/tracy) para verlas cuadro a cuadro.
//!
//! Todo es por hilo: cada hilo tiene su propio profiler (el motor mide el
//! hilo principal, que es donde corren el juego y los scripts).

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::time::{Duration, Instant};

/// Cada cuánto se renueva el informe ([`report`]).
pub const REPORT_INTERVAL: Duration = Duration::from_millis(500);

thread_local! {
    static ENABLED: Cell<bool> = const { Cell::new(cfg!(feature = "tracy")) };
    static STATE: RefCell<State> = RefCell::new(State::default());
}

/// ¿Está midiendo el profiler (en este hilo)?
pub fn is_enabled() -> bool {
    ENABLED.with(Cell::get)
}

/// Activa o desactiva el profiler (en este hilo). Al activarlo se empieza de cero.
pub fn set_enabled(on: bool) {
    if on && !is_enabled() {
        reset();
    }
    ENABLED.with(|e| e.set(on));
}

/// Empieza una zona con nombre fijo. Termina al soltar el valor devuelto.
#[must_use = "la zona termina al soltar este valor: guárdalo en una variable (`let _z = ...`)"]
pub fn zone(name: &'static str) -> Zone {
    if !is_enabled() {
        return Zone::OFF;
    }
    enter(name, || Cow::Borrowed(name))
}

/// Empieza una zona cuyo nombre se decide al ejecutar (por ejemplo, el de
/// una clase de Python). El nombre solo se copia la primera vez.
#[must_use = "la zona termina al soltar este valor: guárdalo en una variable (`let _z = ...`)"]
pub fn zone_named(name: &str) -> Zone {
    if !is_enabled() {
        return Zone::OFF;
    }
    enter(name, || Cow::Owned(name.to_owned()))
}

/// Anota un contador del cuadro (sprites, entidades, llamadas de dibujo...).
/// El informe muestra el último valor.
pub fn counter(name: &'static str, value: u64) {
    if !is_enabled() {
        return;
    }
    STATE.with_borrow_mut(|s| match s.counters.iter_mut().find(|c| c.0 == name) {
        Some(c) => c.1 = value,
        None => s.counters.push((name, value)),
    });
}

/// Cierra el cuadro. `frame_time` es lo que duró el cuadro completo (incluida
/// la espera a la pantalla con vsync). Devuelve `true` si hay un informe nuevo.
pub fn end_frame(frame_time: Duration) -> bool {
    #[cfg(feature = "tracy")]
    tracy_client::Client::start().frame_mark();
    if !is_enabled() {
        return false;
    }
    STATE.with_borrow_mut(|s| s.end_frame(frame_time))
}

/// Último informe (se renueva cada [`REPORT_INTERVAL`]). Vacío al empezar.
pub fn report() -> Report {
    STATE.with_borrow(|s| s.last.clone())
}

/// Informe de todo lo medido desde que se activó el profiler (o desde [`reset`]).
pub fn summary() -> Report {
    STATE.with_borrow(|s| s.build(&s.total, s.total_frames))
}

/// Olvida todo lo medido.
pub fn reset() {
    STATE.with_borrow_mut(|s| *s = State::default());
}

/// Una zona en marcha. Al soltarla se suma su tiempo.
pub struct Zone {
    index: usize,
    start: Option<Instant>,
    #[cfg(feature = "tracy")]
    _span: Option<tracy_client::Span>,
}

impl Zone {
    const OFF: Zone = Zone {
        index: 0,
        start: None,
        #[cfg(feature = "tracy")]
        _span: None,
    };
}

impl Drop for Zone {
    fn drop(&mut self) {
        let Some(start) = self.start else {
            return;
        };
        let elapsed = start.elapsed();
        STATE.with_borrow_mut(|s| s.exit(self.index, elapsed));
    }
}

fn enter(name: &str, make_name: impl FnOnce() -> Cow<'static, str>) -> Zone {
    #[cfg(feature = "tracy")]
    // start arranca el cliente de Tracy la primera vez; después solo lo devuelve.
    let span = Some(tracy_client::Client::start().span_alloc(Some(name), "", file!(), line!(), 0));
    let index = STATE.with_borrow_mut(|s| s.enter(name, make_name));
    Zone {
        index,
        start: Some(Instant::now()),
        #[cfg(feature = "tracy")]
        _span: span,
    }
}

// --- Informe -----------------------------------------------------------------------

/// Resultado de medir: tiempos por zona y contadores.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Cuadros medidos.
    pub frames: u32,
    /// Cuadros por segundo.
    pub fps: f32,
    /// Duración media de un cuadro (ms), incluida la espera a la pantalla.
    pub frame_ms: f32,
    /// El cuadro más largo (ms).
    pub frame_max_ms: f32,
    /// Zonas en orden de árbol (cada una va seguida de sus hijas).
    pub zones: Vec<ZoneReport>,
    /// Contadores (último valor).
    pub counters: Vec<(String, u64)>,
}

/// Tiempo de una zona.
#[derive(Debug, Clone, PartialEq)]
pub struct ZoneReport {
    /// Nombre.
    pub name: String,
    /// Profundidad en el árbol (0 = zona principal).
    pub depth: u8,
    /// Media de milisegundos por cuadro.
    pub avg_ms: f32,
    /// Milisegundos en el peor cuadro.
    pub max_ms: f32,
    /// Veces que se entró por cuadro (de media).
    pub calls: f32,
}

impl Report {
    /// ¿No hay nada medido?
    pub fn is_empty(&self) -> bool {
        self.frames == 0
    }

    /// Milisegundos de trabajo por cuadro: la suma de las zonas principales.
    pub fn work_ms(&self) -> f32 {
        self.zones
            .iter()
            .filter(|z| z.depth == 0)
            .map(|z| z.avg_ms)
            .sum()
    }

    /// Busca una zona por su ruta: `"lógica/física"`.
    pub fn zone(&self, path: &str) -> Option<&ZoneReport> {
        let mut parts = path.split('/');
        let first = parts.next()?;
        let mut index = self
            .zones
            .iter()
            .position(|z| z.depth == 0 && z.name == first)?;
        for (depth, part) in parts.enumerate() {
            let depth = depth as u8 + 1;
            index = self.zones[index + 1..]
                .iter()
                .take_while(|z| z.depth >= depth)
                .position(|z| z.depth == depth && z.name == part)
                .map(|i| index + 1 + i)?;
        }
        self.zones.get(index)
    }

    /// Valor de un contador.
    pub fn counter(&self, name: &str) -> Option<u64> {
        self.counters
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| *v)
    }

    /// Texto en columnas, para la consola.
    pub fn to_text(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "{:.0} FPS · {:.2} ms por cuadro (peor {:.2} ms) · trabajo {:.2} ms · {} cuadros",
            self.fps,
            self.frame_ms,
            self.frame_max_ms,
            self.work_ms(),
            self.frames
        );
        let width = self
            .zones
            .iter()
            .map(|z| z.name.chars().count() + 2 * z.depth as usize)
            .max()
            .unwrap_or(0)
            .max(10);
        let _ = writeln!(
            out,
            "{:width$}  {:>8}  {:>8}  {:>7}",
            "zona", "media ms", "peor ms", "veces"
        );
        for z in &self.zones {
            let name = format!("{}{}", "  ".repeat(z.depth as usize), z.name);
            let _ = writeln!(
                out,
                "{name:width$}  {:>8.3}  {:>8.3}  {:>7}",
                z.avg_ms,
                z.max_ms,
                format_calls(z.calls)
            );
        }
        if !self.counters.is_empty() {
            let counters: Vec<String> = self
                .counters
                .iter()
                .map(|(n, v)| format!("{n}: {v}"))
                .collect();
            let _ = writeln!(out, "{}", counters.join(" · "));
        }
        out
    }

    /// Informe en JSON (sin dependencias), para el IDE y las herramientas.
    pub fn to_json(&self) -> String {
        let zones: Vec<String> = self
            .zones
            .iter()
            .map(|z| {
                format!(
                    "{{\"nombre\":{},\"nivel\":{},\"media_ms\":{},\"peor_ms\":{},\"veces\":{}}}",
                    json_str(&z.name),
                    z.depth,
                    json_num(z.avg_ms),
                    json_num(z.max_ms),
                    json_num(z.calls)
                )
            })
            .collect();
        let counters: Vec<String> = self
            .counters
            .iter()
            .map(|(n, v)| format!("{}:{v}", json_str(n)))
            .collect();
        format!(
            "{{\"cuadros\":{},\"fps\":{},\"cuadro_ms\":{},\"peor_cuadro_ms\":{},\"trabajo_ms\":{},\"zonas\":[{}],\"contadores\":{{{}}}}}",
            self.frames,
            json_num(self.fps),
            json_num(self.frame_ms),
            json_num(self.frame_max_ms),
            json_num(self.work_ms()),
            zones.join(","),
            counters.join(",")
        )
    }
}

fn format_calls(calls: f32) -> String {
    if (calls - calls.round()).abs() < 0.05 {
        format!("{calls:.0}")
    } else {
        format!("{calls:.1}")
    }
}

fn json_num(v: f32) -> String {
    if v.is_finite() {
        let s = format!("{v:.4}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        if s.is_empty() || s == "-" {
            "0".to_owned()
        } else {
            s.to_owned()
        }
    } else {
        "0".to_owned()
    }
}

fn json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// --- Estado interno ----------------------------------------------------------------

/// Tiempo acumulado de una zona durante un periodo.
#[derive(Debug, Clone, Copy, Default)]
struct Acc {
    total: Duration,
    max: Duration,
    calls: u64,
}

impl Acc {
    fn add_frame(&mut self, time: Duration, calls: u32) {
        self.total += time;
        self.max = self.max.max(time);
        self.calls += u64::from(calls);
    }
}

#[derive(Debug)]
struct Node {
    name: Cow<'static, str>,
    depth: u8,
    children: Vec<usize>,
    frame: Duration,
    frame_calls: u32,
}

#[derive(Debug, Default)]
struct State {
    nodes: Vec<Node>,
    roots: Vec<usize>,
    stack: Vec<usize>,
    counters: Vec<(&'static str, u64)>,
    window: Vec<Acc>,
    window_frames: u32,
    window_frame: Acc,
    window_time: Duration,
    total: Vec<Acc>,
    total_frames: u32,
    total_frame: Acc,
    last: Report,
}

impl State {
    fn enter(&mut self, name: &str, make_name: impl FnOnce() -> Cow<'static, str>) -> usize {
        let parent = self.stack.last().copied();
        let siblings = match parent {
            Some(p) => &self.nodes[p].children,
            None => &self.roots,
        };
        let found = siblings
            .iter()
            .copied()
            .find(|&i| self.nodes[i].name == name);
        let index = found.unwrap_or_else(|| {
            let index = self.nodes.len();
            let depth = parent.map_or(0, |p| self.nodes[p].depth.saturating_add(1));
            self.nodes.push(Node {
                name: make_name(),
                depth,
                children: Vec::new(),
                frame: Duration::ZERO,
                frame_calls: 0,
            });
            match parent {
                Some(p) => self.nodes[p].children.push(index),
                None => self.roots.push(index),
            }
            self.window.push(Acc::default());
            self.total.push(Acc::default());
            index
        });
        self.stack.push(index);
        index
    }

    fn exit(&mut self, index: usize, elapsed: Duration) {
        // Normalmente la zona que termina es la última; si no (zonas que se
        // sueltan en otro orden), se cierran también las que quedaron dentro.
        if let Some(pos) = self.stack.iter().rposition(|&i| i == index) {
            self.stack.truncate(pos);
        }
        if let Some(node) = self.nodes.get_mut(index) {
            node.frame += elapsed;
            node.frame_calls += 1;
        }
    }

    fn end_frame(&mut self, frame_time: Duration) -> bool {
        for (i, node) in self.nodes.iter_mut().enumerate() {
            self.window[i].add_frame(node.frame, node.frame_calls);
            self.total[i].add_frame(node.frame, node.frame_calls);
            node.frame = Duration::ZERO;
            node.frame_calls = 0;
        }
        self.window_frames += 1;
        self.total_frames += 1;
        self.window_frame.add_frame(frame_time, 1);
        self.total_frame.add_frame(frame_time, 1);
        self.window_time += frame_time;
        if self.window_time < REPORT_INTERVAL {
            return false;
        }
        let window = std::mem::take(&mut self.window);
        self.last = self.build_with(&window, self.window_frames, self.window_frame);
        self.window = vec![Acc::default(); self.nodes.len()];
        self.window_frames = 0;
        self.window_frame = Acc::default();
        self.window_time = Duration::ZERO;
        true
    }

    fn build(&self, accs: &[Acc], frames: u32) -> Report {
        self.build_with(accs, frames, self.total_frame)
    }

    fn build_with(&self, accs: &[Acc], frames: u32, frame: Acc) -> Report {
        if frames == 0 {
            return Report::default();
        }
        let n = frames as f32;
        let frame_ms = ms(frame.total) / n;
        let mut zones = Vec::new();
        let mut pending: Vec<usize> = self.roots.iter().rev().copied().collect();
        while let Some(i) = pending.pop() {
            let acc = accs.get(i).copied().unwrap_or_default();
            if acc.calls == 0 {
                continue;
            }
            let node = &self.nodes[i];
            zones.push(ZoneReport {
                name: node.name.to_string(),
                depth: node.depth,
                avg_ms: ms(acc.total) / n,
                max_ms: ms(acc.max),
                calls: acc.calls as f32 / n,
            });
            pending.extend(node.children.iter().rev().copied());
        }
        Report {
            frames,
            fps: if frame_ms > 0.0 {
                1000.0 / frame_ms
            } else {
                0.0
            },
            frame_ms,
            frame_max_ms: ms(frame.max),
            zones,
            counters: self
                .counters
                .iter()
                .map(|(n, v)| ((*n).to_owned(), *v))
                .collect(),
        }
    }
}

fn ms(d: Duration) -> f32 {
    d.as_secs_f32() * 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn busy(d: Duration) {
        let start = Instant::now();
        while start.elapsed() < d {}
    }

    #[test]
    fn mide_zonas_anidadas_y_cuenta_las_llamadas() {
        set_enabled(true);
        for _ in 0..3 {
            let _a = zone("lógica");
            for name in ["Jugador", "Enemigo", "Enemigo"] {
                let _s = zone_named(name);
                busy(Duration::from_micros(200));
            }
        }
        counter("sprites", 42);
        end_frame(Duration::from_millis(16));
        let r = summary();
        assert_eq!(r.frames, 1);
        assert!((r.frame_ms - 16.0).abs() < 0.01);
        let names: Vec<(&str, u8)> = r.zones.iter().map(|z| (z.name.as_str(), z.depth)).collect();
        assert_eq!(names, [("lógica", 0), ("Jugador", 1), ("Enemigo", 1)]);
        let enemigo = r.zone("lógica/Enemigo").unwrap();
        assert_eq!(enemigo.calls, 6.0);
        assert!(enemigo.avg_ms >= 1.2, "{enemigo:?}");
        assert!(r.zone("lógica").unwrap().avg_ms >= enemigo.avg_ms);
        assert!(r.zone("Enemigo").is_none());
        assert_eq!(r.counter("sprites"), Some(42));
        assert!(r.to_text().contains("Enemigo"));
        let json = r.to_json();
        assert!(json.contains("\"nombre\":\"Enemigo\""), "{json}");
        assert!(json.contains("\"sprites\":42"), "{json}");
        set_enabled(false);
    }

    #[test]
    fn desactivado_no_mide_nada() {
        set_enabled(false);
        reset();
        {
            let _z = zone("nada");
        }
        assert!(!end_frame(Duration::from_millis(16)));
        assert!(summary().is_empty());
    }

    #[test]
    fn el_informe_se_renueva_cada_medio_segundo() {
        set_enabled(true);
        let mut renewed = 0;
        for _ in 0..40 {
            let _z = zone("cuadro");
            drop(_z);
            if end_frame(Duration::from_millis(25)) {
                renewed += 1;
            }
        }
        assert_eq!(renewed, 2);
        let r = report();
        assert_eq!(r.frames, 20);
        assert!((r.fps - 40.0).abs() < 0.1);
        assert_eq!(summary().frames, 40);
        set_enabled(false);
    }

    #[test]
    fn zonas_que_no_se_usaron_no_aparecen() {
        set_enabled(true);
        {
            let _z = zone("vieja");
        }
        end_frame(Duration::from_millis(600));
        {
            let _z = zone("nueva");
        }
        end_frame(Duration::from_millis(600));
        let names: Vec<String> = report().zones.into_iter().map(|z| z.name).collect();
        assert_eq!(names, ["nueva"]);
        set_enabled(false);
    }
}
