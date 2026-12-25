//! Configuración de la aplicación y bucle principal.

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use motor_audio::Audio;
use motor_core::{FixedTimestep, Time, profile};
use motor_render::{Camera2D, RenderError, Renderer, Space};
use motor_scene::systems;
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::PhysicalKey;
use winit::window::{Window, WindowId};

use crate::assets::Assets;
use crate::context::Context;
use crate::game::Game;

/// Píxeles de desplazamiento que equivalen a una "línea" de la rueda del ratón
/// (los touchpads informan en píxeles; las ruedas, en líneas).
const PIXELS_PER_SCROLL_LINE: f32 = 40.0;

/// Variable de entorno: si existe, se guarda una captura en esa ruta y el juego se cierra.
/// Útil para pruebas automáticas y para documentación.
pub const SCREENSHOT_ENV: &str = "MOTOR_SCREENSHOT";
/// Variable de entorno: cuadro en el que se hace la captura (por defecto 60).
pub const SCREENSHOT_FRAME_ENV: &str = "MOTOR_SCREENSHOT_FRAME";

/// Variable de entorno: si existe, el juego lee órdenes de su entrada estándar
/// (una por línea): `pausa`, `seguir`, `paso` y `perfil`. La usa el IDE.
pub const CONTROL_ENV: &str = "MOTOR_CONTROL";

/// Prefijo de las líneas con el informe del profiler que el juego escribe en
/// su salida estándar cuando el IDE se lo pide (orden `perfil`). Después va
/// el informe en JSON ([`profile::Report::to_json`]).
pub const PROFILE_LINE_PREFIX: &str = "@motor-perfil ";

/// Configuración de la ventana y del bucle de juego.
#[derive(Debug, Clone)]
pub struct AppConfig {
    /// Título de la ventana.
    pub title: String,
    /// Ancho inicial en píxeles lógicos.
    pub width: u32,
    /// Alto inicial en píxeles lógicos.
    pub height: u32,
    /// ¿La ventana se puede redimensionar?
    pub resizable: bool,
    /// Sincronización vertical (limitar FPS al monitor).
    pub vsync: bool,
    /// Pasos fijos por segundo para `fixed_update`.
    pub fixed_hz: u32,
    /// Mostrar FPS y ms por cuadro en el título de la ventana.
    pub show_fps_in_title: bool,
    /// Cámara inicial.
    pub camera: Camera2D,
    /// Carpeta de assets (imágenes, sonidos, escenas, prefabs).
    pub assets_dir: PathBuf,
    /// Recargar los assets al guardarlos (por defecto, solo en modo depuración).
    pub hot_reload: bool,
    /// Abrir el dispositivo de audio.
    pub audio: bool,
    /// Medir cuánto tarda cada parte del cuadro desde el principio y, al
    /// cerrar, escribir el resumen en la consola. (Con F3 se mide igualmente.)
    pub profile: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            title: "Motor".to_owned(),
            width: 1280,
            height: 720,
            resizable: true,
            vsync: true,
            fixed_hz: 60,
            show_fps_in_title: true,
            camera: Camera2D::default(),
            assets_dir: PathBuf::from("assets"),
            hot_reload: cfg!(debug_assertions),
            audio: true,
            profile: false,
        }
    }
}

impl AppConfig {
    /// Configuración por defecto con el título indicado.
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    /// Tamaño inicial de la ventana.
    pub fn with_size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// Activa o desactiva vsync.
    pub fn with_vsync(mut self, vsync: bool) -> Self {
        self.vsync = vsync;
        self
    }

    /// Pasos fijos por segundo (mínimo 1).
    pub fn with_fixed_hz(mut self, hz: u32) -> Self {
        self.fixed_hz = hz.max(1);
        self
    }

    /// Cámara inicial (por ejemplo `Camera2D::fit(800.0, 600.0)` para una resolución virtual).
    pub fn with_camera(mut self, camera: Camera2D) -> Self {
        self.camera = camera;
        self
    }

    /// Carpeta de assets. Para que funcione se ejecute desde donde se ejecute,
    /// usa la carpeta del proyecto:
    /// `.with_assets(concat!(env!("CARGO_MANIFEST_DIR"), "/assets"))`.
    pub fn with_assets(mut self, dir: impl Into<PathBuf>) -> Self {
        self.assets_dir = dir.into();
        self
    }

    /// Activa o desactiva la recarga en caliente.
    pub fn with_hot_reload(mut self, on: bool) -> Self {
        self.hot_reload = on;
        self
    }

    /// Activa o desactiva el audio.
    pub fn with_audio(mut self, on: bool) -> Self {
        self.audio = on;
        self
    }

    /// Mide el rendimiento desde el principio y escribe el resumen al cerrar.
    pub fn with_profile(mut self, on: bool) -> Self {
        self.profile = on;
        self
    }
}

/// Errores que pueden detener el juego.
#[derive(Debug)]
pub enum RunError {
    /// Fallo del sistema de ventanas / bucle de eventos.
    EventLoop(winit::error::EventLoopError),
    /// No se pudo crear la ventana.
    Window(winit::error::OsError),
    /// No se pudo iniciar la GPU.
    Render(RenderError),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EventLoop(e) => write!(f, "error del bucle de eventos: {e}"),
            Self::Window(e) => write!(f, "no se pudo crear la ventana: {e}"),
            Self::Render(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for RunError {}

impl From<winit::error::EventLoopError> for RunError {
    fn from(e: winit::error::EventLoopError) -> Self {
        Self::EventLoop(e)
    }
}

impl From<winit::error::OsError> for RunError {
    fn from(e: winit::error::OsError) -> Self {
        Self::Window(e)
    }
}

impl From<RenderError> for RunError {
    fn from(e: RenderError) -> Self {
        Self::Render(e)
    }
}

/// Abre la ventana y ejecuta `game` hasta que se cierre.
pub fn run<G: Game>(config: AppConfig, game: G) -> Result<(), RunError> {
    motor_core::logging::init();
    log::info!(
        "Motor {} — iniciando «{}» (lógica a {} Hz, vsync {})",
        env!("CARGO_PKG_VERSION"),
        config.title,
        config.fixed_hz,
        if config.vsync { "sí" } else { "no" }
    );

    let event_loop = EventLoop::new()?;
    // Poll: el bucle no espera eventos; dibuja continuamente, como un juego.
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut app = App::new(config, game);
    event_loop.run_app(&mut app)?;

    match app.error.take() {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

/// Captura automática pedida con [`SCREENSHOT_ENV`].
struct AutoScreenshot {
    path: PathBuf,
    frame: u64,
}

impl AutoScreenshot {
    fn from_env() -> Option<Self> {
        let path = PathBuf::from(std::env::var_os(SCREENSHOT_ENV)?);
        let frame = std::env::var(SCREENSHOT_FRAME_ENV)
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(60);
        log::info!(
            "captura automática en el cuadro {frame}: {}",
            path.display()
        );
        Some(Self { path, frame })
    }
}

struct App<G: Game> {
    config: AppConfig,
    game: G,
    ctx: Context,
    timestep: FixedTimestep,
    window: Option<Arc<Window>>,
    last_frame: Option<Instant>,
    started: bool,
    shut_down: bool,
    auto_screenshot: Option<AutoScreenshot>,
    error: Option<RunError>,
    control: Option<std::sync::mpsc::Receiver<String>>,
}

impl<G: Game> App<G> {
    fn new(config: AppConfig, game: G) -> Self {
        let timestep = FixedTimestep::from_hz(config.fixed_hz.max(1));
        let audio = if config.audio {
            Audio::new()
        } else {
            Audio::silent()
        };
        let mut ctx = Context::new(
            Time::new(timestep.step()),
            config.title.clone(),
            config.vsync,
            config.camera,
            Assets::new(&config.assets_dir, config.hot_reload),
            audio,
        );
        ctx.profile_always = config.profile;
        ctx.sync_profiler();
        Self {
            config,
            game,
            ctx,
            timestep,
            window: None,
            last_frame: None,
            started: false,
            shut_down: false,
            auto_screenshot: AutoScreenshot::from_env(),
            error: None,
            control: std::env::var_os(CONTROL_ENV).map(|_| spawn_control_reader()),
        }
    }

    /// Órdenes que llegan del IDE por la entrada estándar.
    fn apply_control(&mut self) {
        let Some(rx) = &self.control else {
            return;
        };
        while let Ok(line) = rx.try_recv() {
            apply_command(&mut self.ctx, line.trim().trim_start_matches('\u{feff}'));
        }
    }

    fn create_window(
        &self,
        event_loop: &ActiveEventLoop,
    ) -> Result<(Arc<Window>, Renderer), RunError> {
        let attributes = Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(LogicalSize::new(self.config.width, self.config.height))
            .with_resizable(self.config.resizable);
        let window = Arc::new(event_loop.create_window(attributes)?);
        let renderer = pollster::block_on(Renderer::new(
            event_loop.owned_display_handle(),
            Arc::clone(&window),
            self.config.vsync,
        ))?;
        Ok((window, renderer))
    }

    /// Un cuadro completo: tiempo → pasos fijos → update → render → presentar.
    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        if self.shut_down {
            return;
        }
        let Some(window) = self.window.clone() else {
            return;
        };

        // 1. Tiempo
        let now = Instant::now();
        let raw_delta = self
            .last_frame
            .map_or(Duration::ZERO, |last| now.duration_since(last));
        self.last_frame = Some(now);
        if self.ctx.fps.tick(raw_delta) && self.config.show_fps_in_title {
            self.ctx.title_dirty = true;
        }
        self.ctx.time.advance(raw_delta);

        // 2. Assets cambiados en disco
        {
            let _z = profile::zone("assets");
            let ctx = &mut self.ctx;
            ctx.assets.poll(ctx.renderer.as_mut(), &mut ctx.audio);
        }

        // 3 y 4. Lógica y lista de dibujo
        self.apply_control();
        if self.ctx.input.key_pressed(winit::keyboard::KeyCode::F2) {
            self.ctx.debug_hitboxes = !self.ctx.debug_hitboxes;
            log::info!(
                "F2: hitboxes {}",
                if self.ctx.debug_hitboxes {
                    "visibles"
                } else {
                    "ocultas"
                }
            );
        }
        if self.ctx.input.key_pressed(winit::keyboard::KeyCode::F3) {
            let show = !self.ctx.show_stats();
            self.ctx.set_show_stats(show);
        }
        simulate(&mut self.ctx, &mut self.game, &mut self.timestep);

        // 3. Aplicar lo que el juego pidió
        if self.ctx.title_dirty {
            self.ctx.title_dirty = false;
            window.set_title(&window_title(&self.ctx, self.config.show_fps_in_title));
        }
        let capture_now = self
            .auto_screenshot
            .as_ref()
            .is_some_and(|s| self.ctx.time.frame_count() >= s.frame);

        // 4. Dibujar
        let ctx = &mut self.ctx;
        if let Some(renderer) = ctx.renderer.as_mut() {
            if ctx.vsync_dirty {
                ctx.vsync_dirty = false;
                renderer.set_vsync(ctx.vsync);
                log::info!(
                    "vsync {}",
                    if ctx.vsync { "activado" } else { "desactivado" }
                );
            }
            if capture_now && let Some(shot) = &self.auto_screenshot {
                renderer.request_screenshot(shot.path.clone());
            }
            renderer.render(&ctx.draw, &ctx.camera, ctx.clear_color);
            ctx.last_stats = renderer.stats();
        }

        // 5. Cerrar el cuadro
        finish_frame(&mut self.ctx, raw_delta);
        if capture_now {
            self.ctx.exit();
        }
        if self.ctx.exit_requested {
            self.shutdown(event_loop);
        }
    }

    fn shutdown(&mut self, event_loop: &ActiveEventLoop) {
        if !self.shut_down {
            self.shut_down = true;
            self.game.shutdown(&mut self.ctx);
            log::info!("cerrando tras {} cuadros", self.ctx.time.frame_count());
            if self.config.profile {
                let summary = profile::summary();
                if !summary.is_empty() {
                    println!("\nRendimiento (todo el juego):\n{}", summary.to_text());
                }
            }
        }
        event_loop.exit();
    }
}

/// Lee la entrada estándar en otro hilo y pasa cada línea al bucle del juego.
fn spawn_control_reader() -> std::sync::mpsc::Receiver<String> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        use std::io::BufRead;
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else {
                break;
            };
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    rx
}

/// Aplica una orden del IDE: `pausa`, `seguir`, `paso`, `perfil`, `debug` o `inspeccionar`.
pub(crate) fn apply_command(ctx: &mut Context, command: &str) {
    match command {
        "perfil" => {
            ctx.profile_stream = true;
            profile::set_enabled(true);
        }
        "perfil no" => {
            ctx.profile_stream = false;
            ctx.sync_profiler();
        }
        "debug" => {
            ctx.debug_hitboxes = true;
        }
        "debug no" => {
            ctx.debug_hitboxes = false;
        }
        "inspeccionar" => {
            ctx.inspect_stream = true;
        }
        "inspeccionar no" => {
            ctx.inspect_stream = false;
        }
        "pausa" => {
            ctx.debug_paused = true;
            log::info!("⏸ juego en pausa");
        }
        "seguir" => {
            ctx.debug_paused = false;
            log::info!("▶ juego en marcha");
        }
        "paso" => {
            ctx.debug_paused = true;
            ctx.debug_step = true;
        }
        "" => {}
        other => log::warn!("orden desconocida del IDE: {other}"),
    }
}

/// Final de cada cuadro: contadores, informe del profiler y limpieza.
fn finish_frame(ctx: &mut Context, frame_time: Duration) {
    if profile::is_enabled() {
        profile::counter("entidades", u64::from(ctx.world.len()));
        if profile::end_frame(frame_time) && ctx.profile_stream {
            use std::io::Write;
            let line = format!("{PROFILE_LINE_PREFIX}{}\n", profile::report().to_json());
            let mut out = std::io::stdout().lock();
            let _ = out.write_all(line.as_bytes()).and_then(|()| out.flush());
        }
    }
    ctx.draw.clear();
    ctx.input.end_frame();
}

/// Lógica de un cuadro, común a la ventana y al modo sin ventana.
fn simulate<G: Game>(ctx: &mut Context, game: &mut G, timestep: &mut FixedTimestep) {
    let logic = profile::zone("lógica");
    // Lógica: pasos fijos (juego + física), luego update y animaciones.
    // En pausa no avanza la simulación (ni se acumula tiempo para después).
    // En la pausa del depurador, "paso" avanza exactamente un paso fijo.
    let stepping = ctx.debug_paused && ctx.debug_step && !ctx.paused;
    let frozen = ctx.paused || (ctx.debug_paused && !stepping);
    let steps = if stepping {
        1
    } else if frozen {
        0
    } else {
        timestep.advance(ctx.time.delta())
    };
    let fixed_dt = timestep.step().as_secs_f32();
    for _ in 0..steps {
        let _z = profile::zone("paso fijo");
        systems::store_previous_transforms(&mut ctx.world);
        {
            let _z = profile::zone("fixed_update");
            game.fixed_update(ctx);
        }
        let _z = profile::zone("física");
        ctx.physics.step(&mut ctx.world, fixed_dt);
    }
    {
        let _z = profile::zone("animaciones");
        if stepping {
            systems::animate_sprites(&mut ctx.world, fixed_dt);
        } else if !frozen {
            systems::animate_sprites(&mut ctx.world, ctx.time.delta_secs());
        }
    }
    {
        let _z = profile::zone("update");
        game.update(ctx);
    }
    ctx.debug_step = false;
    drop(logic);

    // Dibujo: posiciones finales, lo que dibuje el juego y el mundo.
    let _z = profile::zone("dibujo");
    let alpha = timestep.alpha();
    {
        let _z = profile::zone("transformaciones");
        systems::propagate_transforms(&mut ctx.world, alpha);
    }
    {
        let _z = profile::zone("render");
        game.render(ctx, alpha);
    }
    if ctx.draw_world {
        // Solo se anota lo que cae (más o menos) dentro de la cámara.
        let view = ctx.visible_world_rect().expanded(64.0);
        let (space, layer) = (ctx.draw.space(), ctx.draw.layer());
        ctx.draw.set_space(Space::World);
        {
            let _z = profile::zone("mapas");
            systems::draw_tilemaps(&ctx.world, &mut ctx.draw, view);
        }
        {
            let _z = profile::zone("sprites");
            systems::draw_sprites(&ctx.world, &mut ctx.draw, view);
        }
        if ctx.debug_hitboxes {
            systems::draw_debug_colliders(&ctx.world, &mut ctx.draw);
        }
        ctx.draw.set_space(space);
        ctx.draw.set_layer(layer);
    }
    if ctx.show_stats() {
        let window = ctx.window_size();
        crate::stats::draw_overlay(&mut ctx.draw, window);
    }
}

/// Ejecuta un juego sin ventana, cuadro a cuadro. Sirve para pruebas
/// automáticas y herramientas (por ejemplo, comprobar que un script no falla).
///
/// ```ignore
/// let mut sim = Headless::new(Context::headless("assets", 60), MiJuego);
/// sim.start();
/// sim.frames(120, 1.0 / 60.0); // dos segundos de juego
/// ```
pub struct Headless<G: Game> {
    /// Contexto del juego (se puede inspeccionar y modificar entre cuadros).
    pub ctx: Context,
    /// El juego.
    pub game: G,
    timestep: FixedTimestep,
}

impl<G: Game> Headless<G> {
    /// Prepara la simulación (todavía no llama a `start`).
    pub fn new(ctx: Context, game: G) -> Self {
        let timestep = FixedTimestep::from_step(ctx.time.fixed_delta());
        Self {
            ctx,
            game,
            timestep,
        }
    }

    /// Llama a `Game::start`.
    pub fn start(&mut self) {
        self.game.start(&mut self.ctx);
    }

    /// Avanza un cuadro de `delta_secs` segundos.
    ///
    /// Para el profiler, cada cuadro dura lo que tardó de verdad (sin ventana
    /// no hay que esperar a la pantalla).
    pub fn frame(&mut self, delta_secs: f32) {
        let start = Instant::now();
        self.ctx
            .time
            .advance(Duration::from_secs_f32(delta_secs.max(0.0)));
        {
            let _z = profile::zone("assets");
            self.ctx.assets.poll(None, &mut self.ctx.audio);
        }
        simulate(&mut self.ctx, &mut self.game, &mut self.timestep);
        finish_frame(&mut self.ctx, start.elapsed());
    }

    /// Avanza `count` cuadros de `delta_secs` segundos.
    pub fn frames(&mut self, count: u32, delta_secs: f32) {
        for _ in 0..count {
            self.frame(delta_secs);
        }
    }

    /// Aplica una orden como las que manda el IDE (`pausa`, `seguir`, `paso`).
    pub fn command(&mut self, command: &str) {
        apply_command(&mut self.ctx, command);
    }
}

fn window_title(ctx: &Context, show_fps: bool) -> String {
    if show_fps {
        format!(
            "{} — {:.0} FPS ({:.2} ms)",
            ctx.title(),
            ctx.fps(),
            ctx.frame_time_ms()
        )
    } else {
        ctx.title().to_owned()
    }
}

impl<G: Game> ApplicationHandler for App<G> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        match self.create_window(event_loop) {
            Ok((window, renderer)) => {
                let size = window.inner_size();
                self.ctx.window_size = (size.width, size.height);
                self.ctx.renderer = Some(renderer);
                window.request_redraw();
                self.window = Some(window);

                if !self.started {
                    self.started = true;
                    self.game.start(&mut self.ctx);
                }
                self.last_frame = Some(Instant::now());
            }
            Err(e) => {
                log::error!("{e}");
                self.error = Some(e);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => self.shutdown(event_loop),
            WindowEvent::Resized(size) => {
                self.ctx.window_size = (size.width, size.height);
                if let Some(renderer) = self.ctx.renderer.as_mut() {
                    renderer.resize(size.width, size.height);
                }
            }
            WindowEvent::RedrawRequested => self.frame(event_loop),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    match event.state {
                        ElementState::Pressed => self.ctx.input.press_key(code),
                        ElementState::Released => self.ctx.input.release_key(code),
                    }
                }
            }
            WindowEvent::MouseInput { state, button, .. } => match state {
                ElementState::Pressed => self.ctx.input.press_button(button),
                ElementState::Released => self.ctx.input.release_button(button),
            },
            WindowEvent::CursorMoved { position, .. } => {
                self.ctx
                    .input
                    .set_mouse_position(position.x as f32, position.y as f32);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32 / PIXELS_PER_SCROLL_LINE,
                };
                self.ctx.input.add_scroll(lines);
            }
            WindowEvent::Focused(false) => self.ctx.input.release_all(),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        // Pedimos el siguiente cuadro en cuanto se procesan los eventos pendientes.
        if let Some(window) = &self.window {
            window.request_redraw();
        }
    }
}

#[cfg(test)]
mod control_tests {
    use super::*;

    #[derive(Default)]
    struct Counter {
        fixed: u32,
        updates: u32,
    }

    impl Game for Counter {
        fn fixed_update(&mut self, _ctx: &mut Context) {
            self.fixed += 1;
        }
        fn update(&mut self, _ctx: &mut Context) {
            self.updates += 1;
        }
    }

    #[test]
    fn pausa_y_paso_desde_el_ide() {
        let mut sim = Headless::new(Context::headless(".", 60), Counter::default());
        sim.start();
        sim.frames(10, 1.0 / 60.0);
        let running = sim.game.fixed;
        assert!(running >= 9, "corre: {running}");
        sim.command("pausa");
        sim.frames(10, 1.0 / 60.0);
        assert_eq!(sim.game.fixed, running, "en pausa no avanza");
        sim.command("paso");
        sim.frame(1.0 / 60.0);
        assert_eq!(sim.game.fixed, running + 1, "un paso = un paso fijo");
        assert!(sim.ctx.debug_paused && !sim.ctx.debug_step);
        sim.frames(5, 1.0 / 60.0);
        assert_eq!(sim.game.fixed, running + 1);
        sim.command("seguir");
        sim.frames(10, 1.0 / 60.0);
        assert!(sim.game.fixed >= running + 10);
        assert_eq!(sim.game.updates, 36, "update se llama siempre");
    }
}
