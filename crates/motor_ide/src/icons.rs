//! Iconos propios del IDE, dibujados con figuras (nítidos a cualquier tamaño y
//! sin depender de los emojis de la fuente).

use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, pos2, vec2,
};

use crate::theme;

/// Los iconos disponibles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Triángulo de ejecutar.
    Play,
    /// Cuadrado de detener.
    Stop,
    /// Flecha circular.
    Restart,
    /// Pausa (dos barras).
    Pause,
    /// Avanzar un paso.
    Step,
    /// Disquete.
    Save,
    /// Lupa.
    Search,
    /// `</>`.
    Code,
    /// Pincel sobre píxeles.
    Sprite,
    /// Cuadrícula de mapa.
    Map,
    /// Carpeta.
    Folder,
    /// Carpeta abierta.
    FolderOpen,
    /// Script de Python.
    Script,
    /// Imagen.
    Image,
    /// Escena.
    Scene,
    /// Prefab (cubo).
    Prefab,
    /// Sonido.
    Sound,
    /// Documento de texto.
    Document,
    /// Lápiz.
    Pencil,
    /// Goma.
    Eraser,
    /// Gráfica de barras (rendimiento).
    Chart,
    /// Bote de pintura.
    Bucket,
    /// Cuentagotas.
    Picker,
    /// Línea.
    Line,
    /// Rectángulo vacío.
    Rect,
    /// Rectángulo relleno.
    RectFilled,
    /// Deshacer.
    Undo,
    /// Rehacer.
    Redo,
    /// Más.
    Plus,
    /// Papelera.
    Trash,
    /// Mano (mover).
    Hand,
    /// Bandera (escena inicial).
    Flag,
    /// Casa (bienvenida).
    Home,
    /// Sol (tema claro).
    Sun,
    /// Luna (tema oscuro).
    Moon,
    /// Error.
    Error,
    /// Aviso.
    Warning,
    /// Correcto.
    Check,
    /// Asistente de IA (destellos).
    Sparkle,
    /// Exportar (flecha que sale de una bandeja).
    Export,
}

/// Dibuja `icon` dentro de `rect`.
pub fn paint(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - vec2(s, s) / 2.0;
    // Coordenadas de 0 a 16 dentro del cuadro.
    let p = |x: f32, y: f32| -> Pos2 { o + vec2(x, y) * (s / 16.0) };
    let w = (s / 16.0 * 1.6).max(1.2);
    let stroke = Stroke::new(w, color);
    let thin = Stroke::new((w * 0.7).max(1.0), color);
    let line = |a: Pos2, b: Pos2| Shape::line_segment([a, b], stroke);
    let poly = |pts: Vec<Pos2>| Shape::convex_polygon(pts, color, Stroke::NONE);
    let outline = |pts: Vec<Pos2>| Shape::closed_line(pts, stroke);
    let r = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(p(x0, y0), p(x1, y1));
    let mut shapes: Vec<Shape> = Vec::new();
    match icon {
        Icon::Play => shapes.push(poly(vec![p(4.0, 2.5), p(13.5, 8.0), p(4.0, 13.5)])),
        Icon::Stop => shapes.push(Shape::rect_filled(r(3.5, 3.5, 12.5, 12.5), 1.5, color)),
        Icon::Pause => {
            shapes.push(Shape::rect_filled(r(3.5, 3.0, 6.5, 13.0), 1.0, color));
            shapes.push(Shape::rect_filled(r(9.5, 3.0, 12.5, 13.0), 1.0, color));
        }
        Icon::Step => {
            shapes.push(poly(vec![p(3.0, 3.0), p(10.0, 8.0), p(3.0, 13.0)]));
            shapes.push(Shape::rect_filled(r(11.0, 3.0, 13.5, 13.0), 0.5, color));
        }
        Icon::Restart => {
            shapes.push(arc(p(8.0, 8.5), 5.0 * s / 16.0, 200.0, 470.0, stroke));
            shapes.push(poly(vec![p(1.5, 6.5), p(6.0, 6.5), p(3.0, 10.5)]));
        }
        Icon::Save => {
            shapes.push(outline(vec![
                p(2.5, 2.5),
                p(11.5, 2.5),
                p(13.5, 4.5),
                p(13.5, 13.5),
                p(2.5, 13.5),
            ]));
            shapes.push(Shape::rect_filled(r(5.0, 2.5, 10.5, 6.0), 0.0, color));
            shapes.push(Shape::rect_stroke(
                r(5.0, 9.0, 11.0, 13.5),
                0.0,
                thin,
                egui::StrokeKind::Inside,
            ));
        }
        Icon::Search => {
            shapes.push(Shape::circle_stroke(p(6.5, 6.5), 4.2 * s / 16.0, stroke));
            shapes.push(Shape::line_segment(
                [p(9.8, 9.8), p(14.0, 14.0)],
                Stroke::new(w * 1.4, color),
            ));
        }
        Icon::Code => {
            shapes.push(Shape::line(
                vec![p(5.5, 3.5), p(1.5, 8.0), p(5.5, 12.5)],
                stroke,
            ));
            shapes.push(Shape::line(
                vec![p(10.5, 3.5), p(14.5, 8.0), p(10.5, 12.5)],
                stroke,
            ));
            shapes.push(line(p(9.0, 2.5), p(7.0, 13.5)));
        }
        Icon::Sprite => {
            for (x, y) in [
                (2.0, 9.0),
                (5.0, 9.0),
                (2.0, 12.0),
                (5.0, 12.0),
                (8.0, 12.0),
            ] {
                shapes.push(Shape::rect_filled(r(x, y, x + 2.5, y + 2.5), 0.0, color));
            }
            shapes.push(Shape::line_segment(
                [p(8.0, 9.0), p(14.0, 2.5)],
                Stroke::new(w * 1.3, color),
            ));
        }
        Icon::Map => {
            shapes.push(Shape::rect_stroke(
                r(2.0, 2.0, 14.0, 14.0),
                1.0,
                stroke,
                egui::StrokeKind::Inside,
            ));
            shapes.push(Shape::rect_filled(r(2.0, 10.0, 14.0, 14.0), 1.0, color));
            shapes.push(Shape::rect_filled(r(6.0, 6.0, 10.0, 10.0), 0.0, color));
            shapes.push(line(p(6.0, 2.0), p(6.0, 10.0)));
            shapes.push(line(p(10.0, 2.0), p(10.0, 10.0)));
        }
        Icon::Folder | Icon::FolderOpen => {
            let fill = color.gamma_multiply(if icon == Icon::FolderOpen { 0.35 } else { 0.8 });
            shapes.push(Shape::convex_polygon(
                vec![
                    p(1.5, 4.0),
                    p(6.0, 4.0),
                    p(7.5, 5.5),
                    p(14.5, 5.5),
                    p(14.5, 13.0),
                    p(1.5, 13.0),
                ],
                fill,
                thin,
            ));
            if icon == Icon::FolderOpen {
                shapes.push(poly(vec![
                    p(3.5, 8.0),
                    p(15.5, 8.0),
                    p(14.0, 13.0),
                    p(1.5, 13.0),
                ]));
            }
        }
        Icon::Script => {
            shapes.push(Shape::rect_filled(
                r(1.5, 1.5, 14.5, 14.5),
                3.0,
                color.gamma_multiply(0.25),
            ));
            shapes.push(Shape::line(
                vec![p(4.0, 5.0), p(7.0, 8.0), p(4.0, 11.0)],
                stroke,
            ));
            shapes.push(line(p(8.5, 11.5), p(12.0, 11.5)));
        }
        Icon::Image => {
            shapes.push(Shape::rect_stroke(
                r(1.5, 2.5, 14.5, 13.5),
                1.5,
                thin,
                egui::StrokeKind::Inside,
            ));
            shapes.push(poly(vec![p(2.5, 12.5), p(6.5, 7.0), p(9.5, 10.5)]));
            shapes.push(poly(vec![p(7.5, 12.5), p(10.5, 8.5), p(13.5, 12.5)]));
            shapes.push(Shape::circle_filled(p(11.0, 5.5), 1.4 * s / 16.0, color));
        }
        Icon::Scene => {
            for y in 0..3 {
                for x in 0..3 {
                    let (x0, y0) = (2.0 + x as f32 * 4.3, 2.0 + y as f32 * 4.3);
                    let filled = y == 2 || (x == 1 && y == 1);
                    let rect = r(x0, y0, x0 + 3.6, y0 + 3.6);
                    shapes.push(if filled {
                        Shape::rect_filled(rect, 0.5, color)
                    } else {
                        Shape::rect_stroke(rect, 0.5, thin, egui::StrokeKind::Inside)
                    });
                }
            }
        }
        Icon::Prefab => {
            shapes.push(Shape::convex_polygon(
                vec![p(8.0, 1.5), p(14.0, 4.5), p(8.0, 7.5), p(2.0, 4.5)],
                color,
                Stroke::NONE,
            ));
            shapes.push(outline(vec![
                p(2.0, 4.5),
                p(8.0, 7.5),
                p(8.0, 14.5),
                p(2.0, 11.5),
            ]));
            shapes.push(outline(vec![
                p(14.0, 4.5),
                p(8.0, 7.5),
                p(8.0, 14.5),
                p(14.0, 11.5),
            ]));
        }
        Icon::Sound => {
            shapes.push(poly(vec![
                p(2.0, 6.0),
                p(5.0, 6.0),
                p(9.0, 2.5),
                p(9.0, 13.5),
                p(5.0, 10.0),
                p(2.0, 10.0),
            ]));
            shapes.push(arc(p(9.0, 8.0), 3.0 * s / 16.0, -50.0, 50.0, thin));
            shapes.push(arc(p(9.0, 8.0), 5.5 * s / 16.0, -50.0, 50.0, thin));
        }
        Icon::Document => {
            shapes.push(outline(vec![
                p(3.0, 1.5),
                p(10.0, 1.5),
                p(13.0, 4.5),
                p(13.0, 14.5),
                p(3.0, 14.5),
            ]));
            for y in [6.5, 9.0, 11.5] {
                shapes.push(Shape::line_segment([p(5.5, y), p(10.5, y)], thin));
            }
        }
        Icon::Pencil => {
            shapes.push(Shape::convex_polygon(
                vec![p(11.0, 2.0), p(14.0, 5.0), p(5.5, 13.5), p(2.5, 10.5)],
                color,
                Stroke::NONE,
            ));
            shapes.push(poly(vec![p(2.5, 10.5), p(5.5, 13.5), p(1.5, 14.5)]));
        }
        Icon::Chart => {
            shapes.push(Shape::rect_filled(r(2.5, 9.0, 5.0, 13.5), 0.5, color));
            shapes.push(Shape::rect_filled(r(6.75, 5.5, 9.25, 13.5), 0.5, color));
            shapes.push(Shape::rect_filled(r(11.0, 2.5, 13.5, 13.5), 0.5, color));
        }
        Icon::Eraser => {
            shapes.push(Shape::convex_polygon(
                vec![p(9.0, 2.5), p(14.5, 8.0), p(9.5, 13.0), p(4.0, 7.5)],
                color,
                Stroke::NONE,
            ));
            shapes.push(outline(vec![
                p(4.0, 7.5),
                p(9.5, 13.0),
                p(7.5, 15.0),
                p(2.0, 9.5),
            ]));
        }
        Icon::Bucket => {
            shapes.push(Shape::convex_polygon(
                vec![p(2.0, 7.0), p(8.0, 1.5), p(13.5, 7.0), p(7.5, 13.0)],
                color.gamma_multiply(0.3),
                stroke,
            ));
            shapes.push(poly(vec![p(2.0, 7.0), p(13.5, 7.0), p(7.5, 13.0)]));
            shapes.push(Shape::circle_filled(p(14.0, 12.5), 1.6 * s / 16.0, color));
        }
        Icon::Picker => {
            shapes.push(Shape::line_segment(
                [p(2.5, 13.5), p(9.5, 6.5)],
                Stroke::new(w * 1.2, color),
            ));
            shapes.push(Shape::convex_polygon(
                vec![p(9.0, 4.0), p(11.5, 1.5), p(14.5, 4.5), p(12.0, 7.0)],
                color,
                Stroke::NONE,
            ));
            shapes.push(line(p(8.0, 4.5), p(11.5, 8.0)));
        }
        Icon::Line => shapes.push(Shape::line_segment(
            [p(2.5, 13.5), p(13.5, 2.5)],
            Stroke::new(w * 1.2, color),
        )),
        Icon::Rect => shapes.push(Shape::rect_stroke(
            r(2.5, 3.5, 13.5, 12.5),
            0.0,
            stroke,
            egui::StrokeKind::Inside,
        )),
        Icon::RectFilled => shapes.push(Shape::rect_filled(r(2.5, 3.5, 13.5, 12.5), 0.0, color)),
        Icon::Undo | Icon::Redo => {
            let flip = icon == Icon::Redo;
            let fx = |x: f32| if flip { 16.0 - x } else { x };
            shapes.push(Shape::line(
                vec![
                    p(fx(3.5), 6.0),
                    p(fx(10.0), 6.0),
                    p(fx(13.0), 9.0),
                    p(fx(10.0), 12.5),
                    p(fx(6.0), 12.5),
                ],
                stroke,
            ));
            shapes.push(poly(vec![
                p(fx(1.5), 6.0),
                p(fx(5.5), 2.5),
                p(fx(5.5), 9.5),
            ]));
        }
        Icon::Plus => {
            shapes.push(Shape::line_segment(
                [p(8.0, 2.5), p(8.0, 13.5)],
                Stroke::new(w * 1.2, color),
            ));
            shapes.push(Shape::line_segment(
                [p(2.5, 8.0), p(13.5, 8.0)],
                Stroke::new(w * 1.2, color),
            ));
        }
        Icon::Trash => {
            shapes.push(line(p(2.0, 4.0), p(14.0, 4.0)));
            shapes.push(line(p(6.0, 4.0), p(6.5, 2.0)));
            shapes.push(line(p(10.0, 4.0), p(9.5, 2.0)));
            shapes.push(line(p(6.5, 2.0), p(9.5, 2.0)));
            shapes.push(outline(vec![
                p(3.5, 4.0),
                p(12.5, 4.0),
                p(11.5, 14.5),
                p(4.5, 14.5),
            ]));
            shapes.push(Shape::line_segment([p(6.8, 6.5), p(6.8, 12.0)], thin));
            shapes.push(Shape::line_segment([p(9.2, 6.5), p(9.2, 12.0)], thin));
        }
        Icon::Hand => {
            for (x, top) in [(4.0, 5.0), (6.5, 2.5), (9.0, 2.5), (11.5, 4.0)] {
                shapes.push(Shape::line_segment(
                    [p(x, top), p(x, 9.0)],
                    Stroke::new(w * 1.3, color),
                ));
            }
            shapes.push(Shape::rect_filled(r(3.0, 8.0, 12.5, 14.0), 3.0, color));
        }
        Icon::Flag => {
            shapes.push(line(p(3.5, 1.5), p(3.5, 14.5)));
            shapes.push(poly(vec![p(3.5, 2.0), p(13.5, 5.0), p(3.5, 8.5)]));
        }
        Icon::Home => {
            shapes.push(poly(vec![p(8.0, 1.5), p(15.0, 8.0), p(1.0, 8.0)]));
            shapes.push(Shape::rect_filled(r(3.5, 7.5, 12.5, 14.5), 0.5, color));
            shapes.push(Shape::rect_filled(
                r(6.8, 10.0, 9.2, 14.5),
                0.0,
                theme::bg(),
            ));
        }
        Icon::Sun => {
            shapes.push(Shape::circle_filled(p(8.0, 8.0), 3.2 * s / 16.0, color));
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                shapes.push(Shape::line_segment(
                    [
                        p(8.0, 8.0) + d * 5.0 * s / 16.0,
                        p(8.0, 8.0) + d * 7.0 * s / 16.0,
                    ],
                    thin,
                ));
            }
        }
        Icon::Moon => {
            shapes.push(Shape::circle_filled(p(8.0, 8.0), 6.0 * s / 16.0, color));
            shapes.push(Shape::circle_filled(
                p(11.0, 5.5),
                5.0 * s / 16.0,
                theme::bg_for(color),
            ));
        }
        Icon::Error => {
            shapes.push(Shape::circle_filled(p(8.0, 8.0), 7.0 * s / 16.0, color));
            let c = theme::bg_for(color);
            shapes.push(Shape::line_segment(
                [p(5.0, 5.0), p(11.0, 11.0)],
                Stroke::new(w * 1.2, c),
            ));
            shapes.push(Shape::line_segment(
                [p(11.0, 5.0), p(5.0, 11.0)],
                Stroke::new(w * 1.2, c),
            ));
        }
        Icon::Warning => {
            shapes.push(poly(vec![p(8.0, 1.0), p(15.5, 14.5), p(0.5, 14.5)]));
            let c = theme::bg_for(color);
            shapes.push(Shape::line_segment(
                [p(8.0, 5.5), p(8.0, 10.0)],
                Stroke::new(w * 1.2, c),
            ));
            shapes.push(Shape::circle_filled(p(8.0, 12.3), 1.0 * s / 16.0, c));
        }
        Icon::Check => {
            shapes.push(Shape::line(
                vec![p(2.0, 8.5), p(6.0, 12.5), p(14.0, 3.5)],
                Stroke::new(w * 1.4, color),
            ));
        }
        Icon::Sparkle => {
            // Una estrella de cuatro puntas grande y otra pequeña: cada una son
            // dos rombos (los polígonos han de ser convexos).
            let star = |cx: f32, cy: f32, big: f32, thin: f32| {
                [
                    poly(vec![
                        p(cx, cy - big),
                        p(cx + thin, cy),
                        p(cx, cy + big),
                        p(cx - thin, cy),
                    ]),
                    poly(vec![
                        p(cx - big, cy),
                        p(cx, cy - thin),
                        p(cx + big, cy),
                        p(cx, cy + thin),
                    ]),
                ]
            };
            shapes.extend(star(6.5, 9.0, 6.0, 1.6));
            shapes.extend(star(12.5, 3.5, 3.0, 0.9));
        }
        Icon::Export => {
            shapes.push(Shape::line(
                vec![p(2.0, 9.0), p(2.0, 14.0), p(14.0, 14.0), p(14.0, 9.0)],
                stroke,
            ));
            shapes.push(line(p(8.0, 2.0), p(8.0, 10.5)));
            shapes.push(Shape::line(
                vec![p(4.5, 5.5), p(8.0, 2.0), p(11.5, 5.5)],
                stroke,
            ));
        }
    }
    painter.extend(shapes);
}

/// Arco de circunferencia (grados, 0 = derecha, sentido horario en pantalla).
fn arc(center: Pos2, radius: f32, from: f32, to: f32, stroke: Stroke) -> Shape {
    let steps = 24;
    let pts = (0..=steps)
        .map(|k| {
            let a = (from + (to - from) * k as f32 / steps as f32).to_radians();
            center + vec2(a.cos(), a.sin()) * radius
        })
        .collect();
    Shape::line(pts, stroke)
}

/// Un icono suelto del tamaño de una línea de texto.
pub fn show(ui: &mut Ui, icon: Icon, color: Color32) -> Response {
    let size = ui.text_style_height(&egui::TextStyle::Body);
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint(ui.painter(), rect.shrink(1.0), icon, color);
    response
}

/// Botón con icono y texto (o solo icono si `text` está vacío).
pub fn button(ui: &mut Ui, icon: Icon, text: &str, style: ButtonStyle) -> Response {
    let (fill, fg) = match style {
        ButtonStyle::Normal => (
            ui.visuals().widgets.inactive.weak_bg_fill,
            ui.visuals().text_color(),
        ),
        ButtonStyle::Primary(c) => (c, Color32::BLACK),
        ButtonStyle::Selected => (theme::accent(), Color32::BLACK),
        ButtonStyle::Flat => (Color32::TRANSPARENT, ui.visuals().text_color()),
    };
    let font = egui::TextStyle::Button.resolve(ui.style());
    let icon_size = font.size + 2.0;
    let galley = (!text.is_empty()).then(|| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), fg)
    });
    let pad = vec2(10.0, 6.0);
    let text_w = galley.as_ref().map_or(0.0, |g| g.size().x + 7.0);
    let size = vec2(icon_size + text_w, icon_size.max(font.size)) + pad * 2.0;
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let bg = if hovered && fill != Color32::TRANSPARENT {
            fill.gamma_multiply(1.15)
        } else if hovered {
            ui.visuals().widgets.hovered.weak_bg_fill
        } else {
            fill
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
        let icon_rect = Rect::from_min_size(
            pos2(rect.left() + pad.x, rect.center().y - icon_size / 2.0),
            Vec2::splat(icon_size),
        );
        paint(ui.painter(), icon_rect.shrink(1.5), icon, fg);
        if let Some(g) = galley {
            let pos = pos2(icon_rect.right() + 7.0, rect.center().y - g.size().y / 2.0);
            ui.painter().galley(pos, g, fg);
        }
    }
    response
}

/// Estilo de [`button`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ButtonStyle {
    /// Botón normal.
    Normal,
    /// Botón destacado con ese color de fondo (texto negro).
    Primary(Color32),
    /// Seleccionado (pestaña o herramienta activa).
    Selected,
    /// Sin fondo hasta pasar el ratón.
    Flat,
}

/// Botón cuadrado de herramienta (solo icono; el nombre va en la ayuda).
pub fn tool_button(ui: &mut Ui, icon: Icon, selected: bool, tip: &str) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, tip));
    if ui.is_rect_visible(rect) {
        let (bg, fg) = if selected {
            (theme::accent(), Color32::BLACK)
        } else if response.hovered() {
            (
                ui.visuals().widgets.hovered.weak_bg_fill,
                ui.visuals().text_color(),
            )
        } else {
            (
                ui.visuals().widgets.inactive.weak_bg_fill,
                ui.visuals().text_color(),
            )
        };
        ui.painter().rect_filled(rect, CornerRadius::same(6), bg);
        paint(ui.painter(), rect.shrink(8.0), icon, fg);
    }
    response.on_hover_text(tip)
}
