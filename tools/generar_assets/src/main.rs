//! Genera por código los assets de los ejemplos (plataformas y mazmorra): *pixel art* en PNG
//! y efectos de sonido y música en WAV (síntesis tipo "chiptune").
//!
//! Así el repositorio no depende de recursos de terceros y los alumnos pueden
//! ver cómo se construye una imagen píxel a píxel o un sonido muestra a muestra.
//!
//! ```text
//! cargo run -p generar_assets                          # los dos ejemplos
//! cargo run -p generar_assets -- plataformas [carpeta] # solo examples/plataformas/assets
//! cargo run -p generar_assets -- mazmorra [carpeta]    # solo examples/mazmorra
//! cargo run -p generar_assets -- plantilla [carpeta]   # imágenes de `motor new`
//! ```

use std::f32::consts::{PI, TAU};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

mod mazmorra;
mod plantilla;

fn main() -> io::Result<()> {
    let examples = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples"));
    let template = PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../crates/motor_cli/plantilla/imagenes"
    ));
    let mut args = std::env::args().skip(1);
    let which = args.next().unwrap_or_else(|| "todo".to_owned());
    let dir = args.next().map(PathBuf::from);
    match which.as_str() {
        "plataformas" => plataformas(&dir.unwrap_or_else(|| examples.join("plataformas/assets"))),
        "mazmorra" => generar_mazmorra(&dir.unwrap_or_else(|| examples.join("mazmorra"))),
        "plantilla" => plantilla::generar(&dir.unwrap_or(template)),
        "todo" => {
            plataformas(&examples.join("plataformas/assets"))?;
            generar_mazmorra(&examples.join("mazmorra"))?;
            plantilla::generar(&template)
        }
        other => Err(io::Error::other(format!(
            "ejemplo desconocido '{other}' (usa plataformas, mazmorra, plantilla o todo)"
        ))),
    }
}

fn generar_mazmorra(out: &Path) -> io::Result<()> {
    mazmorra::generar(out)?;
    println!("assets de la mazmorra generados en {}", out.display());
    Ok(())
}

fn plataformas(out: &Path) -> io::Result<()> {
    fs::create_dir_all(out.join("imagenes"))?;
    fs::create_dir_all(out.join("sonidos"))?;

    let img = |name: &str| out.join("imagenes").join(name);
    tiles().save(&img("tiles.png"))?;
    jugador().save(&img("jugador.png"))?;
    moneda().save(&img("moneda.png"))?;
    pinchos().save(&img("pinchos.png"))?;
    babosa().save(&img("babosa.png"))?;
    bandera().save(&img("bandera.png"))?;
    cielo().save(&img("cielo.png"))?;
    colinas().save(&img("colinas.png"))?;

    let snd = |name: &str| out.join("sonidos").join(name);
    write_wav(&snd("salto.wav"), RATE, &salto())?;
    write_wav(&snd("moneda.wav"), RATE, &sonido_moneda())?;
    write_wav(&snd("golpe.wav"), RATE, &golpe())?;
    write_wav(&snd("pisoton.wav"), RATE, &pisoton())?;
    write_wav(&snd("victoria.wav"), RATE, &victoria())?;
    write_wav(&snd("musica.wav"), MUSIC_RATE, &musica())?;

    println!("assets generados en {}", out.display());
    Ok(())
}

// =============================================================================
// Imágenes
// =============================================================================

type Rgba = [u8; 4];

const CLEAR: Rgba = [0, 0, 0, 0];

/// Color a partir de "#rrggbb".
const fn hex(c: u32) -> Rgba {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
}

/// Lienzo RGBA sencillo.
struct Canvas {
    w: u32,
    h: u32,
    px: Vec<Rgba>,
}

impl Canvas {
    fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            px: vec![CLEAR; (w * h) as usize],
        }
    }

    fn set(&mut self, x: i32, y: i32, c: Rgba) {
        if x >= 0 && y >= 0 && (x as u32) < self.w && (y as u32) < self.h {
            self.px[(y as u32 * self.w + x as u32) as usize] = c;
        }
    }

    fn get(&self, x: i32, y: i32) -> Rgba {
        if x >= 0 && y >= 0 && (x as u32) < self.w && (y as u32) < self.h {
            self.px[(y as u32 * self.w + x as u32) as usize]
        } else {
            CLEAR
        }
    }

    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba) {
        for yy in y..y + h {
            for xx in x..x + w {
                self.set(xx, yy, c);
            }
        }
    }

    /// Elipse rellena con centro (cx, cy) y radios (rx, ry), en coordenadas de píxel.
    fn ellipse(&mut self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgba) {
        for y in (cy - ry).floor() as i32..=(cy + ry).ceil() as i32 {
            for x in (cx - rx).floor() as i32..=(cx + rx).ceil() as i32 {
                let dx = (x as f32 + 0.5 - cx) / rx.max(0.01);
                let dy = (y as f32 + 0.5 - cy) / ry.max(0.01);
                if dx * dx + dy * dy <= 1.0 {
                    self.set(x, y, c);
                }
            }
        }
    }

    /// Dibuja un contorno oscuro alrededor de los píxeles opacos de un cuadro.
    fn outline(&mut self, x0: i32, y0: i32, w: i32, h: i32, c: Rgba) {
        let mut edge = Vec::new();
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                if self.get(x, y)[3] != 0 {
                    continue;
                }
                let near = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                    let (nx, ny) = (x + dx, y + dy);
                    nx >= x0 && nx < x0 + w && ny >= y0 && ny < y0 + h && self.get(nx, ny)[3] != 0
                });
                if near {
                    edge.push((x, y));
                }
            }
        }
        for (x, y) in edge {
            self.set(x, y, c);
        }
    }

    fn save(&self, path: &Path) -> io::Result<()> {
        let raw: Vec<u8> = self.px.iter().flatten().copied().collect();
        let img = image::RgbaImage::from_raw(self.w, self.h, raw).expect("tamaño correcto");
        img.save(path).map_err(io::Error::other)?;
        println!("  {}", path.display());
        Ok(())
    }
}

/// Generador pseudoaleatorio determinista (siempre genera las mismas imágenes).
struct Rng(u32);

impl Rng {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0
    }

    fn chance(&mut self, percent: u32) -> bool {
        self.next() % 100 < percent
    }

    fn float(&mut self) -> f32 {
        (self.next() % 10_000) as f32 / 10_000.0
    }
}

const T: i32 = 16; // tamaño de un tile

/// Hoja de tiles: 8 tiles de 16×16 en una fila.
///
/// 0 hierba · 1 tierra · 2 piedra · 3 ladrillo · 4 madera · 5 flor · 6 matojo · 7 seta
fn tiles() -> Canvas {
    let mut c = Canvas::new(8 * T as u32, T as u32);
    let mut rng = Rng(0x1234_5678);
    let dirt = hex(0x8a5a33);
    let dirt_dark = hex(0x6b4226);
    let dirt_light = hex(0xa06c3f);

    // 0 y 1: tierra con motas (el 0 lleva hierba encima)
    for tile in 0..2 {
        let x0 = tile * T;
        c.rect(x0, 0, T, T, dirt);
        for y in 0..T {
            for x in 0..T {
                if rng.chance(12) {
                    c.set(x0 + x, y, dirt_dark);
                } else if rng.chance(6) {
                    c.set(x0 + x, y, dirt_light);
                }
            }
        }
    }
    let grass = hex(0x5cb646);
    let grass_light = hex(0x8fdc5a);
    let grass_dark = hex(0x3f8a34);
    for x in 0..T {
        let depth = 4 + ((x * 7 + 3) % 5 == 0) as i32 + ((x * 3) % 4 == 0) as i32;
        c.rect(x, 0, 1, depth, grass);
        c.set(x, depth, grass_dark);
        c.set(x, 0, grass_light);
        if x % 3 == 1 {
            c.set(x, 1, grass_light);
        }
    }

    // 2: bloque de piedra
    let x0 = 2 * T;
    c.rect(x0, 0, T, T, hex(0x8b93a1));
    c.rect(x0 + 1, 1, T - 2, T - 2, hex(0xa3acb9));
    c.rect(x0 + 1, 1, T - 2, 1, hex(0xc5ccd6));
    c.rect(x0 + 1, 1, 1, T - 2, hex(0xc5ccd6));
    c.rect(x0 + 1, T - 2, T - 2, 1, hex(0x6c7380));
    c.rect(x0 + T - 2, 1, 1, T - 2, hex(0x6c7380));
    for _ in 0..6 {
        let (x, y) = (2 + rng.next() % 12, 3 + rng.next() % 10);
        c.set(x0 + x as i32, y as i32, hex(0x8b93a1));
    }

    // 3: ladrillos
    let x0 = 3 * T;
    c.rect(x0, 0, T, T, hex(0x5e3a2e));
    for row in 0..4 {
        let offset = if row % 2 == 0 { 0 } else { 4 };
        for b in -1..2 {
            let bx = x0 + b * 8 + offset;
            let by = row * 4;
            for x in bx.max(x0)..(bx + 7).min(x0 + T) {
                for y in by..by + 3 {
                    let shade = if y == by {
                        hex(0xc9674a)
                    } else {
                        hex(0xad5038)
                    };
                    c.set(x, y, shade);
                }
            }
        }
    }

    // 4: tablones de madera
    let x0 = 4 * T;
    for plank in 0..2 {
        let y0 = plank * 8;
        c.rect(x0, y0, T, 8, hex(0xb7803f));
        c.rect(x0, y0, T, 1, hex(0xd9a35e));
        c.rect(x0, y0 + 7, T, 1, hex(0x7a4f24));
        c.set(x0 + 3, y0 + 3, hex(0x7a4f24));
        c.set(x0 + 12, y0 + 4, hex(0x7a4f24));
        for x in 0..T {
            if (x + plank * 5) % 7 == 0 {
                c.set(x0 + x, y0 + 2 + (x % 3), hex(0xa06c33));
            }
        }
    }

    // 5: flor (decoración, fondo transparente)
    let x0 = 5 * T;
    c.rect(x0 + 7, 8, 1, 8, hex(0x3f8a34));
    c.set(x0 + 6, 12, hex(0x5cb646));
    c.set(x0 + 8, 11, hex(0x5cb646));
    for (dx, dy) in [(0, -2), (2, 0), (0, 2), (-2, 0)] {
        c.ellipse(
            x0 as f32 + 7.5 + dx as f32,
            6.5 + dy as f32,
            1.6,
            1.6,
            hex(0xff7eb6),
        );
    }
    c.set(x0 + 7, 6, hex(0xffe066));

    // 6: matojo de hierba
    let x0 = 6 * T;
    for (i, h) in [5, 8, 6, 9, 4, 7].iter().enumerate() {
        let x = x0 + 3 + i as i32 * 2;
        c.rect(x, T - h, 1, *h, if i % 2 == 0 { grass } else { grass_dark });
        c.set(x, T - h, grass_light);
    }

    // 7: seta
    let x0 = 7 * T;
    c.rect(x0 + 6, 9, 4, 7, hex(0xf3e9d2));
    c.ellipse(x0 as f32 + 8.0, 8.0, 6.0, 4.0, hex(0xd94b4b));
    c.rect(x0 + 2, 8, 12, 1, hex(0xd94b4b));
    c.set(x0 + 5, 6, hex(0xffffff));
    c.set(x0 + 10, 5, hex(0xffffff));
    c.set(x0 + 9, 8, hex(0xffffff));
    c.outline(x0, 0, T, T, hex(0x3b1f1f));
    c
}

/// Personaje (mira a la derecha): 8 cuadros de 16×16.
///
/// 0-1 quieto · 2-5 correr · 6 saltar · 7 caer
fn jugador() -> Canvas {
    let mut c = Canvas::new(8 * T as u32, T as u32);
    let hoodie = hex(0x3d7dd8);
    let hoodie_light = hex(0x6aa5f2);
    let skin = hex(0xf6cfa4);
    let boots = hex(0x4a2f27);
    let outline = hex(0x1c1f33);

    for frame in 0..8 {
        let x0 = frame * T;
        // Altura del cuerpo (respiración/rebote) y posición de los pies.
        let (bob, feet): (i32, [(i32, i32); 2]) = match frame {
            0 => (0, [(4, 14), (9, 14)]),
            1 => (1, [(4, 14), (9, 14)]),
            2 => (0, [(3, 14), (10, 13)]),
            3 => (1, [(5, 14), (8, 14)]),
            4 => (0, [(10, 14), (3, 13)]),
            5 => (1, [(8, 14), (5, 14)]),
            6 => (-1, [(4, 12), (9, 13)]),
            _ => (0, [(3, 14), (10, 14)]),
        };
        let top = 2 + bob;
        // Cuerpo (sudadera con capucha)
        c.rect(x0 + 4, top + 1, 9, 10, hoodie);
        c.rect(x0 + 5, top, 7, 1, hoodie);
        c.rect(x0 + 5, top + 1, 6, 1, hoodie_light);
        // Cara
        c.rect(x0 + 7, top + 3, 5, 4, skin);
        c.set(x0 + 9, top + 4, outline);
        c.set(x0 + 11, top + 4, outline);
        c.set(x0 + 10, top + 6, hex(0xd9826b));
        // Brazos
        match frame {
            6 => {
                c.rect(x0 + 3, top + 2, 1, 3, hoodie);
                c.rect(x0 + 13, top + 2, 1, 3, hoodie);
            }
            7 => {
                c.rect(x0 + 2, top + 5, 2, 1, hoodie);
                c.rect(x0 + 13, top + 5, 2, 1, hoodie);
            }
            _ => {
                let swing = if (2..=5).contains(&frame) {
                    (frame % 2) * 2 - 1
                } else {
                    0
                };
                c.rect(x0 + 6 + swing, top + 7, 2, 2, skin);
            }
        }
        // Pies
        for (fx, fy) in feet {
            c.rect(x0 + fx, fy.min(top + 12), 3, 2, boots);
        }
        c.outline(x0, 0, T, T, outline);
    }
    c
}

/// Moneda girando: 6 cuadros de 12×12.
fn moneda() -> Canvas {
    let mut c = Canvas::new(6 * 12, 12);
    for frame in 0..6 {
        let x0 = frame as f32 * 12.0;
        let width = (5.0 * (frame as f32 / 6.0 * PI).cos().abs()).max(1.0);
        c.ellipse(x0 + 6.0, 6.0, width, 5.0, hex(0xc98e14));
        c.ellipse(x0 + 6.0, 6.0, (width - 1.0).max(0.6), 4.0, hex(0xf7c331));
        if width > 2.5 {
            c.rect(x0 as i32 + 5, 3, 1, 5, hex(0xfff1a8));
        }
        c.outline(frame * 12, 0, 12, 12, hex(0x5c3d06));
    }
    c
}

/// Pinchos: 16×16 (la mitad inferior).
fn pinchos() -> Canvas {
    let mut c = Canvas::new(T as u32, T as u32);
    for spike in 0..3 {
        let center = 3.0 + spike as f32 * 5.0;
        for y in 0..10 {
            let half = 0.3 + y as f32 * 0.24;
            for x in 0..T {
                let dx = x as f32 + 0.5 - center;
                if dx.abs() <= half {
                    let color = if dx < 0.0 {
                        hex(0xeef1f6)
                    } else {
                        hex(0x9aa3b2)
                    };
                    c.set(x, 4 + y, color);
                }
            }
        }
    }
    c.rect(0, 14, T, 2, hex(0x5a6270));
    c.outline(0, 0, T, T, hex(0x262a33));
    c
}

/// Babosa enemiga: 2 cuadros de 16×16.
fn babosa() -> Canvas {
    let mut c = Canvas::new(2 * T as u32, T as u32);
    for frame in 0..2 {
        let x0 = (frame * T) as f32;
        let (rx, ry) = if frame == 0 { (6.5, 5.5) } else { (7.5, 4.5) };
        let cy = 15.0 - ry;
        c.ellipse(x0 + 8.0, cy, rx, ry, hex(0x9b59d0));
        c.ellipse(x0 + 7.0, cy - 1.5, rx - 2.5, ry - 2.0, hex(0xc08bf0));
        c.rect(x0 as i32 + 1, 15, 14, 1, hex(0x6d3a99));
        let eye_y = cy as i32 - 1;
        c.rect(x0 as i32 + 9, eye_y - 1, 2, 3, hex(0xffffff));
        c.rect(x0 as i32 + 12, eye_y - 1, 2, 3, hex(0xffffff));
        c.set(x0 as i32 + 10, eye_y, hex(0x1c1f33));
        c.set(x0 as i32 + 13, eye_y, hex(0x1c1f33));
        c.outline(frame * T, 0, T, T, hex(0x2b1440));
    }
    c
}

/// Bandera de meta: 4 cuadros de 16×32.
fn bandera() -> Canvas {
    let mut c = Canvas::new(4 * T as u32, 32);
    for frame in 0..4 {
        let x0 = frame * T;
        c.rect(x0 + 2, 3, 2, 29, hex(0xd7dbe3));
        c.rect(x0 + 3, 3, 1, 29, hex(0x9aa3b2));
        c.ellipse(x0 as f32 + 3.0, 2.5, 2.0, 2.0, hex(0xf7c331));
        for x in 0..10 {
            let wave = ((x as f32 * 0.7 + frame as f32 * PI / 2.0).sin() * 1.2).round() as i32;
            let height = 8 - x * 4 / 10;
            let top = 5 + wave + (8 - height) / 2;
            for y in 0..height {
                let color = if y < height / 2 {
                    hex(0xff5a5a)
                } else {
                    hex(0xd93838)
                };
                c.set(x0 + 4 + x, top + y, color);
            }
        }
        c.outline(x0, 0, T, 32, hex(0x262a33));
    }
    c
}

/// Cielo con degradado y nubes (se repite en horizontal).
fn cielo() -> Canvas {
    let (w, h) = (320, 180);
    let mut c = Canvas::new(w, h);
    let top = [74.0, 160.0, 255.0];
    let bottom = [205.0, 238.0, 255.0];
    for y in 0..h as i32 {
        let t = y as f32 / (h - 1) as f32;
        let color = [
            (top[0] + (bottom[0] - top[0]) * t) as u8,
            (top[1] + (bottom[1] - top[1]) * t) as u8,
            (top[2] + (bottom[2] - top[2]) * t) as u8,
            255,
        ];
        c.rect(0, y, w as i32, 1, color);
    }
    let mut rng = Rng(0xC10D);
    for _ in 0..7 {
        let cx = rng.float() * w as f32;
        let cy = 20.0 + rng.float() * 70.0;
        for i in 0..4 {
            let dx = (i as f32 - 1.5) * 9.0;
            let r = 7.0 + rng.float() * 6.0;
            // Se dibuja dos veces desplazada para que la textura se repita sin cortes.
            for shift in [0.0, -(w as f32), w as f32] {
                c.ellipse(cx + dx + shift, cy - r * 0.3, r, r * 0.7, hex(0xffffff));
            }
        }
    }
    c
}

/// Colinas en dos tonos con fondo transparente (se repiten en horizontal).
fn colinas() -> Canvas {
    let (w, h) = (320, 180);
    let mut c = Canvas::new(w, h);
    let layers = [
        (hex(0x8fd081), 105.0, 18.0, 2.0, 0.5),
        (hex(0x63b35a), 128.0, 14.0, 3.0, 2.1),
    ];
    for (color, base, amp, waves, phase) in layers {
        for x in 0..w as i32 {
            let t = x as f32 / w as f32 * TAU;
            let height =
                base - amp * (t * waves + phase).sin() - amp * 0.4 * (t * waves * 2.0).cos();
            c.rect(x, height as i32, 1, h as i32, color);
        }
    }
    c
}

// =============================================================================
// Sonidos
// =============================================================================

const RATE: u32 = 22_050;
const MUSIC_RATE: u32 = 16_000;

/// Onda cuadrada con ciclo de trabajo `duty` (0..1).
fn square(phase: f32, duty: f32) -> f32 {
    if phase.fract() < duty { 1.0 } else { -1.0 }
}

/// Onda triangular.
fn triangle(phase: f32) -> f32 {
    let p = phase.fract();
    4.0 * (p - 0.5).abs() - 1.0
}

/// Frecuencia de una nota MIDI (69 = La 440 Hz).
fn midi(note: u32) -> f32 {
    440.0 * 2f32.powf((note as f32 - 69.0) / 12.0)
}

/// Sintetiza `seconds` segundos: `f(t, progreso)` devuelve (frecuencia, volumen).
fn sweep(seconds: f32, duty: f32, mut f: impl FnMut(f32, f32) -> (f32, f32)) -> Vec<f32> {
    let n = (seconds * RATE as f32) as usize;
    let mut phase = 0.0;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let (freq, vol) = f(t, i as f32 / n as f32);
            phase += freq / RATE as f32;
            square(phase, duty) * vol
        })
        .collect()
}

fn salto() -> Vec<f32> {
    sweep(0.18, 0.25, |_, p| (300.0 + 450.0 * p, 0.3 * (1.0 - p)))
}

fn sonido_moneda() -> Vec<f32> {
    sweep(0.26, 0.5, |t, p| {
        let freq = if t < 0.06 { midi(83) } else { midi(88) };
        (freq, 0.22 * (1.0 - p).powf(0.7))
    })
}

fn golpe() -> Vec<f32> {
    let mut rng = Rng(0xBEEF);
    let tone = sweep(0.35, 0.5, |_, p| {
        (420.0 * (1.0 - p) + 70.0, 0.25 * (1.0 - p))
    });
    tone.iter()
        .enumerate()
        .map(|(i, s)| {
            let p = i as f32 / tone.len() as f32;
            s + (rng.float() * 2.0 - 1.0) * 0.2 * (1.0 - p).powi(2)
        })
        .collect()
}

fn pisoton() -> Vec<f32> {
    let n = (0.14 * RATE as f32) as usize;
    let mut phase = 0.0;
    let mut rng = Rng(0xF00D);
    (0..n)
        .map(|i| {
            let p = i as f32 / n as f32;
            phase += (200.0 - 150.0 * p) / RATE as f32;
            let env = (1.0 - p).powi(2);
            (phase * TAU).sin() * 0.5 * env + (rng.float() * 2.0 - 1.0) * 0.15 * env
        })
        .collect()
}

fn victoria() -> Vec<f32> {
    let notes = [72, 76, 79, 84, 79, 84];
    let lengths = [0.1, 0.1, 0.1, 0.18, 0.1, 0.45];
    let mut out = Vec::new();
    for (note, len) in notes.iter().zip(lengths) {
        let freq = midi(*note);
        out.extend(sweep(len, 0.5, |_, p| (freq, 0.22 * (1.0 - p * 0.6))));
    }
    out
}

/// Bucle de música de 8 compases (8 segundos a 120 ppm).
fn musica() -> Vec<f32> {
    // Melodía en corcheas (0 = silencio) y bajo en negras.
    let melody = [
        72, 76, 79, 76, 77, 81, 84, 81, 72, 76, 79, 84, 83, 79, 74, 71, //
        72, 76, 79, 76, 77, 81, 84, 81, 79, 77, 76, 74, 72, 0, 72, 0,
    ];
    let bass = [
        48, 48, 53, 53, 48, 48, 55, 55, 48, 48, 53, 53, 55, 55, 48, 48,
    ];
    let eighth = 0.25;
    let total = (melody.len() as f32 * eighth * MUSIC_RATE as f32) as usize;
    let mut out = vec![0.0; total];

    let mut render = |notes: &[u32], len: f32, vol: f32, wave: &dyn Fn(f32) -> f32| {
        let samples = (len * MUSIC_RATE as f32) as usize;
        for (k, &note) in notes.iter().enumerate() {
            if note == 0 {
                continue;
            }
            let freq = midi(note);
            for i in 0..samples {
                let t = i as f32 / MUSIC_RATE as f32;
                // Envolvente: ataque corto y caída suave para evitar chasquidos.
                let env = (t / 0.005).min(1.0) * (1.0 - i as f32 / samples as f32).powf(1.5);
                out[k * samples + i] += wave(t * freq) * vol * env;
            }
        }
    };
    render(&melody, eighth, 0.16, &|p| square(p, 0.125));
    render(&bass, eighth * 2.0, 0.3, &triangle);
    out
}

/// Escribe un WAV PCM de 16 bits, mono.
fn write_wav(path: &Path, rate: u32, samples: &[f32]) -> io::Result<()> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes()); // tamaño del bloque fmt
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes()); // bytes por segundo
    v.extend_from_slice(&2u16.to_le_bytes()); // bytes por muestra
    v.extend_from_slice(&16u16.to_le_bytes()); // bits por muestra
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        let s = (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
        v.extend_from_slice(&s.to_le_bytes());
    }
    fs::write(path, v)?;
    println!("  {}", path.display());
    Ok(())
}
