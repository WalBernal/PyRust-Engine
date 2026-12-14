//! Imágenes de la plantilla de `motor new` (para editarlas en el IDE).

use std::f32::consts::PI;
use std::fs;
use std::io;
use std::path::Path;

use super::{Canvas, Rng, T, hex};

pub(crate) fn generar(out: &Path) -> io::Result<()> {
    fs::create_dir_all(out)?;
    tiles().save(&out.join("tiles.png"))?;
    jugador().save(&out.join("jugador.png"))?;
    moneda().save(&out.join("moneda.png"))?;
    Ok(())
}

/// 4 tiles de 16×16: 0 suelo · 1 muro · 2 suelo con hierba · 3 caja.
fn tiles() -> Canvas {
    let mut c = Canvas::new(4 * T as u32, T as u32);
    let mut rng = Rng(0x7E3A_11CE);
    let floor = hex(0x2b3247);
    let floor_light = hex(0x343c55);

    for tile in [0, 2] {
        let x0 = tile * T;
        c.rect(x0, 0, T, T, floor);
        c.rect(x0, 0, T, 1, hex(0x252b3e));
        c.rect(x0, 0, 1, T, hex(0x252b3e));
        for _ in 0..10 {
            let (x, y) = (rng.next() % 16, rng.next() % 16);
            c.set(x0 + x as i32, y as i32, floor_light);
        }
    }
    // 2: matas de hierba
    let x0 = 2 * T;
    for (x, h) in [(3, 4), (4, 6), (5, 3), (10, 5), (11, 7), (12, 4)] {
        c.rect(
            x0 + x,
            13 - h,
            1,
            h,
            if h > 4 { hex(0x5cc15a) } else { hex(0x2e8a3e) },
        );
    }

    // 1: muro de piedra
    let x0 = T;
    c.rect(x0, 0, T, T, hex(0x4a5670));
    for row in 0..4 {
        let offset = if row % 2 == 0 { 0 } else { 4 };
        for b in -1..2 {
            let bx = x0 + b * 8 + offset;
            for x in bx.max(x0)..(bx + 7).min(x0 + T) {
                for y in row * 4..row * 4 + 3 {
                    let color = if y == row * 4 {
                        hex(0x8a98b8)
                    } else {
                        hex(0x6b7896)
                    };
                    c.set(x, y, color);
                }
            }
        }
    }

    // 3: caja de madera
    let x0 = 3 * T;
    c.rect(x0 + 1, 1, 14, 14, hex(0xb8642b));
    c.rect(x0 + 1, 1, 14, 2, hex(0xd98a4a));
    c.outline(x0, 0, T, T, hex(0x3a1f10));
    for i in 2..14 {
        c.set(x0 + i, i, hex(0x8a4a20));
        c.set(x0 + 15 - i, i, hex(0x8a4a20));
    }
    c
}

/// Personaje de 16×16 mirando a la derecha.
fn jugador() -> Canvas {
    let mut c = Canvas::new(T as u32, T as u32);
    c.ellipse(8.0, 14.5, 5.0, 1.5, [0, 0, 0, 70]);
    c.rect(4, 7, 8, 6, hex(0x2f5fd0));
    c.rect(4, 7, 8, 1, hex(0x6fa8ff));
    c.rect(4, 1, 8, 7, hex(0xffd08a));
    c.rect(4, 1, 8, 2, hex(0x6b3a21));
    c.rect(4, 3, 1, 2, hex(0x6b3a21));
    c.set(9, 4, hex(0x0b0b12));
    c.set(11, 4, hex(0x0b0b12));
    c.rect(5, 13, 2, 2, hex(0x24243a));
    c.rect(9, 13, 2, 2, hex(0x24243a));
    c.outline(0, 0, T, T, hex(0x0b0b12));
    c
}

/// Moneda girando: 4 cuadros de 12×12.
fn moneda() -> Canvas {
    let mut c = Canvas::new(4 * 12, 12);
    for frame in 0..4 {
        let x0 = frame as f32 * 12.0;
        let width = (5.0 * (frame as f32 / 4.0 * PI).cos().abs()).max(1.0);
        c.ellipse(x0 + 6.0, 6.0, width, 5.0, hex(0xc9a227));
        c.ellipse(x0 + 6.0, 6.0, (width - 1.0).max(0.6), 4.0, hex(0xffe14d));
        if width > 2.5 {
            c.rect(x0 as i32 + 5, 3, 1, 5, hex(0xfff6c2));
        }
        c.outline(frame * 12, 0, 12, 12, hex(0x5c4506));
    }
    c
}
