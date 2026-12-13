//! Mundo de Motor: entidades y componentes (ECS con [`hecs`]), jerarquía de
//! transformaciones, física 2D, mapas de tiles y escenas en JSON.

pub mod components;
pub mod physics;
pub mod scene;
pub mod systems;
pub mod tilemap;

pub use components::{
    GlobalTransform, Name, Parent, PrevTransform, SpriteAnimator, SpriteRenderer, Tags, Transform,
};
pub use hecs::{self, Entity, World};
pub use physics::{BodyKind, CharacterController, Collider, Physics, RigidBody, Shape};
pub use scene::{
    ComponentRegistry, LoadedScene, SceneAssets, SceneError, load_scene, spawn_entity, spawn_prefab,
};
pub use tilemap::TileMap;

/// Hijos directos de una entidad (las que tienen `Parent(entity)`).
pub fn children(world: &World, entity: Entity) -> Vec<Entity> {
    world
        .query::<(Entity, &Parent)>()
        .iter()
        .filter(|(_, p)| p.0 == entity)
        .map(|(e, _)| e)
        .collect()
}

/// La entidad y todos sus descendientes (hijos, nietos...), la entidad primero.
pub fn descendants(world: &World, entity: Entity) -> Vec<Entity> {
    let mut out = vec![entity];
    let mut i = 0;
    while i < out.len() {
        let parent = out[i];
        for child in children(world, parent) {
            if !out.contains(&child) {
                out.push(child);
            }
        }
        i += 1;
    }
    out
}

/// Borra una entidad junto con todos sus descendientes.
pub fn despawn_recursive(world: &mut World, entity: Entity) {
    for e in descendants(world, entity) {
        let _ = world.despawn(e);
    }
}

/// Mueve una entidad al instante, sin que el dibujo interpole desde la
/// posición anterior (útil al reaparecer o cambiar de nivel).
pub fn teleport(world: &mut World, entity: Entity, position: motor_core::Vec2) {
    if let Ok((t, prev)) =
        world.query_one_mut::<(&mut Transform, Option<&mut PrevTransform>)>(entity)
    {
        t.position = position;
        if let Some(prev) = prev {
            prev.0.position = position;
        }
    }
}
