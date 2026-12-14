//! Breakout — hito de la Etapa 1.
//!
//! Muestra: muchos objetos con colisiones AABB y respuesta por eje mínimo
//! ([`Rect::penetration`]), partículas, control con ratón o teclado, capas de
//! dibujo y una vista de depuración con contornos.
//!
//! | Control            | Acción                                  |
//! |--------------------|-----------------------------------------|
//! | Ratón / A-D / ←-→  | Mover la pala                           |
//! | Espacio / clic     | Lanzar la pelota · reintentar           |
//! | F3                 | Vista de depuración (cajas de colisión y panel de rendimiento del motor) |
//! | M                  | Modo demo (la CPU juega sola)           |
//! | P                  | Pausa                                   |
//! | F12                | Captura en `capturas/breakout.png`      |
//! | Esc                | Salir                                   |

use std::f32::consts::PI;

use motor::prelude::*;

const FIELD: Vec2 = Vec2::new(800.0, 600.0);
const COLUMNS: usize = 10;
const ROWS: usize = 6;
const BRICK_SIZE: Vec2 = Vec2::new(70.0, 24.0);
const BRICK_GAP: f32 = 6.0;
const BRICKS_TOP: f32 = FIELD.y / 2.0 - 90.0;

const PADDLE_SIZE: Vec2 = Vec2::new(110.0, 16.0);
const PADDLE_Y: f32 = -FIELD.y / 2.0 + 40.0;
const PADDLE_SPEED: f32 = 650.0;

const BALL_RADIUS: f32 = 8.0;
const BALL_START_SPEED: f32 = 420.0;
const BALL_MAX_SPEED: f32 = 720.0;
/// Ángulo máximo respecto a la vertical al rebotar en el borde de la pala.
const MAX_BOUNCE_ANGLE: f32 = PI / 3.0;
const LIVES: u32 = 3;
const GRAVITY: f32 = -900.0;

const LAYER_PARTICLES: i32 = 1;
const LAYER_DEBUG: i32 = 10;

#[derive(Clone, Copy)]
struct Brick {
    rect: Rect,
    color: Color,
    points: u32,
    alive: bool,
}

struct Particle {
    pos: Vec2,
    vel: Vec2,
    rotation: f32,
    spin: f32,
    life: f32,
    color: Color,
}

#[derive(PartialEq, Eq)]
enum State {
    /// La pelota descansa sobre la pala hasta que se lanza.
    Ready,
    Playing,
    GameOver,
    Won,
}

struct Breakout {
    bricks: Vec<Brick>,
    particles: Vec<Particle>,
    paddle_x: f32,
    paddle_prev: f32,
    ball: Vec2,
    ball_prev: Vec2,
    ball_velocity: Vec2,
    score: u32,
    lives: u32,
    state: State,
    paused: bool,
    debug: bool,
    demo: bool,
    mouse_target: Option<f32>,
    last_mouse: (f32, f32),
    rng: u32,
}

impl Breakout {
    fn new() -> Self {
        let mut game = Self {
            bricks: Vec::new(),
            particles: Vec::new(),
            paddle_x: 0.0,
            paddle_prev: 0.0,
            ball: Vec2::ZERO,
            ball_prev: Vec2::ZERO,
            ball_velocity: Vec2::ZERO,
            score: 0,
            lives: LIVES,
            state: State::Ready,
            paused: false,
            debug: false,
            demo: false,
            mouse_target: None,
            last_mouse: (0.0, 0.0),
            rng: 0x9E37_79B9,
        };
        game.reset();
        game
    }

    fn reset(&mut self) {
        self.bricks.clear();
        let total_width = COLUMNS as f32 * BRICK_SIZE.x + (COLUMNS - 1) as f32 * BRICK_GAP;
        for row in 0..ROWS {
            for col in 0..COLUMNS {
                let x = -total_width / 2.0
                    + BRICK_SIZE.x / 2.0
                    + col as f32 * (BRICK_SIZE.x + BRICK_GAP);
                let y = BRICKS_TOP - row as f32 * (BRICK_SIZE.y + BRICK_GAP);
                self.bricks.push(Brick {
                    rect: Rect::from_center_size(vec2(x, y), BRICK_SIZE),
                    // Un tono por fila, del rojo (arriba) al azul (abajo).
                    color: Color::hsv(row as f32 * 42.0, 0.65, 0.95),
                    // Las filas de arriba valen más.
                    points: (ROWS - row) as u32 * 10,
                    alive: true,
                });
            }
        }
        self.particles.clear();
        self.score = 0;
        self.lives = LIVES;
        self.state = State::Ready;
    }

    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f32 / u32::MAX as f32
    }

    fn launch(&mut self) {
        let angle = (self.random() - 0.5) * PI / 3.0;
        self.ball_velocity = vec2(angle.sin(), angle.cos()) * BALL_START_SPEED;
        self.state = State::Playing;
    }

    fn rest_ball_on_paddle(&mut self) {
        self.ball = vec2(
            self.paddle_x,
            PADDLE_Y + PADDLE_SIZE.y / 2.0 + BALL_RADIUS + 1.0,
        );
        self.ball_prev = vec2(self.paddle_prev, self.ball.y);
    }

    fn move_paddle(&mut self, ctx: &Context) {
        let dt = ctx.time.fixed_delta_secs();
        let keys = (ctx.input.axis(KeyCode::KeyA, KeyCode::KeyD)
            + ctx.input.axis(KeyCode::ArrowLeft, KeyCode::ArrowRight))
        .clamp(-1.0, 1.0);

        self.paddle_prev = self.paddle_x;
        if keys != 0.0 {
            self.mouse_target = None;
            self.paddle_x += keys * PADDLE_SPEED * dt;
        } else if let Some(target) = self.mouse_target {
            self.paddle_x = target;
        }
        let limit = FIELD.x / 2.0 - PADDLE_SIZE.x / 2.0;
        self.paddle_x = self.paddle_x.clamp(-limit, limit);
    }

    fn update_ball(&mut self, dt: f32) {
        self.ball_prev = self.ball;
        self.ball += self.ball_velocity * dt;

        // Paredes.
        let half = FIELD / 2.0 - Vec2::splat(BALL_RADIUS);
        if self.ball.x.abs() > half.x {
            self.ball.x = self.ball.x.clamp(-half.x, half.x);
            self.ball_velocity.x = -self.ball_velocity.x;
        }
        if self.ball.y > half.y {
            self.ball.y = half.y;
            self.ball_velocity.y = -self.ball_velocity.y.abs();
        }

        // ¿Se cayó?
        if self.ball.y < -FIELD.y / 2.0 - BALL_RADIUS * 2.0 {
            self.lives -= 1;
            self.state = if self.lives == 0 {
                State::GameOver
            } else {
                State::Ready
            };
            return;
        }

        let ball_rect = Rect::from_center_size(self.ball, Vec2::splat(BALL_RADIUS * 2.0));

        // Pala: el ángulo de salida depende de dónde golpee.
        let paddle_rect = self.paddle_rect(self.paddle_x);
        if self.ball_velocity.y < 0.0 && ball_rect.intersects(&paddle_rect) {
            let offset = ((self.ball.x - self.paddle_x) / (PADDLE_SIZE.x / 2.0)).clamp(-1.0, 1.0);
            let angle = offset * MAX_BOUNCE_ANGLE;
            let speed = self.ball_velocity.length();
            self.ball_velocity = vec2(angle.sin(), angle.cos()) * speed;
            self.ball.y = paddle_rect.max.y + BALL_RADIUS;
        }

        // Ladrillos: como mucho uno por paso, rebotando por el eje de menor penetración.
        let hit = self
            .bricks
            .iter()
            .position(|b| b.alive && ball_rect.intersects(&b.rect));
        if let Some(index) = hit {
            let brick = self.bricks[index];
            if let Some(push) = ball_rect.penetration(&brick.rect) {
                self.ball += push;
                if push.x != 0.0 {
                    self.ball_velocity.x = self.ball_velocity.x.abs() * push.x.signum();
                } else {
                    self.ball_velocity.y = self.ball_velocity.y.abs() * push.y.signum();
                }
            }
            self.bricks[index].alive = false;
            self.score += brick.points;
            let speed = (self.ball_velocity.length() * 1.02).min(BALL_MAX_SPEED);
            self.ball_velocity = self.ball_velocity.normalize_or_zero() * speed;
            self.explode(brick);
            if self.bricks.iter().all(|b| !b.alive) {
                self.state = State::Won;
            }
        }
    }

    fn explode(&mut self, brick: Brick) {
        for _ in 0..14 {
            let angle = self.random() * 2.0 * PI;
            let speed = 80.0 + self.random() * 220.0;
            let pos = brick.rect.center()
                + vec2(
                    (self.random() - 0.5) * BRICK_SIZE.x,
                    (self.random() - 0.5) * BRICK_SIZE.y,
                );
            let particle = Particle {
                pos,
                vel: vec2(angle.cos(), angle.sin()) * speed + vec2(0.0, 120.0),
                rotation: self.random() * PI,
                spin: (self.random() - 0.5) * 12.0,
                life: 0.6 + self.random() * 0.5,
                color: brick.color,
            };
            self.particles.push(particle);
        }
    }

    fn update_particles(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.vel.y += GRAVITY * dt;
            p.pos += p.vel * dt;
            p.rotation += p.spin * dt;
            p.life -= dt;
        }
        self.particles.retain(|p| p.life > 0.0);
    }

    fn paddle_rect(&self, x: f32) -> Rect {
        Rect::from_center_size(vec2(x, PADDLE_Y), PADDLE_SIZE)
    }

    fn draw_field(&self, draw: &mut motor::render::DrawList) {
        draw.rect(Vec2::ZERO, FIELD, Color::srgb_u8(16, 18, 32));
        draw.rect_outline(
            Vec2::ZERO,
            FIELD + Vec2::splat(8.0),
            4.0,
            Color::srgb_u8(70, 76, 110),
        );
    }

    fn draw_hud(&self, ctx: &mut Context) {
        let draw = &mut ctx.draw;
        let top = FIELD.y / 2.0 - 18.0;
        draw.text(
            Text::new(format!("Puntos  {}", self.score))
                .at(vec2(-FIELD.x / 2.0 + 20.0, top))
                .size(26.0)
                .anchor(Anchor::TopLeft),
        );
        // Vidas como círculos.
        for i in 0..self.lives {
            let x = FIELD.x / 2.0 - 30.0 - i as f32 * 26.0;
            draw.circle(vec2(x, top - 15.0), 8.0, Color::srgb_u8(255, 214, 92));
        }

        let stats = ctx.render_stats();
        let info = format!(
            "{:.0} FPS · {} cuadriláteros · {} llamadas de dibujo · F3 depuración",
            ctx.fps(),
            stats.quads,
            stats.draw_calls
        );
        ctx.draw.set_space(Space::Screen);
        ctx.draw.text(
            Text::new(info)
                .at(vec2(12.0, 10.0))
                .size(16.0)
                .anchor(Anchor::TopLeft)
                .color(Color::WHITE.with_alpha(0.5)),
        );
        ctx.draw.set_space(Space::World);
    }

    fn draw_message(draw: &mut motor::render::DrawList, title: &str, subtitle: &str) {
        draw.text(Text::new(title).at(vec2(0.0, -40.0)).size(52.0));
        draw.text(
            Text::new(subtitle)
                .at(vec2(0.0, -90.0))
                .size(22.0)
                .color(Color::WHITE.with_alpha(0.7)),
        );
    }
}

impl Game for Breakout {
    fn start(&mut self, ctx: &mut Context) {
        ctx.clear_color = Color::srgb_u8(6, 6, 12);
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.subsec_nanos() | 1);
        self.rng ^= seed;
        self.demo = std::env::var_os("BREAKOUT_DEMO").is_some();
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        if self.paused {
            return;
        }
        let dt = ctx.time.fixed_delta_secs();
        if self.demo {
            // Modo demo: la pala sigue a la pelota con un pequeño desvío para variar el ángulo.
            self.mouse_target = Some(self.ball.x - 18.0);
        }
        self.move_paddle(ctx);
        match self.state {
            State::Ready if self.demo => {
                self.rest_ball_on_paddle();
                self.launch();
            }
            State::Ready => self.rest_ball_on_paddle(),
            State::Playing => self.update_ball(dt),
            State::GameOver | State::Won if self.demo => self.reset(),
            State::GameOver | State::Won => {}
        }
        self.update_particles(dt);
    }

    fn update(&mut self, ctx: &mut Context) {
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.exit();
            return;
        }
        if ctx.input.key_pressed(KeyCode::KeyP) {
            self.paused = !self.paused;
        }
        if ctx.input.key_pressed(KeyCode::F3) {
            self.debug = !self.debug;
        }
        if ctx.input.key_pressed(KeyCode::F12) {
            ctx.screenshot("capturas/breakout.png");
        }
        if ctx.input.key_pressed(KeyCode::KeyM) {
            self.demo = !self.demo;
            log::info!(
                "modo demo {}",
                if self.demo { "activado" } else { "desactivado" }
            );
        }

        // El ratón manda en cuanto se mueve.
        let mouse = ctx.input.mouse_position();
        if mouse != self.last_mouse {
            self.last_mouse = mouse;
            self.mouse_target = Some(ctx.mouse_world().x);
        }

        let action =
            ctx.input.key_pressed(KeyCode::Space) || ctx.input.mouse_pressed(MouseButton::Left);
        if action && !self.paused {
            match self.state {
                State::Ready => self.launch(),
                State::GameOver | State::Won => self.reset(),
                State::Playing => {}
            }
        }
    }

    fn render(&mut self, ctx: &mut Context, alpha: f32) {
        let draw = &mut ctx.draw;
        self.draw_field(draw);

        for brick in self.bricks.iter().filter(|b| b.alive) {
            let center = brick.rect.center();
            draw.rect(center, BRICK_SIZE, brick.color);
            // Brillo en el borde superior para dar volumen.
            draw.rect(
                center + vec2(0.0, BRICK_SIZE.y / 2.0 - 2.0),
                vec2(BRICK_SIZE.x, 4.0),
                Color::WHITE.with_alpha(0.25),
            );
        }

        // Pala con extremos redondeados: un rectángulo y dos círculos.
        let paddle_x = self.paddle_prev + (self.paddle_x - self.paddle_prev) * alpha;
        let paddle_color = Color::srgb_u8(230, 232, 245);
        let r = PADDLE_SIZE.y / 2.0;
        draw.rect(
            vec2(paddle_x, PADDLE_Y),
            vec2(PADDLE_SIZE.x - 2.0 * r, PADDLE_SIZE.y),
            paddle_color,
        );
        for side in [-1.0, 1.0] {
            draw.circle(
                vec2(paddle_x + side * (PADDLE_SIZE.x / 2.0 - r), PADDLE_Y),
                r,
                paddle_color,
            );
        }

        if matches!(self.state, State::Ready | State::Playing) {
            let ball = self.ball_prev.lerp(self.ball, alpha);
            draw.circle(ball, BALL_RADIUS, Color::srgb_u8(255, 214, 92));
        }

        draw.set_layer(LAYER_PARTICLES);
        for p in &self.particles {
            let fade = p.life.clamp(0.0, 1.0);
            draw.rect_rotated(
                p.pos,
                Vec2::splat(6.0),
                p.rotation,
                p.color.with_alpha(fade),
            );
        }
        draw.set_layer(0);

        match self.state {
            State::Ready if self.score == 0 && self.lives == LIVES => {
                Self::draw_message(
                    draw,
                    "Breakout",
                    "Espacio o clic para lanzar · ratón o A/D para mover",
                );
            }
            State::Ready => Self::draw_message(draw, "", "Espacio o clic para lanzar"),
            State::GameOver => {
                Self::draw_message(draw, "Fin del juego", "Espacio o clic para reintentar")
            }
            State::Won => {
                Self::draw_message(draw, "¡Ganaste!", "Espacio o clic para jugar otra vez")
            }
            State::Playing => {}
        }
        if self.paused {
            draw.rect(Vec2::ZERO, FIELD, Color::BLACK.with_alpha(0.5));
            draw.text(Text::new("PAUSA").size(56.0));
        }

        if self.debug {
            // Depuración: cajas de colisión por encima de todo.
            draw.set_layer(LAYER_DEBUG);
            let green = Color::GREEN.with_alpha(0.8);
            for brick in self.bricks.iter().filter(|b| b.alive) {
                draw.rect_outline(brick.rect.center(), brick.rect.size(), 1.0, green);
            }
            let paddle = self.paddle_rect(self.paddle_x);
            draw.rect_outline(paddle.center(), paddle.size(), 1.0, Color::RED);
            draw.rect_outline(self.ball, Vec2::splat(BALL_RADIUS * 2.0), 1.0, Color::RED);
            draw.line(
                self.ball,
                self.ball + self.ball_velocity * 0.15,
                2.0,
                Color::RED,
            );
            draw.set_layer(0);
        }

        self.draw_hud(ctx);
    }
}

fn main() -> Result<(), RunError> {
    let config = AppConfig::new("Motor — Breakout")
        .with_size(960, 720)
        .with_camera(Camera2D::fit(FIELD.x + 40.0, FIELD.y + 40.0));
    run(config, Breakout::new())
}
