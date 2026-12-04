use crate::oni2_loader::parsers::{
    entity_type::parse_entity_type, mesh::build_meshes_by_material, model::parse_mod,
};
use crate::{combat::components::ReticleComponent, menu::InGameEntity, player::components::Player};
use bevy::prelude::*;

#[derive(Component)]
pub(super) struct AimMark {
    inner: bool,
    angle: f32,
}

pub(super) fn update(
    mut commands: Commands,
    time: Res<Time>,
    player: Query<(Entity, &ReticleComponent), With<Player>>,
    camera: Query<
        &GlobalTransform,
        (
            With<Camera3d>,
            With<crate::camera::components::CameraController>,
        ),
    >,
    mut marks: Query<(
        &mut AimMark,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let (Ok((_, aim)), Ok(camera)) = (player.single(), camera.single()) else {
        return;
    };
    if aim.is_active && marks.is_empty() {
        for (inner, entity_type) in [
            (
                false,
                aim.reticle_a_entity.as_deref().unwrap_or("circleDashed"),
            ),
            (
                true,
                aim.reticle_b_entity.as_deref().unwrap_or("ReticleTriangle"),
            ),
        ] {
            let dir = format!("Entity/{entity_type}");
            let Some(name) = crate::vfs::read_to_string(&dir, "entity.type")
                .ok()
                .and_then(|s| parse_entity_type(&s).model_file)
            else {
                continue;
            };
            let Ok(source) = crate::vfs::read_to_string(&dir, &name) else {
                continue;
            };
            let model = parse_mod(&source, &dir);
            for (index, mesh) in build_meshes_by_material(&model) {
                let base_color_texture = model
                    .materials
                    .get(index)
                    .and_then(|material| {
                        material
                            .passes
                            .first()
                            .and_then(|p| p.texture_name.as_deref())
                            .or(material.texture_name.as_deref())
                    })
                    .and_then(|name| {
                        crate::oni2_loader::parsers::texture::load_texture(&dir, name, &mut images)
                    })
                    .map(|(image, _)| image);
                commands.spawn((
                    InGameEntity,
                    AimMark { inner, angle: 0.0 },
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(materials.add(StandardMaterial {
                        base_color_texture,
                        unlit: true,
                        cull_mode: None,
                        alpha_mode: AlphaMode::Blend,
                        ..default()
                    })),
                    Visibility::Hidden,
                    Transform::default(),
                ));
            }
        }
        return;
    }
    let toward_viewer = (camera.translation() - aim.target_point).normalize_or_zero();
    let view = camera.translation();
    let depth = (aim.target_point - view).dot(camera.forward().as_vec3());
    // Render the authored meshes in front of the camera at the same projected
    // position and size. The player's back can otherwise hide a valid target.
    let projection_scale = (0.32 / depth.max(0.32)).min(1.0);
    for (mut mark, mut tf, mut vis, material) in &mut marks {
        *vis = if aim.is_active && depth > 0.0 && (!mark.inner || aim.target_locked_on.is_some()) {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if !aim.is_active {
            continue;
        }
        let locked = aim.target_locked_on.is_some();
        let (size, distance, spin) = match (mark.inner, locked) {
            (false, false) => (
                aim.reticle_a_starting_scale,
                aim.reticle_a_starting_distance,
                aim.reticle_a_starting_rotation_rate,
            ),
            (false, true) => (
                aim.reticle_a_ending_scale,
                aim.reticle_a_ending_distance,
                aim.reticle_a_ending_rotation_rate,
            ),
            (true, false) => (
                aim.reticle_b_starting_scale,
                aim.reticle_b_starting_distance,
                aim.reticle_b_starting_rotation_rate,
            ),
            (true, true) => (
                aim.reticle_b_ending_scale,
                aim.reticle_b_ending_distance,
                aim.reticle_b_ending_rotation_rate,
            ),
        };
        mark.angle = (mark.angle + spin * time.delta_secs()) % std::f32::consts::TAU;
        tf.translation = view.lerp(aim.target_point + toward_viewer * distance.max(0.02), projection_scale);
        tf.rotation = camera.rotation() * Quat::from_rotation_z(mark.angle);
        tf.scale = size * projection_scale;
        if let Some(mat) = materials.get_mut(material) {
            let (rgb, alpha) = if locked {
                (aim.enemy_color, aim.ending_lock_on_transparency)
            } else {
                (aim.idle_color, aim.idle_transparency)
            };
            mat.base_color = Color::srgba(rgb.x, rgb.y, rgb.z, alpha);
        }
    }
}
