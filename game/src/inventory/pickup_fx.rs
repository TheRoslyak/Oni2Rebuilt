//! Ballistic movement and template models for dropped inventory.
use bevy::prelude::*;

use super::components::Pickup;

/// Initial speed magnitude (m/s) applied to a dropped pickup along
/// its randomized launch direction.  Tuned to give a visible arc on
/// a ~1m drop without flinging the item across the room.
const PICKUP_LAUNCH_SPEED: f32 = 3.5;

/// Gravity (m/s²) applied to airborne pickups.  Separate from the
/// global physics gravity so a tweak here doesn't drag the whole
/// world with it.
const PICKUP_GRAVITY: f32 = 9.81;

/// Maximum downward ray length when probing for landing surface.
const PICKUP_GROUND_PROBE: f32 = 50.0;

/// Airborne pickup carrier.  Inserted by drop_{weapon,item}_system
/// at spawn time; removed by `pickup_physics_system` when the item
/// touches ground.
#[derive(Component, Debug, Clone)]
pub struct PickupBallistic {
    pub velocity: Vec3,
}

impl PickupBallistic {
    /// Randomized cone-up launch direction × `PICKUP_LAUNCH_SPEED`.
    /// Mirrors the C++ launch: random X/Z, Y biased 0.85..0.95
    /// upward, vector normalized then scaled.
    pub fn random_toss() -> Self {
        use rand::Rng;
        let mut rng = rand::rng();
        let dir = Vec3::new(
            rng.random_range(-1.0..1.0),
            rng.random_range(0.85..0.95),
            rng.random_range(-1.0..1.0),
        )
        .normalize_or_zero();
        Self {
            velocity: dir * PICKUP_LAUNCH_SPEED,
        }
    }
}

/// Integrate ballistic pickups one FixedUpdate step.  Applies
/// gravity, advances Transform, then casts a downward ray to
/// detect the landing surface.  When the integrated position would
/// dip below the ground hit, the pickup is snapped to the hit
/// point and `PickupBallistic` is removed.
pub fn pickup_physics_system(
    time: Res<Time>,
    mut commands: Commands,
    mut query: Query<(Entity, &mut Transform, &mut PickupBallistic)>,
    spatial: avian3d::prelude::SpatialQuery,
    sensors: Query<(), With<avian3d::prelude::Sensor>>,
) {
    let dt = time.delta_secs();
    if dt <= 0.0 {
        return;
    }

    for (entity, mut tf, mut bal) in &mut query {
        // Gravity is applied as a half-step (symplectic Euler keeps
        // the arc shape stable for the low tick rates we run at).
        bal.velocity.y -= PICKUP_GRAVITY * dt;

        let start = tf.translation;
        let next = start + bal.velocity * dt;

        // Probe downward from the pre-step position to find the
        // ground beneath the arc.  Excluding the pickup itself
        // matters once we add it as a physics body in the future;
        // it's a harmless no-op today.
        let filter = avian3d::prelude::SpatialQueryFilter::from_mask(crate::combat::bundles::GameLayer::Default).with_excluded_entities([entity]);
        let ground_hit = spatial.cast_ray_predicate(
            start + Vec3::Y * 0.05,
            Dir3::NEG_Y,
            PICKUP_GROUND_PROBE,
            true,
            &filter,
            &|other| !sensors.contains(other),
        );

        if let Some(hit) = ground_hit {
            let ground_y = (start.y + 0.05) - hit.distance;
            if next.y <= ground_y + 0.02 && bal.velocity.y <= 0.0 {
                // Touchdown — snap to surface, lock in place, drop
                // the ballistic component so the pickup is idle.
                tf.translation = Vec3::new(next.x, ground_y + 0.02, next.z);
                commands.entity(entity).remove::<PickupBallistic>();
                continue;
            }
        }
        tf.translation = next;
    }
}

/// Dropped consumables use the EntityType from their PS2 pickup template.
pub fn attach_item_model(
    mut commands: Commands,
    pickups: Query<(Entity, &Pickup), Added<Pickup>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut env_materials: ResMut<Assets<crate::env_reflect_material::EnvReflectMaterial>>,
    mut images: ResMut<Assets<Image>>,
    mut bindposes: ResMut<Assets<bevy::mesh::skinning::SkinnedMeshInverseBindposes>>,
    mut entities: ResMut<crate::oni2_loader::registries::EntityLibrary>,
    mut anims: ResMut<crate::oni2_loader::registries::AnimRegistry>,
) {
    for (entity, pickup) in &pickups {
        let Pickup::Item { ty, .. } = pickup else {
            continue;
        };
        let Some(template) = &ty.base.spawn_template else {
            continue;
        };
        let filename = format!("{}.xml", template.trim_end_matches(".xml"));
        let Some(actor) = crate::oni2_loader::parsers::actor_xml::parse_actor_xml(
            "template", &filename, "template",
        ) else {
            continue;
        };
        if let Some(model) = crate::oni2_loader::spawn::spawn_oni2_entity(
            &mut commands,
            &mut meshes,
            &mut materials,
            &mut env_materials,
            &mut images,
            &mut bindposes,
            &mut entities,
            &mut anims,
            &format!("Entity/{}", actor.entity_type),
            Vec3::ZERO,
            &ty.base.name,
        ) {
            commands.entity(entity).add_child(model);
            super::systems::strip_model_colliders(&mut commands, model);
        }
    }
}
