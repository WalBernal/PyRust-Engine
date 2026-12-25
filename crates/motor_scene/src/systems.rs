//! Sistemas que el motor ejecuta automáticamente cada cuadro.

use std::collections::HashMap;

use hecs::{Entity, World};
use motor_core::math::Rect;
use motor_render::{DrawList, Sprite};

use crate::components::{
    GlobalTransform, Parent, PrevTransform, SpriteAnimator, SpriteRenderer, Transform,
};
use crate::tilemap::TileMap;

/// Límite de profundidad de la jerarquía (protege contra ciclos padre ↔ hijo).
const MAX_DEPTH: usize = 64;

/// Copia `Transform` en `PrevTransform`. Se llama al **empezar** cada paso fijo.
pub fn store_previous_transforms(world: &mut World) {
    for (t, prev) in world.query_mut::<(&Transform, &mut PrevTransform)>() {
        prev.0 = *t;
    }
}

/// Calcula el [`GlobalTransform`] de cada entidad a partir de su `Transform`
/// local y el de sus padres. `alpha` interpola con el paso fijo anterior.
///
/// Casi todas las entidades no tienen padre: para ellas la global es la local
/// (interpolada) y se escribe directamente, sin memoria extra. Solo las que
/// tienen padre necesitan subir por la jerarquía.
pub fn propagate_transforms(world: &mut World, alpha: f32) {
    // 0. Entidades nuevas: les añadimos el componente (solo pasa una vez).
    let missing: Vec<Entity> = world
        .query_mut::<Entity>()
        .with::<&Transform>()
        .without::<&GlobalTransform>()
        .into_iter()
        .collect();
    for entity in missing {
        let _ = world.insert_one(entity, GlobalTransform::default());
    }

    // 1. Sin padre: global = local interpolada.
    for (t, prev, global) in world
        .query_mut::<(&Transform, Option<&PrevTransform>, &mut GlobalTransform)>()
        .without::<&Parent>()
    {
        global.0 = prev.map_or(*t, |p| p.0.lerp(t, alpha));
    }

    // 2. Con padre. La memoria de las listas se reutiliza de un cuadro a otro.
    SCRATCH.with_borrow_mut(|scratch| {
        let Scratch { children, globals } = scratch;
        children.clear();
        globals.clear();
        children.extend(
            world
                .query_mut::<(Entity, &Transform, Option<&PrevTransform>, &Parent)>()
                .into_iter()
                .map(|(e, t, prev, parent)| (e, prev.map_or(*t, |p| p.0.lerp(t, alpha)), parent.0)),
        );
        if children.is_empty() {
            return;
        }

        // 2a. Lo normal: el padre no tiene padre, así que su global ya está
        // calculada (paso 1). Los nietos y más abajo se dejan para después.
        let mut deep: HashMap<Entity, (Transform, Entity)> = HashMap::new();
        for &(entity, local, parent) in children.iter() {
            if world.satisfies::<&Parent>(parent) {
                deep.insert(entity, (local, parent));
            } else {
                let global =
                    parent_global(world, parent).map_or(local, |p| Transform::compose(&p, &local));
                globals.push((entity, global));
            }
        }
        write_globals(world, globals);
        if deep.is_empty() {
            return;
        }

        // 2b. Nietos y más abajo: se sube por la jerarquía (con memoria).
        let mut resolved: HashMap<Entity, Transform> = HashMap::with_capacity(deep.len());
        for &entity in deep.keys() {
            resolve(world, entity, &deep, &mut resolved, 0);
        }
        globals.clear();
        globals.extend(resolved);
        write_globals(world, globals);
    });
}

/// Listas que [`propagate_transforms`] reutiliza entre cuadros.
#[derive(Default)]
struct Scratch {
    children: Vec<(Entity, Transform, Entity)>,
    globals: Vec<(Entity, Transform)>,
}

thread_local! {
    static SCRATCH: std::cell::RefCell<Scratch> = std::cell::RefCell::new(Scratch::default());
}

fn write_globals(world: &mut World, globals: &[(Entity, Transform)]) {
    for &(entity, global) in globals {
        if let Ok(mut g) = world.get::<&mut GlobalTransform>(entity) {
            g.0 = global;
        }
    }
}

/// Global de un padre ya calculado. `None` si no tiene transformación (o ya
/// no existe): entonces el hijo se queda con la suya.
fn parent_global(world: &World, parent: Entity) -> Option<Transform> {
    world
        .get::<&GlobalTransform>(parent)
        .ok()
        .filter(|_| world.satisfies::<&Transform>(parent))
        .map(|g| g.0)
}

fn resolve(
    world: &World,
    entity: Entity,
    children: &HashMap<Entity, (Transform, Entity)>,
    resolved: &mut HashMap<Entity, Transform>,
    depth: usize,
) -> Transform {
    if let Some(done) = resolved.get(&entity) {
        return *done;
    }
    let Some(&(local, parent)) = children.get(&entity) else {
        return Transform::default();
    };
    let parent_global = if children.contains_key(&parent) {
        // El padre también está a medio resolver (el límite protege contra ciclos).
        (depth < MAX_DEPTH).then(|| resolve(world, parent, children, resolved, depth + 1))
    } else {
        // El padre ya está resuelto (pasos 1 y 2a).
        parent_global(world, parent)
    };
    let global = parent_global.map_or(local, |p| Transform::compose(&p, &local));
    resolved.insert(entity, global);
    global
}

/// Avanza las animaciones y actualiza el cuadro de cada sprite animado.
pub fn animate_sprites(world: &mut World, dt: f32) {
    for (animator, sprite) in world.query_mut::<(&mut SpriteAnimator, &mut SpriteRenderer)>() {
        animator.time += dt * animator.speed;
        if let Some(frame) = animator.frame() {
            sprite.frame = frame;
        }
    }
}

/// Dibuja los sprites con [`SpriteRenderer`] que caen dentro de `view`
/// (los de fuera ni se anotan: *culling*).
pub fn draw_sprites(world: &World, draw: &mut DrawList, view: Rect) {
    let mut culled = 0u64;
    for (global, sprite) in world.query::<(&GlobalTransform, &SpriteRenderer)>().iter() {
        if !sprite.visible {
            continue;
        }
        let t = &global.0;
        // Sea cual sea el anclaje y el giro, el sprite cabe en un círculo de
        // radio igual a su diagonal alrededor de su posición.
        let radius = (sprite.size * t.scale).length();
        if t.position.x + radius < view.min.x
            || t.position.x - radius > view.max.x
            || t.position.y + radius < view.min.y
            || t.position.y - radius > view.max.y
        {
            culled += 1;
            continue;
        }
        let mut s = Sprite::new(sprite.texture)
            .at(t.position)
            .size(sprite.size * t.scale)
            .rotation(t.rotation)
            .color(sprite.color)
            .anchor(sprite.anchor)
            .flip_x(sprite.flip_x)
            .flip_y(sprite.flip_y)
            .layer(sprite.layer);
        if let Some(sheet) = sprite.sheet {
            s = s.region(sheet.region(sprite.frame));
        }
        draw.sprite(s);
    }
    motor_core::profile::counter("sprites fuera de cámara", culled);
}

/// Dibuja los mapas de tiles. Solo se dibujan los tiles que caen dentro de `view`.
pub fn draw_tilemaps(world: &World, draw: &mut DrawList, view: Rect) {
    for (global, map) in world.query::<(&GlobalTransform, &TileMap)>().iter() {
        map.draw(draw, global.0.position, view);
    }
}

/// Dibuja contornos de depuración para los colisionadores y sensores (`F2`).
pub fn draw_debug_colliders(world: &World, draw: &mut DrawList) {
    use crate::physics::{CharacterController, Collider, Shape};
    use motor_core::Color;
    use motor_core::math::vec2;

    let prev_layer = draw.layer();
    draw.set_layer(i32::MAX - 50);
    for (entity, global, col) in world
        .query::<(Entity, &GlobalTransform, &Collider)>()
        .iter()
    {
        let center = global.0.position + col.offset;
        let is_char = world.satisfies::<&CharacterController>(entity);
        let color = if col.sensor {
            Color::srgb_u8(255, 209, 102) // ámbar: sensor
        } else if is_char {
            Color::srgb_u8(58, 209, 224) // cian: personaje
        } else {
            Color::srgb_u8(125, 224, 142) // verde: colisionador sólido
        };
        match col.shape {
            Shape::Box { size } => {
                draw.rect_outline(center, size, 1.0, color);
            }
            Shape::Circle { radius } => {
                draw.rect_outline(center, vec2(radius * 2.0, radius * 2.0), 1.0, color);
                draw.circle(center, radius, color.with_alpha(0.22));
            }
            Shape::Capsule { height, radius } => {
                draw.rect_outline(center, vec2(radius * 2.0, height), 1.0, color);
            }
        }
    }
    draw.set_layer(prev_layer);
}

#[cfg(test)]
mod tests {
    use super::*;
    use motor_core::math::{Vec2, vec2};

    #[test]
    fn la_jerarquia_se_propaga_e_interpola() {
        let mut world = World::new();
        let padre = world.spawn((
            Transform::from_xy(100.0, 0.0),
            PrevTransform(Transform::from_xy(0.0, 0.0)),
        ));
        let hijo = world.spawn((Transform::from_xy(0.0, 10.0), Parent(padre)));

        propagate_transforms(&mut world, 0.5);

        let g_padre = world.get::<&GlobalTransform>(padre).unwrap().0;
        let g_hijo = world.get::<&GlobalTransform>(hijo).unwrap().0;
        assert_eq!(g_padre.position, vec2(50.0, 0.0)); // a medio camino
        assert_eq!(g_hijo.position, vec2(50.0, 10.0)); // sigue al padre
    }

    #[test]
    fn un_ciclo_de_padres_no_cuelga_el_motor() {
        let mut world = World::new();
        let a = world.spawn((Transform::from_xy(1.0, 0.0),));
        let b = world.spawn((Transform::from_xy(1.0, 0.0), Parent(a)));
        world.insert_one(a, Parent(b)).unwrap();
        propagate_transforms(&mut world, 1.0);
        assert!(world.get::<&GlobalTransform>(a).is_ok());
    }

    #[test]
    fn nietos_y_padres_que_ya_no_existen() {
        let mut world = World::new();
        let abuelo = world.spawn((Transform::from_xy(10.0, 0.0),));
        let padre = world.spawn((Transform::from_xy(0.0, 5.0), Parent(abuelo)));
        let nieto = world.spawn((Transform::from_xy(1.0, 1.0), Parent(padre)));
        let huerfano = world.spawn((Transform::from_xy(3.0, 3.0), Parent(abuelo)));
        propagate_transforms(&mut world, 1.0);
        let global = |w: &World, e| w.get::<&GlobalTransform>(e).unwrap().0.position;
        assert_eq!(global(&world, nieto), vec2(11.0, 6.0));

        // Se mueve el abuelo: todo lo de debajo lo sigue en el cuadro siguiente.
        world.get::<&mut Transform>(abuelo).unwrap().position = vec2(20.0, 0.0);
        propagate_transforms(&mut world, 1.0);
        assert_eq!(global(&world, nieto), vec2(21.0, 6.0));
        assert_eq!(global(&world, huerfano), vec2(23.0, 3.0));

        // Sin abuelo, el padre y el huérfano se quedan con su transformación local.
        world.despawn(abuelo).unwrap();
        propagate_transforms(&mut world, 1.0);
        assert_eq!(global(&world, huerfano), vec2(3.0, 3.0));
        assert_eq!(global(&world, nieto), vec2(1.0, 6.0));
    }

    #[test]
    fn los_sprites_fuera_de_la_camara_no_se_dibujan() {
        let mut world = World::new();
        let sprite = SpriteRenderer::new(motor_render::TextureId::WHITE, vec2(10.0, 10.0));
        for x in [0.0, 95.0, 200.0, -400.0] {
            world.spawn((Transform::from_xy(x, 0.0), sprite));
        }
        // Grande y lejos, pero tan grande que asoma: se dibuja.
        let big = SpriteRenderer::new(motor_render::TextureId::WHITE, vec2(500.0, 500.0));
        world.spawn((Transform::from_xy(450.0, 0.0), big));
        propagate_transforms(&mut world, 1.0);
        let mut draw = DrawList::default();
        let view = Rect::from_center_size(Vec2::ZERO, vec2(200.0, 200.0));
        draw_sprites(&world, &mut draw, view);
        assert_eq!(draw.len(), 3, "dentro, en el borde y el grande");
    }

    #[test]
    fn guardar_la_transformacion_anterior() {
        let mut world = World::new();
        let e = world.spawn((Transform::from_xy(5.0, 5.0), PrevTransform::default()));
        store_previous_transforms(&mut world);
        assert_eq!(
            world.get::<&PrevTransform>(e).unwrap().0.position,
            vec2(5.0, 5.0)
        );
    }
}
