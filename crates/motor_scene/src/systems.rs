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
pub fn propagate_transforms(world: &mut World, alpha: f32) {
    // 1. Transformaciones locales (interpoladas) y padres.
    let mut locals: HashMap<Entity, (Transform, Option<Entity>)> = HashMap::new();
    for (entity, t, prev, parent) in
        world.query_mut::<(Entity, &Transform, Option<&PrevTransform>, Option<&Parent>)>()
    {
        let local = prev.map_or(*t, |p| p.0.lerp(t, alpha));
        locals.insert(entity, (local, parent.map(|p| p.0)));
    }

    // 2. Resolver cada entidad subiendo por sus padres (con memoria).
    let mut globals: HashMap<Entity, Transform> = HashMap::with_capacity(locals.len());
    for &entity in locals.keys() {
        resolve(entity, &locals, &mut globals, 0);
    }

    // 3. Escribir los resultados (añadiendo el componente donde falte).
    let mut missing = Vec::new();
    for (&entity, global) in &globals {
        match world.get::<&mut GlobalTransform>(entity) {
            Ok(mut g) => g.0 = *global,
            Err(_) => missing.push((entity, *global)),
        }
    }
    for (entity, global) in missing {
        let _ = world.insert_one(entity, GlobalTransform(global));
    }
}

fn resolve(
    entity: Entity,
    locals: &HashMap<Entity, (Transform, Option<Entity>)>,
    globals: &mut HashMap<Entity, Transform>,
    depth: usize,
) -> Transform {
    if let Some(done) = globals.get(&entity) {
        return *done;
    }
    let Some(&(local, parent)) = locals.get(&entity) else {
        return Transform::default();
    };
    let global = match parent {
        Some(parent) if depth < MAX_DEPTH && locals.contains_key(&parent) => {
            let parent_global = resolve(parent, locals, globals, depth + 1);
            Transform::compose(&parent_global, &local)
        }
        _ => local,
    };
    globals.insert(entity, global);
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

/// Dibuja todos los sprites con [`SpriteRenderer`].
pub fn draw_sprites(world: &World, draw: &mut DrawList) {
    for (global, sprite) in world.query::<(&GlobalTransform, &SpriteRenderer)>().iter() {
        if !sprite.visible {
            continue;
        }
        let t = &global.0;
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
}

/// Dibuja los mapas de tiles. Solo se dibujan los tiles que caen dentro de `view`.
pub fn draw_tilemaps(world: &World, draw: &mut DrawList, view: Rect) {
    for (global, map) in world.query::<(&GlobalTransform, &TileMap)>().iter() {
        map.draw(draw, global.0.position, view);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use motor_core::math::vec2;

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
