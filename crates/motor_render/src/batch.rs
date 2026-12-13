//! *Batching*: convertir muchos cuadriláteros en pocas llamadas de dibujo.
//!
//! Cada llamada a la GPU (`draw`) tiene un coste fijo, así que dibujar 10 000
//! sprites con 10 000 llamadas es lentísimo. En su lugar:
//!
//! 1. Ordenamos los cuadriláteros por espacio y capa (orden **estable**: dentro
//!    de la misma capa se respeta el orden en que el juego los anotó).
//! 2. Recorremos la lista y juntamos los consecutivos que usan la misma textura
//!    en un solo *batch*: una única llamada con N instancias.
//!
//! Por eso las formas (rectángulos, círculos) y el texto comparten una misma
//! textura interna: se agrupan aunque se mezclen.

use std::ops::Range;

use bytemuck::{Pod, Zeroable};

use crate::draw::{Space, TextureId};

/// Datos de un cuadrilátero tal como los lee el *vertex shader* (ver `sprite.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct Instance {
    /// Posición del punto de anclaje.
    pub position: [f32; 2],
    /// Ancho y alto.
    pub size: [f32; 2],
    /// Punto de anclaje dentro del cuadrilátero (0..1), en el sistema del espacio.
    pub anchor: [f32; 2],
    /// Rotación en radianes.
    pub rotation: f32,
    /// Coordenadas de textura: (u0, v0, u1, v1); v0 = fila superior.
    pub uv: [f32; 4],
    /// Tinte (lineal).
    pub color: [f32; 4],
}

/// Cuadrilátero ya resuelto, listo para ordenar y agrupar.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ResolvedQuad {
    pub space: Space,
    pub layer: i32,
    pub texture: TextureId,
    pub instance: Instance,
}

/// Un grupo de instancias que se dibuja con una sola llamada.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Batch {
    pub space: Space,
    pub texture: TextureId,
    pub instances: Range<u32>,
}

/// Ordena `quads` y rellena `instances` y `batches`.
pub(crate) fn build(
    quads: &mut [ResolvedQuad],
    instances: &mut Vec<Instance>,
    batches: &mut Vec<Batch>,
) {
    instances.clear();
    batches.clear();

    // `sort_by_key` es estable: conserva el orden de anotación dentro de cada capa.
    quads.sort_by_key(|q| (q.space, q.layer));

    for quad in quads.iter() {
        let index = instances.len() as u32;
        instances.push(quad.instance);
        match batches.last_mut() {
            Some(batch) if batch.space == quad.space && batch.texture == quad.texture => {
                batch.instances.end = index + 1;
            }
            _ => batches.push(Batch {
                space: quad.space,
                texture: quad.texture,
                instances: index..index + 1,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(space: Space, layer: i32, texture: u32, tag: f32) -> ResolvedQuad {
        let mut instance = Instance::zeroed();
        instance.position = [tag, 0.0];
        ResolvedQuad {
            space,
            layer,
            texture: TextureId(texture),
            instance,
        }
    }

    fn build_all(quads: &mut [ResolvedQuad]) -> (Vec<Instance>, Vec<Batch>) {
        let mut instances = Vec::new();
        let mut batches = Vec::new();
        build(quads, &mut instances, &mut batches);
        (instances, batches)
    }

    #[test]
    fn misma_textura_consecutiva_es_un_solo_batch() {
        let mut quads: Vec<_> = (0..1000)
            .map(|i| quad(Space::World, 0, 0, i as f32))
            .collect();
        let (instances, batches) = build_all(&mut quads);
        assert_eq!(instances.len(), 1000);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].instances, 0..1000);
    }

    #[test]
    fn alternar_texturas_parte_los_batches() {
        let mut quads = vec![
            quad(Space::World, 0, 1, 0.0),
            quad(Space::World, 0, 2, 1.0),
            quad(Space::World, 0, 1, 2.0),
        ];
        let (_, batches) = build_all(&mut quads);
        assert_eq!(batches.len(), 3);
    }

    #[test]
    fn capas_ordenan_y_el_orden_de_anotacion_se_respeta() {
        let mut quads = vec![
            quad(Space::World, 5, 0, 0.0),
            quad(Space::World, -1, 0, 1.0),
            quad(Space::World, 5, 0, 2.0),
            quad(Space::World, 0, 0, 3.0),
        ];
        let (instances, batches) = build_all(&mut quads);
        let orden: Vec<f32> = instances.iter().map(|i| i.position[0]).collect();
        assert_eq!(orden, vec![1.0, 3.0, 0.0, 2.0]);
        assert_eq!(batches.len(), 1);
    }

    #[test]
    fn la_pantalla_se_dibuja_despues_del_mundo() {
        let mut quads = vec![
            quad(Space::Screen, -100, 0, 0.0),
            quad(Space::World, 100, 0, 1.0),
        ];
        let (instances, batches) = build_all(&mut quads);
        assert_eq!(instances[0].position[0], 1.0);
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].space, Space::World);
        assert_eq!(batches[1].space, Space::Screen);
    }

    #[test]
    fn la_instancia_mide_lo_que_espera_el_shader() {
        // 2 + 2 + 2 + 1 + 4 + 4 floats.
        assert_eq!(std::mem::size_of::<Instance>(), 15 * 4);
    }
}
