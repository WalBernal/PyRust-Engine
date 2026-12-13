//! Assets del ejemplo `mazmorra` (juego top-down escrito en Python).

use std::f32::consts::TAU;
use std::fs;
use std::io;
use std::path::Path;

use super::{
    Canvas, MUSIC_RATE, RATE, Rng, T, hex, midi, square, sweep, triangle, victoria, write_wav,
};

pub(crate) fn generar(out: &Path) -> io::Result<()> {
    fs::create_dir_all(out.join("imagenes"))?;
    fs::create_dir_all(out.join("sonidos"))?;
    let img = |name: &str| out.join("imagenes").join(name);
    tiles().save(&img("tiles.png"))?;
    heroe().save(&img("heroe.png"))?;
    limo().save(&img("limo.png"))?;
    gema().save(&img("gema.png"))?;
    pocion().save(&img("pocion.png"))?;
    puerta().save(&img("puerta.png"))?;
    proyectil().save(&img("proyectil.png"))?;
    corazon(true).save(&img("corazon.png"))?;
    corazon(false).save(&img("corazon_vacio.png"))?;

    let snd = |name: &str| out.join("sonidos").join(name);
    write_wav(&snd("disparo.wav"), RATE, &disparo())?;
    write_wav(&snd("impacto.wav"), RATE, &impacto())?;
    write_wav(&snd("gema.wav"), RATE, &sonido_gema())?;
    write_wav(&snd("dano.wav"), RATE, &dano())?;
    write_wav(&snd("puerta.wav"), RATE, &sonido_puerta())?;
    write_wav(&snd("victoria.wav"), RATE, &victoria())?;
    write_wav(&snd("musica.wav"), MUSIC_RATE, &musica())?;
    Ok(())
}

// --- Imágenes ----------------------------------------------------------------------

/// Hoja de tiles: 8 tiles de 16×16.
///
/// 0 suelo · 1 suelo agrietado · 2 muro · 3 muro con musgo · 4 escaleras ·
/// 5 suelo con huesos · 6 alfombra · 7 rejilla
fn tiles() -> Canvas {
    let mut c = Canvas::new(8 * T as u32, T as u32);
    let mut rng = Rng(0x00D0_6E0A);
    let floor = hex(0x3b3f58);
    let floor_dark = hex(0x2c2f43);
    let floor_light = hex(0x474c69);

    let suelo = |c: &mut Canvas, rng: &mut Rng, x0: i32| {
        c.rect(x0, 0, T, T, floor);
        // Dos losas por tile, con juntas oscuras.
        c.rect(x0, 0, T, 1, floor_dark);
        c.rect(x0, 8, T, 1, floor_dark);
        c.rect(x0, 0, 1, 8, floor_dark);
        c.rect(x0 + 8, 8, 1, 8, floor_dark);
        for y in 0..T {
            for x in 0..T {
                if rng.chance(7) {
                    c.set(x0 + x, y, floor_light);
                }
            }
        }
    };
    for tile in [0, 1, 5] {
        suelo(&mut c, &mut rng, tile * T);
    }
    // 1: grieta
    let x0 = T;
    for (x, y) in [
        (3, 10),
        (4, 11),
        (5, 11),
        (6, 12),
        (7, 12),
        (8, 13),
        (6, 13),
        (5, 14),
    ] {
        c.set(x0 + x, y, floor_dark);
    }
    // 5: huesos
    let x0 = 5 * T;
    let bone = hex(0xe8e2cf);
    c.rect(x0 + 3, 4, 6, 1, bone);
    c.rect(x0 + 2, 3, 2, 3, bone);
    c.rect(x0 + 8, 3, 2, 3, bone);
    c.ellipse(x0 as f32 + 11.0, 11.0, 2.5, 2.2, bone);
    c.set(x0 + 10, 11, floor_dark);
    c.set(x0 + 12, 11, floor_dark);

    // 2 y 3: muro de ladrillos (el 3 con musgo)
    for tile in [2, 3] {
        let x0 = tile * T;
        c.rect(x0, 0, T, T, hex(0x2a2c3d));
        for row in 0..4 {
            let offset = if row % 2 == 0 { 0 } else { 4 };
            for b in -1..2 {
                let bx = x0 + b * 8 + offset;
                let by = row * 4;
                for x in bx.max(x0)..(bx + 7).min(x0 + T) {
                    for y in by..by + 3 {
                        let shade = if y == by {
                            hex(0x8a90b0)
                        } else {
                            hex(0x6a7090)
                        };
                        c.set(x, y, shade);
                    }
                }
            }
        }
        if tile == 3 {
            let moss = hex(0x4f8a3a);
            let moss_light = hex(0x7cbf5a);
            for _ in 0..22 {
                let (x, y) = (rng.next() % 16, 8 + rng.next() % 8);
                c.set(x0 + x as i32, y as i32, moss);
            }
            for _ in 0..8 {
                let (x, y) = (rng.next() % 16, 10 + rng.next() % 6);
                c.set(x0 + x as i32, y as i32, moss_light);
            }
        }
    }

    // 4: escaleras que bajan
    let x0 = 4 * T;
    c.rect(x0, 0, T, T, hex(0x14151f));
    for step in 0..4 {
        let shade = 0x5a - step * 0x10;
        let color = [shade as u8, (shade + 4) as u8, (shade + 0x18) as u8, 255];
        let inset = step * 2;
        c.rect(x0 + inset, step * 4, T - 2 * inset, 3, color);
        c.rect(x0 + inset, step * 4, T - 2 * inset, 1, hex(0x9aa0c0));
    }

    // 6: alfombra
    let x0 = 6 * T;
    c.rect(x0, 0, T, T, hex(0x8c2f39));
    c.rect(x0, 2, T, 1, hex(0xd9a441));
    c.rect(x0, 13, T, 1, hex(0xd9a441));
    for x in (2..T).step_by(4) {
        c.set(x0 + x, 7, hex(0xd9a441));
        c.set(x0 + x + 1, 8, hex(0xd9a441));
    }

    // 7: rejilla
    let x0 = 7 * T;
    suelo(&mut c, &mut rng, x0);
    c.rect(x0 + 3, 3, 10, 10, hex(0x16171f));
    for i in 0..4 {
        c.rect(x0 + 4 + i * 2 + i / 2, 3, 1, 10, hex(0x6a7090));
    }
    c
}

/// Héroe mirando a la derecha: 6 cuadros de 16×16 (0-1 quieto, 2-5 andar).
fn heroe() -> Canvas {
    let mut c = Canvas::new(6 * T as u32, T as u32);
    let tunic = hex(0x3fa34d);
    let tunic_light = hex(0x6fd07a);
    let skin = hex(0xf6cfa4);
    let hair = hex(0x8a4b25);
    let boots = hex(0x4a2f27);
    let belt = hex(0xd9a441);
    let outline = hex(0x161826);
    for frame in 0..6 {
        let x0 = frame * T;
        let bob = i32::from(frame == 1 || frame == 3 || frame == 5);
        let top = 1 + bob;
        // Pies
        let (left, right) = match frame {
            2 => (2, 0),
            3 => (1, 1),
            4 => (0, 2),
            5 => (1, 1),
            _ => (1, 1),
        };
        c.rect(x0 + 4 + left - 1, 13, 3, 2, boots);
        c.rect(x0 + 9 + right - 1, 13, 3, 2, boots);
        // Cuerpo
        c.rect(x0 + 4, top + 6, 8, 7, tunic);
        c.rect(x0 + 5, top + 6, 6, 1, tunic_light);
        c.rect(x0 + 4, top + 10, 8, 1, belt);
        // Cabeza
        c.rect(x0 + 4, top, 8, 6, skin);
        c.rect(x0 + 4, top, 8, 2, hair);
        c.rect(x0 + 4, top + 2, 2, 2, hair);
        c.set(x0 + 9, top + 3, outline);
        c.set(x0 + 11, top + 3, outline);
        // Bastón mágico en la mano delantera
        c.rect(x0 + 13, top + 3, 1, 10, hex(0x9a6a3a));
        c.ellipse(x0 as f32 + 13.5, top as f32 + 2.5, 1.6, 1.6, hex(0x7fe7ff));
        c.outline(x0, 0, T, T, outline);
    }
    c
}

/// Limo enemigo: 2 cuadros de 16×16.
fn limo() -> Canvas {
    let mut c = Canvas::new(2 * T as u32, T as u32);
    for frame in 0..2 {
        let x0 = (frame * T) as f32;
        let (rx, ry) = if frame == 0 { (6.0, 5.5) } else { (7.0, 4.5) };
        let cy = 14.5 - ry;
        c.ellipse(x0 + 8.0, cy, rx, ry, hex(0x52b84a));
        c.ellipse(x0 + 7.0, cy - 1.5, rx - 2.5, ry - 2.2, hex(0x8be07a));
        c.set(x0 as i32 + 5, cy as i32 - 3, hex(0xe9ffe0));
        let eye_y = cy as i32;
        for ex in [6, 10] {
            c.rect(x0 as i32 + ex, eye_y - 1, 2, 2, hex(0x10140e));
        }
        c.rect(x0 as i32 + 3, 15, 10, 1, hex(0x2e6b2a));
        c.outline(frame * T, 0, T, T, hex(0x14280f));
    }
    c
}

/// Gema girando: 4 cuadros de 12×12.
fn gema() -> Canvas {
    let mut c = Canvas::new(4 * 12, 12);
    for frame in 0..4 {
        let x0 = frame * 12;
        let half = [4.5, 3.0, 1.2, 3.0][frame as usize];
        for y in 0..12 {
            let t = 1.0 - ((y as f32 + 0.5 - 6.0).abs() / 5.5);
            let w = half * t;
            for x in 0..12 {
                let dx = x as f32 + 0.5 - 6.0;
                if dx.abs() <= w + 0.01 {
                    let color = if dx < -w * 0.3 {
                        hex(0xb9f3ff)
                    } else if dx < w * 0.3 {
                        hex(0x48c8f0)
                    } else {
                        hex(0x2a86c8)
                    };
                    c.set(x0 + x, y, color);
                }
            }
        }
        c.outline(x0, 0, 12, 12, hex(0x0f2a40));
    }
    c
}

/// Poción de vida: 12×12.
fn pocion() -> Canvas {
    let mut c = Canvas::new(12, 12);
    c.rect(5, 1, 2, 3, hex(0xcfd6e6));
    c.rect(4, 0, 4, 1, hex(0x8a5a33));
    c.ellipse(6.0, 7.5, 4.0, 4.0, hex(0xe04a5a));
    c.ellipse(5.0, 6.5, 1.5, 1.5, hex(0xff9aa5));
    c.outline(0, 0, 12, 12, hex(0x2a1016));
    c
}

/// Puerta de madera con herrajes: 16×16.
fn puerta() -> Canvas {
    let mut c = Canvas::new(T as u32, T as u32);
    c.rect(0, 0, T, T, hex(0x6b4226));
    for x in (0..T).step_by(4) {
        c.rect(x, 0, 1, T, hex(0x4a2c18));
    }
    c.rect(0, 3, T, 2, hex(0x7d8496));
    c.rect(0, 11, T, 2, hex(0x7d8496));
    c.rect(11, 7, 2, 2, hex(0xd9a441));
    c.rect(0, 0, T, 1, hex(0x2a1a10));
    c.rect(0, T - 1, T, 1, hex(0x2a1a10));
    c
}

/// Proyectil mágico: 4 cuadros de 8×8.
fn proyectil() -> Canvas {
    let mut c = Canvas::new(4 * 8, 8);
    for frame in 0..4 {
        let x0 = (frame * 8) as f32;
        let r = [3.4, 3.0, 2.6, 3.0][frame as usize];
        c.ellipse(x0 + 4.0, 4.0, r, r, hex(0x2aa8e0));
        c.ellipse(x0 + 4.0, 4.0, r * 0.6, r * 0.6, hex(0xbff6ff));
        let a = frame as f32 / 4.0 * TAU;
        c.set(
            (x0 + 4.0 + a.cos() * 3.5) as i32,
            (4.0 + a.sin() * 3.5) as i32,
            hex(0xffffff),
        );
    }
    c
}

/// Corazón del marcador: 16×16, lleno o vacío.
fn corazon(lleno: bool) -> Canvas {
    let mut c = Canvas::new(T as u32, T as u32);
    let (fill, shine) = if lleno {
        (hex(0xe8384f), hex(0xff9aa8))
    } else {
        (hex(0x3a2a35), hex(0x4d3a47))
    };
    for y in 0..T {
        for x in 0..T {
            // Corazón implícito: (x² + y² - 1)³ - x² y³ ≤ 0
            let fx = (x as f32 + 0.5 - 8.0) / 6.5;
            let fy = -(y as f32 + 0.5 - 7.0) / 6.5;
            let k = fx * fx + fy * fy - 1.0;
            if k * k * k - fx * fx * fy * fy * fy <= 0.0 {
                c.set(x, y, fill);
            }
        }
    }
    c.rect(4, 4, 2, 2, shine);
    c.outline(0, 0, T, T, hex(0x1a0f14));
    c
}

// --- Sonidos ------------------------------------------------------------------------

fn disparo() -> Vec<f32> {
    sweep(0.14, 0.25, |_, p| (900.0 - 600.0 * p, 0.18 * (1.0 - p)))
}

fn impacto() -> Vec<f32> {
    let mut rng = Rng(0x1A9C7);
    let n = (0.16 * RATE as f32) as usize;
    (0..n)
        .map(|i| {
            let p = i as f32 / n as f32;
            (rng.float() * 2.0 - 1.0) * 0.35 * (1.0 - p).powi(3)
        })
        .collect()
}

fn sonido_gema() -> Vec<f32> {
    let mut out = Vec::new();
    for note in [84, 88, 91] {
        let f = midi(note);
        out.extend(sweep(0.06, 0.5, |_, p| (f, 0.2 * (1.0 - p * 0.5))));
    }
    out
}

fn dano() -> Vec<f32> {
    sweep(0.3, 0.5, |t, p| {
        let wobble = (t * 60.0 * TAU).sin() * 30.0;
        (220.0 - 140.0 * p + wobble, 0.28 * (1.0 - p))
    })
}

fn sonido_puerta() -> Vec<f32> {
    let mut rng = Rng(0xD00A);
    let n = (0.6 * RATE as f32) as usize;
    let mut phase = 0.0;
    (0..n)
        .map(|i| {
            let p = i as f32 / n as f32;
            phase += (70.0 + 20.0 * (p * 9.0).sin()) / RATE as f32;
            let env = (p / 0.05).min(1.0) * (1.0 - p);
            triangle(phase) * 0.4 * env + (rng.float() * 2.0 - 1.0) * 0.08 * env
        })
        .collect()
}

/// Bucle de música en La menor: 8 compases (8 segundos).
fn musica() -> Vec<f32> {
    let melody = [
        69, 0, 72, 76, 74, 72, 71, 72, 69, 0, 64, 67, 69, 71, 72, 0, //
        74, 0, 72, 71, 72, 74, 76, 0, 77, 76, 74, 72, 71, 0, 69, 0,
    ];
    let bass = [
        45, 45, 48, 48, 43, 43, 45, 45, 41, 41, 43, 43, 40, 40, 45, 45,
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
                let env = (t / 0.008).min(1.0) * (1.0 - i as f32 / samples as f32).powf(2.0);
                out[k * samples + i] += wave(t * freq) * vol * env;
            }
        }
    };
    render(&melody, eighth, 0.12, &|p| square(p, 0.25));
    render(&bass, eighth * 2.0, 0.3, &triangle);
    out
}
