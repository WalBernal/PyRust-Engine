//! Sprites — prueba de rendimiento de la Etapa 1.
//!
//! Miles de sprites animados rebotando. Usa una textura generada por código
//! (una hoja de sprites de 8 cuadros), [`SpriteSheet`] y [`Animation`]. Sirve
//! para comprobar que el *batching* agrupa todo en muy pocas llamadas de dibujo.
//!
//! | Tecla   | Acción                                    |
//! |---------|-------------------------------------------|
//! | ↑ / ↓   | Duplicar / dividir entre dos los sprites  |
//! | V       | Activar / desactivar vsync                |
//! | F12     | Captura en `capturas/sprites.png`         |
//! | Esc     | Salir                                     |
//!
//! El número inicial se puede elegir con la variable de entorno `SPRITES`.

use std::f32::consts::TAU;

use motor::prelude::*;

const FRAME: u32 = 32;
const FRAMES: u32 = 8;
const SPRITE_SIZE: f32 = 24.0;
const MAX_SPRITES: usize = 1 << 20;

struct Bouncer {
    pos: Vec2,
    vel: Vec2,
    phase: f32,
    tint: Color,
}

struct Sprites {
    sheet: Option<SpriteSheet>,
    animation: Animation,
    bouncers: Vec<Bouncer>,
    initial: usize,
    rng: u32,
}

impl Sprites {
    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng as f32 / u32::MAX as f32
    }

    fn resize_population(&mut self, target: usize, area: Vec2) {
        let target = target.clamp(1, MAX_SPRITES);
        while self.bouncers.len() < target {
            let pos = (vec2(self.random(), self.random()) - 0.5) * area;
            let angle = self.random() * TAU;
            let speed = 60.0 + self.random() * 240.0;
            let bouncer = Bouncer {
                pos,
                vel: vec2(angle.cos(), angle.sin()) * speed,
                phase: self.random() * 10.0,
                tint: Color::hsv(self.random() * 360.0, 0.35, 1.0),
            };
            self.bouncers.push(bouncer);
        }
        self.bouncers.truncate(target);
        log::info!("{} sprites", self.bouncers.len());
    }
}

/// Genera una hoja de 8 cuadros de 32×32: una gema que gira (un brillo que da la vuelta).
fn generate_sheet() -> (u32, u32, Vec<u8>) {
    let (w, h) = (FRAME * FRAMES, FRAME);
    let mut pixels = vec![0u8; (w * h * 4) as usize];
    let c = FRAME as f32 / 2.0;
    for frame in 0..FRAMES {
        let angle = frame as f32 / FRAMES as f32 * TAU;
        let highlight = vec2(angle.cos(), angle.sin()) * 6.0;
        for y in 0..FRAME {
            for x in 0..FRAME {
                let p = vec2(x as f32 + 0.5 - c, y as f32 + 0.5 - c);
                // Rombo: |x| + |y| < radio.
                let d = p.x.abs() + p.y.abs();
                let coverage = (13.0 - d).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                let shine = (1.0 - (p - highlight).length() / 14.0).clamp(0.0, 1.0);
                let base = 0.45 + 0.55 * shine;
                let i = (((y * w) + frame * FRAME + x) * 4) as usize;
                pixels[i] = (base * 255.0) as u8;
                pixels[i + 1] = (base * 255.0) as u8;
                pixels[i + 2] = 255;
                pixels[i + 3] = (coverage * 255.0) as u8;
            }
        }
    }
    (w, h, pixels)
}

impl Game for Sprites {
    fn start(&mut self, ctx: &mut Context) {
        ctx.clear_color = Color::srgb_u8(10, 12, 20);
        let (w, h, pixels) = generate_sheet();
        match ctx.create_texture(w, h, &pixels, TextureFilter::Linear) {
            Ok(texture) => self.sheet = Some(SpriteSheet::new(texture, (w, h), FRAME, FRAME)),
            Err(e) => log::error!("no se pudo crear la textura: {e}"),
        }
        let area = ctx.visible_world_size();
        self.resize_population(self.initial, area);
    }

    fn fixed_update(&mut self, ctx: &mut Context) {
        let dt = ctx.time.fixed_delta_secs();
        let half = ctx.visible_world_size() / 2.0;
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

    fn update(&mut self, ctx: &mut Context) {
        if ctx.input.key_pressed(KeyCode::Escape) {
            ctx.exit();
            return;
        }
        let area = ctx.visible_world_size();
        if ctx.input.key_pressed(KeyCode::ArrowUp) {
            self.resize_population(self.bouncers.len() * 2, area);
        }
        if ctx.input.key_pressed(KeyCode::ArrowDown) {
            self.resize_population(self.bouncers.len() / 2, area);
        }
        if ctx.input.key_pressed(KeyCode::KeyV) {
            let vsync = !ctx.vsync();
            ctx.set_vsync(vsync);
        }
        if ctx.input.key_pressed(KeyCode::F12) {
            ctx.screenshot("capturas/sprites.png");
        }
    }

    fn render(&mut self, ctx: &mut Context, _alpha: f32) {
        let Some(sheet) = self.sheet else {
            return;
        };
        let t = ctx.time.elapsed_secs() as f32;
        for b in &self.bouncers {
            let frame = self.animation.frame_at(t + b.phase);
            ctx.draw.sprite(
                sheet
                    .sprite(frame)
                    .at(b.pos)
                    .size(Vec2::splat(SPRITE_SIZE))
                    .color(b.tint),
            );
        }

        let stats = ctx.render_stats();
        let info = format!(
            "{} sprites · {:.0} FPS ({:.2} ms) · {} llamadas de dibujo · vsync {} · ↑/↓ cantidad · V vsync",
            self.bouncers.len(),
            ctx.fps(),
            ctx.frame_time_ms(),
            stats.draw_calls,
            if ctx.vsync() { "sí" } else { "no" },
        );
        ctx.draw.set_space(Space::Screen);
        let (w, _) = ctx.window_size();
        ctx.draw.rect(
            vec2(w as f32 / 2.0, 18.0),
            vec2(w as f32, 36.0),
            Color::BLACK.with_alpha(0.7),
        );
        ctx.draw.text(
            Text::new(info)
                .at(vec2(12.0, 8.0))
                .size(18.0)
                .anchor(Anchor::TopLeft),
        );
    }
}

fn main() -> Result<(), RunError> {
    let initial = std::env::var("SPRITES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(10_000);
    let config = AppConfig::new("Motor — Sprites")
        .with_size(1280, 720)
        .with_vsync(false);
    run(
        config,
        Sprites {
            sheet: None,
            animation: Animation::looping(0, FRAMES, 12.0),
            bouncers: Vec::new(),
            initial,
            rng: 0x2545_F491,
        },
    )
}
