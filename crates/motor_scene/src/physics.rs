//! Física 2D con [rapier](https://rapier.rs).
//!
//! Se trabaja directamente en unidades del mundo (normalmente píxeles):
//! `length_unit` le dice a rapier cuánto mide "un metro" para que sus
//! tolerancias internas tengan sentido a esa escala.
//!
//! Añade a una entidad un [`Collider`] (y opcionalmente un [`RigidBody`] o un
//! [`CharacterController`]) y el motor crea el cuerpo físico por ti, lo
//! simula en cada paso fijo y copia la posición resultante en su `Transform`.

use std::collections::HashMap;

use hecs::{Entity, World};
use motor_core::math::{Vec2, vec2};
use rapier2d::control::{CharacterLength, KinematicCharacterController};
use rapier2d::prelude::{
    ActiveCollisionTypes, ColliderBuilder, PhysicsWorld, QueryFilter, RigidBodyBuilder,
    RigidBodyHandle,
};

use crate::components::Transform;
use crate::tilemap::TileMap;

type RVec = rapier2d::math::Vector;

fn to_rapier(v: Vec2) -> RVec {
    RVec::new(v.x, v.y)
}

fn from_rapier(v: RVec) -> Vec2 {
    vec2(v.x, v.y)
}

/// Tipo de cuerpo rígido.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BodyKind {
    /// Lo mueven las fuerzas y la gravedad (cajas, pelotas...).
    #[default]
    Dynamic,
    /// No se mueve nunca (suelo, paredes).
    Fixed,
    /// Lo mueve el juego cambiando su `Transform` (plataformas móviles).
    Kinematic,
}

/// Componente: cuerpo rígido.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RigidBody {
    /// Tipo de cuerpo.
    pub kind: BodyKind,
    /// Multiplicador de la gravedad (0 = flota).
    pub gravity_scale: f32,
    /// Impide que gire (típico en personajes).
    pub lock_rotation: bool,
    /// Velocidad inicial.
    pub velocity: Vec2,
}

impl RigidBody {
    /// Cuerpo de un tipo con los valores por defecto.
    pub fn new(kind: BodyKind) -> Self {
        Self {
            kind,
            gravity_scale: 1.0,
            lock_rotation: false,
            velocity: Vec2::ZERO,
        }
    }
}

/// Forma de un colisionador.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Shape {
    /// Rectángulo de tamaño `size` (ancho, alto).
    Box {
        /// Ancho y alto.
        size: Vec2,
    },
    /// Círculo.
    Circle {
        /// Radio.
        radius: f32,
    },
    /// Cápsula vertical: un rectángulo con semicírculos arriba y abajo.
    Capsule {
        /// Altura total (incluye los semicírculos).
        height: f32,
        /// Radio (la mitad del ancho).
        radius: f32,
    },
}

/// Componente: forma con la que la entidad choca.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Collider {
    /// Forma.
    pub shape: Shape,
    /// Desplazamiento respecto a la posición de la entidad.
    pub offset: Vec2,
    /// Un sensor detecta solapamientos pero no empuja (monedas, trampas, metas).
    pub sensor: bool,
    /// Rozamiento.
    pub friction: f32,
    /// Rebote (0 = nada, 1 = rebote perfecto).
    pub restitution: f32,
}

impl Collider {
    /// Colisionador con una forma y valores por defecto.
    pub fn new(shape: Shape) -> Self {
        Self {
            shape,
            offset: Vec2::ZERO,
            sensor: false,
            friction: 0.5,
            restitution: 0.0,
        }
    }

    /// Rectángulo.
    pub fn rect(width: f32, height: f32) -> Self {
        Self::new(Shape::Box {
            size: vec2(width, height),
        })
    }

    /// Círculo.
    pub fn circle(radius: f32) -> Self {
        Self::new(Shape::Circle { radius })
    }

    /// Convierte el colisionador en sensor.
    pub fn as_sensor(mut self) -> Self {
        self.sensor = true;
        self
    }

    fn builder(&self) -> ColliderBuilder {
        let builder = match self.shape {
            Shape::Box { size } => ColliderBuilder::cuboid(size.x * 0.5, size.y * 0.5),
            Shape::Circle { radius } => ColliderBuilder::ball(radius),
            Shape::Capsule { height, radius } => {
                ColliderBuilder::capsule_y(((height * 0.5) - radius).max(0.0), radius)
            }
        };
        let mut builder = builder
            .translation(to_rapier(self.offset))
            .sensor(self.sensor)
            .friction(self.friction)
            .restitution(self.restitution);
        if self.sensor {
            // Que los sensores detecten también cuerpos cinemáticos y fijos.
            builder = builder.active_collision_types(ActiveCollisionTypes::all());
        }
        builder
    }
}

/// Componente: personaje movido con un controlador cinemático.
///
/// Es la forma habitual de mover al jugador en un plataformas: el juego
/// decide la velocidad (correr, saltar) y el motor la aplica deslizándose por
/// las paredes y detectando el suelo, sin que el personaje rebote ni gire.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharacterController {
    /// Velocidad en unidades por segundo. El juego la cambia; el motor le
    /// suma la gravedad y la corrige al chocar.
    pub velocity: Vec2,
    /// Multiplicador de la gravedad del mundo.
    pub gravity_scale: f32,
    /// ¿Está apoyado en el suelo? (Lo escribe el motor.)
    pub grounded: bool,
    /// ¿Chocó con el techo en el último paso? (Lo escribe el motor.)
    pub hit_ceiling: bool,
    /// ¿Chocó con una pared en el último paso? (Lo escribe el motor.)
    pub hit_wall: bool,
}

impl Default for CharacterController {
    fn default() -> Self {
        Self {
            velocity: Vec2::ZERO,
            gravity_scale: 1.0,
            grounded: false,
            hit_ceiling: false,
            hit_wall: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Handles {
    body: RigidBodyHandle,
    kind: BodyKind,
    /// Posición que el motor escribió en el `Transform` la última vez; si el
    /// juego la cambió, se interpreta como un teletransporte.
    synced: Vec2,
}

/// Recurso de física: el mundo de rapier más la relación entidad ↔ cuerpo.
pub struct Physics {
    /// Mundo de rapier (accesible para usos avanzados).
    pub world: PhysicsWorld,
    /// Gravedad en unidades por segundo².
    pub gravity: Vec2,
    controller: KinematicCharacterController,
    handles: HashMap<Entity, Handles>,
}

impl Default for Physics {
    fn default() -> Self {
        Self::new(vec2(0.0, -980.0), 32.0)
    }
}

impl std::fmt::Debug for Physics {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Physics")
            .field("gravity", &self.gravity)
            .field("bodies", &self.handles.len())
            .finish()
    }
}

impl Physics {
    /// Física con una gravedad y una escala (`length_unit` = unidades por "metro").
    pub fn new(gravity: Vec2, length_unit: f32) -> Self {
        let mut world = PhysicsWorld::new();
        world.integration_parameters.length_unit = length_unit;
        let controller = KinematicCharacterController {
            up: RVec::Y,
            offset: CharacterLength::Absolute(0.02 * length_unit),
            snap_to_ground: Some(CharacterLength::Absolute(0.25 * length_unit)),
            ..KinematicCharacterController::default()
        };
        Self {
            world,
            gravity,
            controller,
            handles: HashMap::new(),
        }
    }

    /// Borra todos los cuerpos (por ejemplo, al cambiar de nivel).
    pub fn clear(&mut self) {
        let gravity = self.gravity;
        let unit = self.world.integration_parameters.length_unit;
        *self = Self::new(gravity, unit);
    }

    /// Número de cuerpos simulados.
    pub fn body_count(&self) -> usize {
        self.handles.len()
    }

    /// Avanza la simulación `dt` segundos y sincroniza con el ECS.
    pub fn step(&mut self, world: &mut World, dt: f32) {
        self.world.gravity = to_rapier(self.gravity);
        self.world.integration_parameters.dt = dt;

        self.remove_despawned(world);
        self.create_missing(world);
        self.push_transforms(world);
        self.move_characters(world, dt);
        self.world.step();
        self.pull_transforms(world);
    }

    /// Velocidad de un cuerpo dinámico.
    pub fn velocity(&self, entity: Entity) -> Option<Vec2> {
        let h = self.handles.get(&entity)?;
        self.world
            .bodies
            .get(h.body)
            .map(|b| from_rapier(b.linvel()))
    }

    /// Cambia la velocidad de un cuerpo dinámico.
    pub fn set_velocity(&mut self, entity: Entity, velocity: Vec2) {
        if let Some(h) = self.handles.get(&entity)
            && let Some(body) = self.world.bodies.get_mut(h.body)
        {
            body.set_linvel(to_rapier(velocity), true);
        }
    }

    /// Aplica un impulso (cambio instantáneo de velocidad × masa) a un cuerpo dinámico.
    pub fn apply_impulse(&mut self, entity: Entity, impulse: Vec2) {
        if let Some(h) = self.handles.get(&entity)
            && let Some(body) = self.world.bodies.get_mut(h.body)
        {
            body.apply_impulse(to_rapier(impulse), true);
        }
    }

    /// Entidades cuyos colisionadores se solapan con los de `entity`
    /// (útil con sensores: monedas, pinchos, metas...).
    pub fn overlapping(&self, entity: Entity) -> Vec<Entity> {
        let mut out = Vec::new();
        let Some(h) = self.handles.get(&entity) else {
            return out;
        };
        let Some(body) = self.world.bodies.get(h.body) else {
            return out;
        };
        for &collider in body.colliders() {
            for (h1, c1, _h2, c2, intersecting) in self.world.intersection_pairs_with(collider) {
                if !intersecting {
                    continue;
                }
                let other = if h1 == collider { c2 } else { c1 };
                if let Some(e) = entity_from_user_data(other.user_data)
                    && e != entity
                    && !out.contains(&e)
                {
                    out.push(e);
                }
            }
        }
        out
    }

    /// Entidades que tocan a `entity`: las que se solapan con sus sensores y
    /// las que chocan con ella (contactos entre cuerpos sólidos).
    ///
    /// Nota: rapier no calcula contactos entre un cuerpo cinemático (como un
    /// personaje) y uno fijo; para eso están `grounded` y `hit_wall`.
    pub fn touching(&self, entity: Entity) -> Vec<Entity> {
        let mut out = self.overlapping(entity);
        let Some(h) = self.handles.get(&entity) else {
            return out;
        };
        let Some(body) = self.world.bodies.get(h.body) else {
            return out;
        };
        for &collider in body.colliders() {
            for pair in self.world.contact_pairs_with(collider) {
                if !pair.has_any_active_contact() {
                    continue;
                }
                let other = if pair.collider1 == collider {
                    pair.collider2
                } else {
                    pair.collider1
                };
                if let Some(c) = self.world.colliders.get(other)
                    && let Some(e) = entity_from_user_data(c.user_data)
                    && e != entity
                    && !out.contains(&e)
                {
                    out.push(e);
                }
            }
        }
        out
    }

    /// Lanza un rayo y devuelve la primera entidad sólida que toca y el punto.
    pub fn raycast(
        &self,
        origin: Vec2,
        direction: Vec2,
        max_distance: f32,
    ) -> Option<(Entity, Vec2)> {
        let dir = direction.normalize_or_zero();
        if dir == Vec2::ZERO {
            return None;
        }
        let ray = rapier2d::parry::query::Ray::new(to_rapier(origin), to_rapier(dir));
        let filter = QueryFilter::default().exclude_sensors();
        let (handle, toi) = self.world.cast_ray(&ray, max_distance, true, filter)?;
        let collider = self.world.colliders.get(handle)?;
        let entity = entity_from_user_data(collider.user_data)?;
        Some((entity, origin + dir * toi))
    }

    // --- Sincronización con el ECS --------------------------------------------

    fn remove_despawned(&mut self, world: &World) {
        let dead: Vec<Entity> = self
            .handles
            .keys()
            .copied()
            .filter(|e| !world.contains(*e))
            .collect();
        for e in dead {
            if let Some(h) = self.handles.remove(&e) {
                self.world.remove_body_with_colliders(h.body, true);
            }
        }
    }

    fn create_missing(&mut self, world: &mut World) {
        let mut new_bodies = Vec::new();
        for (entity, transform, collider, body, character) in world.query_mut::<(
            Entity,
            &Transform,
            &Collider,
            Option<&RigidBody>,
            Option<&CharacterController>,
        )>() {
            if self.handles.contains_key(&entity) {
                continue;
            }
            let kind = if character.is_some() {
                BodyKind::Kinematic
            } else {
                body.map_or(BodyKind::Fixed, |b| b.kind)
            };
            let mut builder = match kind {
                BodyKind::Dynamic => RigidBodyBuilder::dynamic(),
                BodyKind::Fixed => RigidBodyBuilder::fixed(),
                BodyKind::Kinematic => RigidBodyBuilder::kinematic_position_based(),
            }
            .translation(to_rapier(transform.position))
            .rotation(transform.rotation)
            .user_data(entity_user_data(entity));
            if let Some(b) = body {
                builder = builder
                    .gravity_scale(b.gravity_scale)
                    .linvel(to_rapier(b.velocity));
                if b.lock_rotation {
                    builder = builder.lock_rotations();
                }
            }
            new_bodies.push((entity, builder, *collider, transform.position, kind));
        }
        for (entity, builder, collider, position, kind) in new_bodies {
            let collider = collider.builder().user_data(entity_user_data(entity));
            let (body, _) = self.world.insert(builder, collider);
            self.handles.insert(
                entity,
                Handles {
                    body,
                    kind,
                    synced: position,
                },
            );
        }

        // Mapas de tiles: un cuerpo fijo con un rectángulo por zona sólida.
        let mut maps = Vec::new();
        for (entity, transform, map) in world.query_mut::<(Entity, &Transform, &TileMap)>() {
            if !self.handles.contains_key(&entity) {
                maps.push((entity, transform.position, map.solid_rects()));
            }
        }
        for (entity, position, rects) in maps {
            let body = self.world.insert_body(
                RigidBodyBuilder::fixed()
                    .translation(to_rapier(position))
                    .user_data(entity_user_data(entity)),
            );
            for rect in rects {
                let half = rect.half_size();
                let collider = ColliderBuilder::cuboid(half.x, half.y)
                    .translation(to_rapier(rect.center()))
                    .friction(0.0)
                    .user_data(entity_user_data(entity));
                self.world.insert_collider(collider, Some(body));
            }
            self.handles.insert(
                entity,
                Handles {
                    body,
                    kind: BodyKind::Fixed,
                    synced: position,
                },
            );
        }
    }

    /// Lleva al motor físico los cambios que el juego hizo en los `Transform`.
    fn push_transforms(&mut self, world: &World) {
        for (&entity, h) in &mut self.handles {
            let Ok(t) = world.get::<&Transform>(entity) else {
                continue;
            };
            let Some(body) = self.world.bodies.get_mut(h.body) else {
                continue;
            };
            let is_character = world.satisfies::<&CharacterController>(entity);
            if h.kind == BodyKind::Kinematic && !is_character {
                body.set_next_kinematic_translation(to_rapier(t.position));
            } else if t.position != h.synced {
                // El juego movió la entidad a mano: teletransporte.
                body.set_translation(to_rapier(t.position), true);
                if is_character {
                    body.set_next_kinematic_translation(to_rapier(t.position));
                }
            }
        }
    }

    fn move_characters(&mut self, world: &mut World, dt: f32) {
        let gravity = self.gravity;
        for (entity, character) in world.query_mut::<(Entity, &mut CharacterController)>() {
            let Some(h) = self.handles.get(&entity) else {
                continue;
            };
            let Some(body) = self.world.bodies.get(h.body) else {
                continue;
            };
            let Some(&collider_handle) = body.colliders().first() else {
                continue;
            };
            let Some(collider) = self.world.colliders.get(collider_handle) else {
                continue;
            };

            character.velocity += gravity * character.gravity_scale * dt;
            let desired = character.velocity * dt;

            let filter = QueryFilter::default()
                .exclude_sensors()
                .exclude_rigid_body(h.body);
            let queries = self.world.query_pipeline_with_filter(filter);
            let moved = self.controller.move_shape(
                dt,
                &queries,
                collider.shape(),
                collider.position(),
                to_rapier(desired),
                |_| {},
            );
            let applied = from_rapier(moved.translation);

            character.grounded = moved.grounded;
            character.hit_ceiling = desired.y > 0.0 && applied.y < desired.y * 0.5;
            character.hit_wall = desired.x.abs() > 1e-4 && applied.x.abs() < desired.x.abs() * 0.5;
            if (character.grounded && character.velocity.y < 0.0)
                || (character.hit_ceiling && character.velocity.y > 0.0)
            {
                character.velocity.y = 0.0;
            }

            let target = from_rapier(body.translation()) + applied;
            if let Some(body) = self.world.bodies.get_mut(h.body) {
                body.set_next_kinematic_translation(to_rapier(target));
            }
        }
    }

    /// Copia en los `Transform` las posiciones calculadas por la física.
    fn pull_transforms(&mut self, world: &mut World) {
        for (&entity, h) in &mut self.handles {
            if h.kind == BodyKind::Fixed {
                continue;
            }
            let Some(body) = self.world.bodies.get(h.body) else {
                continue;
            };
            let Ok(mut t) = world.get::<&mut Transform>(entity) else {
                continue;
            };
            t.position = from_rapier(body.translation());
            if h.kind == BodyKind::Dynamic {
                t.rotation = body.rotation().angle();
            }
            h.synced = t.position;
        }
    }
}

fn entity_user_data(entity: Entity) -> u128 {
    u128::from(entity.to_bits().get())
}

fn entity_from_user_data(data: u128) -> Option<Entity> {
    Entity::from_bits(u64::try_from(data).ok()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use motor_render::{SpriteSheet, TextureId};

    const DT: f32 = 1.0 / 60.0;

    fn suelo(world: &mut World) -> Entity {
        world.spawn((Transform::from_xy(0.0, -10.0), Collider::rect(1000.0, 20.0)))
    }

    #[test]
    fn una_caja_cae_y_se_apoya_en_el_suelo() {
        let mut world = World::new();
        let mut physics = Physics::default();
        suelo(&mut world);
        let caja = world.spawn((
            Transform::from_xy(0.0, 100.0),
            Collider::rect(20.0, 20.0),
            RigidBody::new(BodyKind::Dynamic),
        ));
        for _ in 0..180 {
            physics.step(&mut world, DT);
        }
        let y = world.get::<&Transform>(caja).unwrap().position.y;
        assert!((y - 10.0).abs() < 1.5, "la caja quedó en y = {y}");
    }

    #[test]
    fn el_personaje_detecta_el_suelo_y_no_lo_atraviesa() {
        let mut world = World::new();
        let mut physics = Physics::default();
        suelo(&mut world);
        let jugador = world.spawn((
            Transform::from_xy(0.0, 50.0),
            Collider::rect(16.0, 24.0),
            CharacterController::default(),
        ));
        for _ in 0..120 {
            physics.step(&mut world, DT);
        }
        let c = *world.get::<&CharacterController>(jugador).unwrap();
        let y = world.get::<&Transform>(jugador).unwrap().position.y;
        assert!(c.grounded);
        assert!(y > 11.0 && y < 14.0, "el jugador quedó en y = {y}");

        // Caminar hacia la derecha.
        world
            .get::<&mut CharacterController>(jugador)
            .unwrap()
            .velocity
            .x = 120.0;
        for _ in 0..60 {
            physics.step(&mut world, DT);
            world
                .get::<&mut CharacterController>(jugador)
                .unwrap()
                .velocity
                .x = 120.0;
        }
        let x = world.get::<&Transform>(jugador).unwrap().position.x;
        assert!(x > 100.0, "el jugador solo avanzó hasta x = {x}");
    }

    #[test]
    fn los_sensores_detectan_al_personaje() {
        let mut world = World::new();
        let mut physics = Physics::default();
        suelo(&mut world);
        let jugador = world.spawn((
            Transform::from_xy(0.0, 12.0),
            Collider::rect(16.0, 24.0),
            CharacterController::default(),
        ));
        let moneda = world.spawn((
            Transform::from_xy(0.0, 15.0),
            Collider::circle(6.0).as_sensor(),
        ));
        let lejos = world.spawn((
            Transform::from_xy(300.0, 15.0),
            Collider::circle(6.0).as_sensor(),
        ));
        for _ in 0..3 {
            physics.step(&mut world, DT);
        }
        let toca = physics.overlapping(jugador);
        assert!(toca.contains(&moneda));
        assert!(!toca.contains(&lejos));
    }

    #[test]
    fn los_tiles_solidos_son_suelo_y_las_entidades_borradas_se_limpian() {
        let mut world = World::new();
        let mut physics = Physics::default();
        let sheet = SpriteSheet::new(TextureId::from_raw(1), (16, 16), 16, 16);
        let mut map = TileMap::new(sheet, 16.0, 10, 2);
        for col in 0..10 {
            map.set(col, 1, Some(0), true);
        }
        world.spawn((Transform::from_xy(0.0, 0.0), map));
        let caja = world.spawn((
            Transform::from_xy(80.0, 100.0),
            Collider::rect(10.0, 10.0),
            RigidBody::new(BodyKind::Dynamic),
        ));
        for _ in 0..180 {
            physics.step(&mut world, DT);
        }
        let y = world.get::<&Transform>(caja).unwrap().position.y;
        assert!((y - 21.0).abs() < 1.5, "la caja quedó en y = {y}");
        assert_eq!(physics.body_count(), 2);

        world.despawn(caja).unwrap();
        physics.step(&mut world, DT);
        assert_eq!(physics.body_count(), 1);
    }

    #[test]
    fn mover_el_transform_teletransporta() {
        let mut world = World::new();
        let mut physics = Physics::default();
        let caja = world.spawn((
            Transform::from_xy(0.0, 0.0),
            Collider::rect(10.0, 10.0),
            RigidBody {
                gravity_scale: 0.0,
                ..RigidBody::new(BodyKind::Dynamic)
            },
        ));
        physics.step(&mut world, DT);
        world.get::<&mut Transform>(caja).unwrap().position = vec2(500.0, 0.0);
        physics.step(&mut world, DT);
        assert_eq!(
            world.get::<&Transform>(caja).unwrap().position,
            vec2(500.0, 0.0)
        );
    }
}
