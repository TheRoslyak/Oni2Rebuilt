use bevy::prelude::*;

use crate::combat::components::Health;
use crate::combat::events::InjureMessage;
use crate::oni2_loader::registries::ExplosionRegistry;

#[derive(Component)]
pub struct ActiveExplosion {
    pub name: String,
    pub at: Vec3,
    pub timer: f32,          // Elapsed time since spawned
    pub blast_duration: f32, // Track max lifetime from bounding definition
    pub rotation: Quat,
    pub hit: bevy::ecs::entity::EntityHashSet,
}

pub fn update_explosion_system(
    mut commands: Commands,
    mut explosions: Query<(Entity, &mut ActiveExplosion)>,
    registry: Res<ExplosionRegistry>,
    time: Res<Time>,
    sensors: Query<(), With<avian3d::prelude::Sensor>>,
    spatial: avian3d::prelude::SpatialQuery,
    mut injure_writer: MessageWriter<InjureMessage>,
    targets: Query<(Entity, &Transform, &Health)>,
) {
    let dt = time.delta_secs();

    for (entity, mut active) in &mut explosions {
        if dt <= 0.0 {
            continue;
        }
        let previous = active.timer;
        active.timer += dt;
        let Some(def) = registry.explosions.get(&active.name) else {
            commands.entity(entity).despawn();
            continue;
        };
        use crate::oni2_loader::utils::space::{to_bevy_space_pos, to_bevy_space_rot_rad};
        for fx in &def.fx {
            if (previous == 0.0 || previous < fx.delay) && active.timer >= fx.delay {
                // The moving fire and the damaging front must share their chamber,
                // position, and clock. Movie-only blasts keep their authored FX path.
                let blast_front = def
                    .r#box
                    .as_ref()
                    .filter(|s| s.blast_duration > 0.0 && s.start_damage.max(s.end_damage) > 0.0)
                    .map(|s| {
                        let rot = to_bevy_space_rot_rad(
                            Vec3::from_array(s.orientation) * (std::f32::consts::PI / 180.0),
                        );
                        crate::blast_fx::BlastFront {
                            start: active.rotation
                                * (to_bevy_space_pos(s.offset) - to_bevy_space_pos(fx.offset)),
                            travel: active.rotation * rot * to_bevy_space_pos(s.end_translation),
                            duration: s.blast_duration,
                        }
                    });
                commands.trigger(crate::fx_system::SpawnFx {
                    blast_front,
                    name: fx.fx_type.clone(),
                    at: Some(active.at + active.rotation * to_bevy_space_pos(fx.offset)),
                    rotation: active.rotation,
                    parent: None,
                    start_active: true,
                });
            }
        }

        for (t_ent, t_tf, health) in &targets {
            if health.current <= 0.0 || active.hit.contains(&t_ent) {
                continue;
            }
            let local = active.rotation.inverse() * (t_tf.translation - active.at);
            let shape_pos = |offset, angles| {
                let rot =
                    to_bevy_space_rot_rad(Vec3::from_array(angles) * std::f32::consts::PI / 180.0);
                rot.inverse() * (local - to_bevy_space_pos(offset))
            };
            let chest = t_tf.translation;
            let mut wave_origin = active.at.with_y(chest.y);
            let mut cover_distance = 0.0_f32;
            let mut dmg = 0.0;
            let mut continuous = false;
            if let Some(s) = &def.ellipsoid
                && previous <= s.blast_duration
            {
                let phase = (active.timer / s.blast_duration.max(f32::EPSILON)).min(1.0);
                let radius = (s.start_radius_percentage * 0.01).lerp(1.0, phase);
                let normalized = shape_pos(s.offset, s.orientation)
                    / Vec3::from(s.max_radii).max(Vec3::splat(0.001));
                let dist = normalized.length();
                if dist <= radius {
                    let full = s.max_damage_radius_percentage * 0.01;
                    let fraction = 1.0 - ((dist - full) / (1.0 - full).max(0.001)).clamp(0.0, 1.0);
                    cover_distance =
                        Vec3::from(s.max_radii).max_element() * s.start_radius_percentage * 0.01;
                    dmg = s.max_damage * fraction;
                    continuous = s.continuous_damage;
                }
            }
            if let Some(s) = &def.r#box
                && previous <= s.blast_duration
            {
                let duration = s.blast_duration.max(f32::EPSILON);
                let from = (previous / duration).min(1.0);
                let to = (active.timer / duration).min(1.0);
                let travel = to_bevy_space_pos(s.end_translation);
                let pos = shape_pos(s.offset, s.orientation);
                let phase = if travel.length_squared() > 0.0 {
                    (pos.dot(travel) / travel.length_squared()).clamp(from, to)
                } else {
                    to
                };
                let half_size =
                    Vec3::from(s.start_dimensions).lerp(Vec3::from(s.end_dimensions), phase) * 0.5;
                if (pos - travel * phase).abs().cmple(half_size).all() {
                    let rotation = to_bevy_space_rot_rad(
                        Vec3::from_array(s.orientation) * std::f32::consts::PI / 180.0,
                    );
                    let upstream = active.at
                        + active.rotation
                            * (to_bevy_space_pos(s.offset) + rotation * (pos - travel * phase));
                    wave_origin = upstream.with_y(chest.y);
                    cover_distance = half_size.dot(travel.normalize_or_zero().abs());
                    dmg = s.start_damage.lerp(s.end_damage, phase);
                    continuous = s.continuous_damage;
                }
            }
            if dmg > 0.0 {
                let line = chest - wave_origin;
                if active.name.starts_with("blastchamber_")
                    && let Ok(dir) = Dir3::new(line)
                {
                    let filter = avian3d::prelude::SpatialQueryFilter::from_mask(
                        crate::combat::bundles::GameLayer::Default,
                    )
                    .with_excluded_entities([t_ent]);
                    if spatial
                        .cast_ray_predicate(
                            chest,
                            -dir,
                            (line.length() - 0.02).max(0.0).min(cover_distance),
                            false,
                            &filter,
                            &|e| !sensors.contains(e),
                        )
                        .is_some()
                    {
                        continue;
                    }
                }
                if continuous {
                    dmg *= dt;
                } else {
                    active.hit.insert(t_ent);
                }
                injure_writer.write(InjureMessage {
                    target: t_ent,
                    attacker: None, // Or active.spawn_source if attributed to script
                    damage: dmg,
                    hit_type: "explosion".to_string(),
                    from: Some(active.at),
                    play_react: true,
                    disable_creature_detect: false,
                    attack_class: None,
                    attack_strength: None,
                    attack_target: None,
                    strike_react_enum: None, // Explode reaction!
                    react_distance: None,
                    face_with_react: false,
                    teleport_to: None,
                });
            }
        }

        if active.timer > active.blast_duration {
            commands.entity(entity).despawn();
        }
    }
}
