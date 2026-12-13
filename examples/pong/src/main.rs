//! Pong — hito de la Etapa 1.
//!
//! Muestra: cámara con resolución virtual (`Camera2D::fit`), formas, texto,
//! colisiones con [`Rect`], lógica en paso fijo e interpolación al dibujar.
//!
//! | Tecla        | Acción                                       |
//! |--------------|----------------------------------------------|
//! | W / S        | Mover la pala izquierda                      |
//! | ↑ / ↓        | Mover la pala derecha (modo dos jugadores)   |
//! | 2            | Alternar entre 1 jugador (contra la CPU) y 2 |
//! | P            | Pausa                                        |
//! | Espacio      | Jugar otra vez al terminar                   |
//! | F12          | Guardar captura en `capturas/pong.png`       |
//! | Esc          | Salir                                        |

use std::f32::consts::PI;

use motor::prelude::*;

/// Tamaño del campo (resolución virtual).
const FIELD: Vec2 = Vec2::new(800.0, 450.0);
const PADDLE_SIZE: Vec2 = Vec2::new(14.0, 80.0);
const PADDLE_X: f32 = FIELD.x / 2.0 - 40.0;
const PADDLE_SPEED: f32 = 420.0;
/// La CPU se mueve algo más lento que un humano para que se le pueda ganar.
const CPU_SPEED_FACTOR: f32 = 0.82;
const BALL_RADIUS: f32 = 8.0;
const BALL_START_SPEED: f32 = 380.0;
const BALL_MAX_SPEED: f32 = 900.0;
const BALL_SPEEDUP: f32 = 1.06;
/// Ángulo máximo de rebote en la pala (al golpear con el borde).
const MAX_BOUNCE_ANGLE: f32 = PI / 3.0;
const SERVE_DELAY: f32 = 1.0;
const WINNING_SCORE: u32 = 7;

const COLOR_FIELD: Color = Color::linear_rgba(0.012, 0.016, 0.03, 1.0);
const COLOR_LINE: Color = Color::linear_rgba(1.0, 1.0, 1.0, 0.25);

/// Algo que se mueve: guardamos la posición del paso anterior para interpolar.
#[derive(Clone, Copy)]
struct Body {
    pos: Vec2,
    prev: Vec2,
}

impl Body {
    fn new(pos: Vec2) -> Self {
        Self { pos, prev: pos }
    }

    /// Mueve sin interpolar (teletransporte).
    fn teleport(&mut self, pos: Vec2) {
        self.pos = pos;
        self.prev = pos;
    }

    fn interpolated(&self, alpha: f32) -> Vec2 {
        self.prev.lerp(self.pos, alpha)
    }
}

enum State {
    /// Esperando para sacar hacia `direction` (-1 izquierda, +1 derecha).
    Serving {
        timer: f32,
        direction: f32,
    },
    Playing,
    Won {
        player: usize,
    },
}

struct Pong {
    paddles: [Body; 2],
    ball: Body,
    ball_velocity: Vec2,
    scores: [u32; 2],
    state: State,
    two_players: bool,
    paused: bool,
    rng: u32,
}

impl Pong {
    fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(1, |d| d.subsec_nanos() | 1);
        Self {
            paddles: [
                Body::new(vec2(-PADDLE_X, 0.0)),
                Body::new(vec2(PADDLE_X, 0.0)),
            ],
            ball: Body::new(Vec2::ZERO),
            ball_velocity: Vec2::ZERO,
            scores: [0, 0],
            state: State::Serving {
                timer: SERVE_DELAY,
                direction: 1.0,
            },
            two_players: false,
            paused: false,
            rng: seed,
        }
    }

    /// Número pseudoaleatorio entre -1 y 1 (xorshift: rápido y suficiente para un juego).
    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn restart(&mut self) {
        self.scores = [0, 0];
        self.ball.teleport(Vec2::ZERO);
        self.state = State::Serving {
            timer: SERVE_DELAY,
            direction: if self.random() > 0.0 { 1.0 } else { -1.0 },
        };
    }

    fn move_paddles(&mut self, ctx: &Context) {
        let dt = ctx.time.fixed_delta_secs();
        let left = ctx.input.axis(KeyCode::KeyS, KeyCode::KeyW);
        let right = if self.two_players {
            ctx.input.axis(KeyCode::ArrowDown, KeyCode::ArrowUp)
        } else {
            self.cpu_input()
        };
        let limit = FIELD.y / 2.0 - PADDLE_SIZE.y / 2.0;
        for (paddle, input) in self.paddles.iter_mut().zip([left, right]) {
            paddle.prev = paddle.pos;
            paddle.pos.y = (paddle.pos.y + input * PADDLE_SPEED * dt).clamp(-limit, limit);
        }
    }

    /// "Inteligencia" de la CPU: sigue a la pelota cuando viene hacia ella.
    fn cpu_input(&self) -> f32 {
        let paddle = self.paddles[1].pos;
        let target = if self.ball_velocity.x > 0.0 {
            self.ball.pos.y
        } else {
            0.0
        };
        ((target - paddle.y) / 24.0).clamp(-1.0, 1.0) * CPU_SPEED_FACTOR
    }

    fn update_ball(&mut self, dt: f32) {
        self.ball.prev = self.ball.pos;
        self.ball.pos += self.ball_velocity * dt;

        // Paredes de arriba y abajo.
        let top = FIELD.y / 2.0 - BALL_RADIUS;
        if self.ball.pos.y > top {
            self.ball.pos.y = top;
            self.ball_velocity.y = -self.ball_velocity.y.abs();
        } else if self.ball.pos.y < -top {
            self.ball.pos.y = -top;
            self.ball_velocity.y = self.ball_velocity.y.abs();
        }

        // Palas.
        let ball_rect = Rect::from_center_size(self.ball.pos, Vec2::splat(BALL_RADIUS * 2.0));
        for (i, paddle) in self.paddles.iter().enumerate() {
            // +1 si la pala devuelve la pelota hacia la derecha (pala izquierda).
            let direction = if i == 0 { 1.0 } else { -1.0 };
            let approaching = self.ball_velocity.x * direction < 0.0;
            let paddle_rect = Rect::from_center_size(paddle.pos, PADDLE_SIZE);
            if approaching && ball_rect.intersects(&paddle_rect) {
                // Cuanto más lejos del centro de la pala, más inclinado el rebote.
                let offset =
                    ((self.ball.pos.y - paddle.pos.y) / (PADDLE_SIZE.y / 2.0)).clamp(-1.0, 1.0);
                let angle = offset * MAX_BOUNCE_ANGLE;
                let speed = (self.ball_velocity.length() * BALL_SPEEDUP).min(BALL_MAX_SPEED);
                self.ball_velocity = vec2(direction * angle.cos(), angle.sin()) * speed;
                self.ball.pos.x = paddle.pos.x + direction * (PADDLE_SIZE.x / 2.0 + BALL_RADIUS);
            }
        }

        // ¿Punto?
        let out = FIELD.x / 2.0 + BALL_RADIUS;
        let scorer = if self.ball.pos.x < -out {
            Some(1)
        } else if self.ball.pos.x > out {
            Some(0)
        } else {
            None
        };
        if let Some(player) = scorer {
            self.scores[player] += 1;
            self.ball.teleport(Vec2::ZERO);
            self.ball_velocity = Vec2::ZERO;
            self.state = if self.scores[player] >= WINNING_SCORE {
                log::info!("gana el jugador {}", player + 1);
                State::Won { player }
            } else {
                // Saca hacia quien perdió el punto.
                let direction = if player == 0 { 1.0 } else { -1.0 };
                State::Serving {
                    timer: SERVE_DELAY,
                    direction,
                }
            };
        }
    }

    fn draw_hud(&self, ctx: &mut Context) {
        // Interfaz en coordenadas de pantalla: no le afecta la cámara.
        let stats = ctx.render_stats();
        let info = format!(
            "{:.0} FPS · {} cuadriláteros · {} llamadas de dibujo",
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
}

impl Game for Pong {
    fn start(&mut self, ctx: &mut Context) {
        ctx.clear_color = Color::BLACK;
        log::info!("W/S mueve la pala · 2 = dos jugadores · P = pausa · Esc = salir");
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        if self.paused {
            return;
        }
        let dt = ctx.time.fixed_delta_secs();
        self.move_paddles(ctx);

        match &mut self.state {
            State::Serving { timer, direction } => {
                *timer -= dt;
                if *timer <= 0.0 {
                    let direction = *direction;
                    let angle = self.random() * PI / 6.0;
                    self.ball_velocity =
                        vec2(direction * angle.cos(), angle.sin()) * BALL_START_SPEED;
                    self.state = State::Playing;
                }
                self.ball.teleport(Vec2::ZERO);
            }
            State::Playing => self.update_ball(dt),
            State::Won { .. } => self.ball.teleport(Vec2::ZERO),
        }
    }

    fn update(&mut self, ctx: &mut Context) {
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.exit();
            return;
        }
        if ctx.input.key_pressed(KeyCode::KeyP) {
            self.paused = !self.paused;
        }
        if ctx.input.key_pressed(KeyCode::Digit2) {
            self.two_players = !self.two_players;
            log::info!(
                "modo: {}",
                if self.two_players {
                    "2 jugadores"
                } else {
                    "contra la CPU"
                }
            );
        }
        if ctx.input.key_pressed(KeyCode::Space) && matches!(self.state, State::Won { .. }) {
            self.restart();
        }
        if ctx.input.key_pressed(KeyCode::F12) {
            ctx.screenshot("capturas/pong.png");
        }
    }

    fn render(&mut self, ctx: &mut Context, alpha: f32) {
        let draw = &mut ctx.draw;

        // Campo y línea central discontinua.
        draw.rect(Vec2::ZERO, FIELD, COLOR_FIELD);
        let dashes = 14;
        let step = FIELD.y / dashes as f32;
        for i in 0..dashes {
            let y = -FIELD.y / 2.0 + step * (i as f32 + 0.5);
            draw.rect(vec2(0.0, y), vec2(4.0, step * 0.55), COLOR_LINE);
        }

        // Marcador.
        for (i, x) in [-FIELD.x / 4.0, FIELD.x / 4.0].into_iter().enumerate() {
            draw.text(
                Text::new(self.scores[i].to_string())
                    .at(vec2(x, FIELD.y / 2.0 - 20.0))
                    .size(72.0)
                    .anchor(Anchor::Top)
                    .color(Color::WHITE.with_alpha(0.8)),
            );
        }

        // Palas y pelota, interpoladas entre el paso anterior y el actual.
        for paddle in &self.paddles {
            draw.rect(paddle.interpolated(alpha), PADDLE_SIZE, Color::WHITE);
        }
        if !matches!(self.state, State::Won { .. }) {
            draw.circle(
                self.ball.interpolated(alpha),
                BALL_RADIUS,
                Color::srgb_u8(255, 214, 92),
            );
        }

        // Mensajes.
        let subtitle = |draw: &mut motor::render::DrawList, msg: &str| {
            draw.text(
                Text::new(msg)
                    .at(vec2(0.0, -FIELD.y / 2.0 + 28.0))
                    .size(20.0)
                    .anchor(Anchor::Bottom)
                    .color(Color::WHITE.with_alpha(0.6)),
            );
        };
        match self.state {
            State::Won { player } => {
                draw.text(
                    Text::new(format!("¡Gana el jugador {}!", player + 1))
                        .at(vec2(0.0, 10.0))
                        .size(48.0),
                );
                subtitle(draw, "Espacio para jugar otra vez");
            }
            State::Serving { .. } if self.scores == [0, 0] => {
                let modo = if self.two_players {
                    "W/S y ↑/↓ para mover · 2 = contra la CPU"
                } else {
                    "W/S para mover · 2 = dos jugadores · P = pausa"
                };
                subtitle(draw, modo);
            }
            _ => {}
        }
        if self.paused {
            draw.rect(Vec2::ZERO, FIELD, Color::BLACK.with_alpha(0.5));
            draw.text(Text::new("PAUSA").size(56.0));
        }

        self.draw_hud(ctx);
    }
}

fn main() -> Result<(), RunError> {
    let config = AppConfig::new("Motor — Pong")
        .with_size(1280, 720)
        .with_camera(Camera2D::fit(FIELD.x + 40.0, FIELD.y + 40.0));
    run(config, Pong::new())
}
