//! CÃ¡mara 2D.
//!
//! La cÃ¡mara decide **quÃ© parte del mundo se ve** y cÃ³mo se adapta al tamaÃ±o de
//! la ventana. En el mundo, Y apunta hacia arriba y la posiciÃ³n de la cÃ¡mara es
//! el centro de la pantalla.

use motor_core::math::{Mat4, Vec2, vec2};

/// CÃ³mo se adapta la vista al tamaÃ±o de la ventana.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scaling {
    /// 1 unidad del mundo = 1 pÃ­xel de la ventana. Ventana mÃ¡s grande = se ve mÃ¡s mundo.
    WindowPixels,
    /// Siempre se ve **al menos** un Ã¡rea de `width Ã— height` unidades, completa
    /// y sin deformar. Si la proporciÃ³n de la ventana es distinta, sobra espacio
    /// a los lados o arriba y abajo. Ideal para juegos con "resoluciÃ³n virtual"
    /// (Pong, Breakout...).
    Fit {
        /// Ancho mÃ­nimo visible, en unidades del mundo.
        width: f32,
        /// Alto mÃ­nimo visible, en unidades del mundo.
        height: f32,
    },
    /// Siempre se ven exactamente `height` unidades de alto; el ancho depende de
    /// la proporciÃ³n de la ventana. TÃ­pico en juegos de plataformas.
    FixedHeight(f32),
}

/// CÃ¡mara 2D ortogrÃ¡fica.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera2D {
    /// Punto del mundo que queda en el centro de la pantalla.
    pub position: Vec2,
    /// Acercamiento: 2.0 = todo se ve el doble de grande.
    pub zoom: f32,
    /// AdaptaciÃ³n al tamaÃ±o de la ventana.
    pub scaling: Scaling,
}

impl Default for Camera2D {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            zoom: 1.0,
            scaling: Scaling::WindowPixels,
        }
    }
}

impl Camera2D {
    /// CÃ¡mara con resoluciÃ³n virtual de `width Ã— height` (ver [`Scaling::Fit`]).
    pub fn fit(width: f32, height: f32) -> Self {
        Self {
            scaling: Scaling::Fit { width, height },
            ..Self::default()
        }
    }

    /// CÃ¡mara que siempre muestra `height` unidades de alto.
    pub fn fixed_height(height: f32) -> Self {
        Self {
            scaling: Scaling::FixedHeight(height),
            ..Self::default()
        }
    }

    /// TamaÃ±o del Ã¡rea visible, en unidades del mundo, para una ventana de `viewport` pÃ­xeles.
    pub fn visible_size(&self, viewport: (u32, u32)) -> Vec2 {
        let (w, h) = viewport_f32(viewport);
        let base = match self.scaling {
            Scaling::WindowPixels => vec2(w, h),
            Scaling::Fit { width, height } => {
                let scale = (w / width.max(f32::EPSILON)).min(h / height.max(f32::EPSILON));
                vec2(w, h) / scale
            }
            Scaling::FixedHeight(height) => vec2(w * height / h, height),
        };
        base / self.zoom.max(f32::EPSILON)
    }

    /// PÃ­xeles de pantalla que ocupa una unidad del mundo.
    pub fn pixels_per_unit(&self, viewport: (u32, u32)) -> f32 {
        let (_, h) = viewport_f32(viewport);
        h / self.visible_size(viewport).y
    }

    /// Matriz que lleva coordenadas del mundo a coordenadas de recorte de la GPU.
    pub fn view_projection(&self, viewport: (u32, u32)) -> Mat4 {
        let half = self.visible_size(viewport) * 0.5;
        let min = self.position - half;
        let max = self.position + half;
        orthographic(min.x, max.x, min.y, max.y, -1.0, 1.0)
    }

    /// Convierte una posiciÃ³n de pantalla (pÃ­xeles, Y hacia abajo, como el ratÃ³n)
    /// en una posiciÃ³n del mundo.
    pub fn screen_to_world(&self, screen: Vec2, viewport: (u32, u32)) -> Vec2 {
        let (w, h) = viewport_f32(viewport);
        let ndc = vec2(screen.x / w * 2.0 - 1.0, 1.0 - screen.y / h * 2.0);
        self.position + ndc * self.visible_size(viewport) * 0.5
    }

    /// Convierte una posiciÃ³n del mundo en una posiciÃ³n de pantalla (pÃ­xeles, Y hacia abajo).
    pub fn world_to_screen(&self, world: Vec2, viewport: (u32, u32)) -> Vec2 {
        let (w, h) = viewport_f32(viewport);
        let ndc = (world - self.position) / (self.visible_size(viewport) * 0.5);
        vec2((ndc.x + 1.0) * 0.5 * w, (1.0 - ndc.y) * 0.5 * h)
    }
}

/// Matriz para el espacio de pantalla: pÃ­xeles, origen arriba a la izquierda, Y hacia abajo.
pub fn screen_projection(viewport: (u32, u32)) -> Mat4 {
    let (w, h) = viewport_f32(viewport);
    orthographic(0.0, w, h, 0.0, -1.0, 1.0)
}

/// Proyección ortográfica para wgpu: Y hacia arriba en NDC y profundidad en [0, 1]
/// (la misma convención que DirectX).
fn orthographic(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Mat4 {
    glam::camera::rh::proj::directx::orthographic(left, right, bottom, top, near, far)
}

fn viewport_f32(viewport: (u32, u32)) -> (f32, f32) {
    (viewport.0.max(1) as f32, viewport.1.max(1) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn casi(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-3
    }

    #[test]
    fn pixeles_de_ventana() {
        let cam = Camera2D::default();
        assert_eq!(cam.visible_size((800, 600)), vec2(800.0, 600.0));
        assert_eq!(cam.pixels_per_unit((800, 600)), 1.0);
    }

    #[test]
    fn fit_mantiene_el_area_virtual_completa() {
        let cam = Camera2D::fit(800.0, 600.0);
        // Ventana panorÃ¡mica: sobra espacio a los lados, el alto es exacto.
        let v = cam.visible_size((1920, 1080));
        assert!((v.y - 600.0).abs() < 1e-3);
        assert!(v.x > 800.0);
        // Ventana alta: sobra arriba y abajo, el ancho es exacto.
        let v = cam.visible_size((600, 1000));
        assert!((v.x - 800.0).abs() < 1e-3);
        assert!(v.y > 600.0);
    }

    #[test]
    fn zoom_reduce_el_area_visible() {
        let mut cam = Camera2D::fixed_height(100.0);
        cam.zoom = 2.0;
        assert!((cam.visible_size((1000, 500)).y - 50.0).abs() < 1e-3);
    }

    #[test]
    fn pantalla_y_mundo_son_inversas() {
        let mut cam = Camera2D::fit(800.0, 600.0);
        cam.position = vec2(100.0, -50.0);
        let viewport = (1280, 720);
        // El centro de la pantalla es la posiciÃ³n de la cÃ¡mara.
        assert!(casi(
            cam.screen_to_world(vec2(640.0, 360.0), viewport),
            cam.position
        ));
        // La esquina superior izquierda de la pantalla queda arriba a la izquierda en el mundo.
        let tl = cam.screen_to_world(Vec2::ZERO, viewport);
        assert!(tl.x < cam.position.x && tl.y > cam.position.y);
        // Ida y vuelta.
        let p = vec2(123.0, 45.0);
        assert!(casi(
            cam.world_to_screen(cam.screen_to_world(p, viewport), viewport),
            p
        ));
    }

    #[test]
    fn la_proyeccion_lleva_los_bordes_visibles_a_menos_uno_y_uno() {
        let cam = Camera2D::fit(800.0, 600.0);
        let m = cam.view_projection((800, 600));
        let esquina = m.project_point3(vec2(400.0, 300.0).extend(0.0));
        assert!((esquina.x - 1.0).abs() < 1e-5 && (esquina.y - 1.0).abs() < 1e-5);
        let s = screen_projection((800, 600)).project_point3(vec2(0.0, 0.0).extend(0.0));
        assert!((s.x + 1.0).abs() < 1e-5 && (s.y - 1.0).abs() < 1e-5);
    }
}
