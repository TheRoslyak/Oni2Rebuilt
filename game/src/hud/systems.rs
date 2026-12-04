use super::HudVisible;
use crate::camera::components::{ActiveCameraMode, CameraController};
use crate::combat::components::Health;
use crate::fight::components::FighterState;
use crate::menu::InGameEntity;
use crate::oni2_loader::spawn::CreatureRenderOffset;
use crate::player::components::Player;
use bevy::{mesh::PrimitiveTopology, prelude::*};

#[derive(Resource)]
pub(super) struct Meter {
    mesh: Handle<Mesh>,
    points: usize,
    inner_alpha: f32,
    outer_alpha: f32,
    offset: f32,
    colors: [[f32; 3]; 4],
    fill: Option<(usize, usize)>,
    elapsed: f32,
    clock_mesh: Handle<Mesh>,
    last_second: Option<u32>,
}
#[derive(Component)]
pub(super) struct MeterRing;
#[derive(Component)]
pub(super) struct MeterClock;

pub(super) fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(HudVisible(true));
    let Ok(data) = crate::vfs::read_to_string("Settings", "hud_settings.hud") else {
        return;
    };
    let values = |key: &str| {
        data.lines()
            .find_map(|line| {
                let mut words = line.split_whitespace();
                (words.next() == Some(key)).then(|| {
                    words
                        .filter_map(|v| v.parse::<f32>().ok())
                        .collect::<Vec<_>>()
                })
            })
            .unwrap_or_default()
    };
    let number = |key| values(key).first().copied();
    let (Some(n), Some(inner), Some(outer), Some(offset), Some(inner_alpha), Some(outer_alpha)) = (
        number("NumPoints"),
        number("InnerRadius2"),
        number("OuterRadius2"),
        number("yOffset"),
        number("InnerAlpha"),
        number("MaxAlpha"),
    ) else {
        return;
    };
    let points = n as usize;
    if !(4..=1024).contains(&points) || inner <= 0.0 || outer <= inner {
        return;
    }
    let mut colors = [[0.0; 3]; 4];
    for (entry, key) in
        colors
            .iter_mut()
            .zip(["HealthColor", "NoHealthColor", "ChrysColor", "NoChrysColor"])
    {
        let Ok(rgb) = values(key).try_into() else {
            return;
        };
        *entry = rgb;
    }
    // hudMeter::Recalculate takes the square roots of the two stored radii.
    let mut positions = Vec::with_capacity(points * 6);
    for i in 0..points {
        let point = |j: usize, r: f32| {
            let (s, c) = (std::f32::consts::TAU * j as f32 / points as f32).sin_cos();
            [r * c, 0.0, r * s]
        };
        let (a, b, c, d) = (
            point(i, inner.sqrt()),
            point(i, outer.sqrt()),
            point(i + 1, inner.sqrt()),
            point(i + 1, outer.sqrt()),
        );
        positions.extend([a, c, b, b, c, d]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, default());
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 1.0, 0.0]; positions.len()],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0; 4]; points * 6]);
    let mesh = meshes.add(mesh);
    let material = materials.add(StandardMaterial {
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        fog_enabled: false,
        ..default()
    });
    commands.spawn((
        Mesh3d(mesh.clone()),
        MeshMaterial3d(material),
        MeterRing,
        InGameEntity,
        Visibility::Hidden,
        bevy::light::NotShadowCaster,
    ));
    let mut clock = Mesh::new(PrimitiveTopology::LineList, default());
    clock.insert_attribute(Mesh::ATTRIBUTE_POSITION, clock_segments(0));
    let clock_mesh = meshes.add(clock);
    let clock_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.0, 1.0, 0.0),
        unlit: true,
        fog_enabled: false,
        ..default()
    });
    commands.spawn((
        Mesh3d(clock_mesh.clone()),
        MeshMaterial3d(clock_material),
        MeterClock,
        InGameEntity,
        Visibility::Hidden,
        bevy::light::NotShadowCaster,
    ));
    commands.insert_resource(Meter {
        mesh,
        points,
        inner_alpha,
        outer_alpha,
        offset,
        colors,
        fill: None,
        elapsed: 0.0,
        clock_mesh,
        last_second: None,
    });
}

pub(super) fn update(
    time: Res<Time>,
    mut meter: ResMut<Meter>,
    visible: Res<HudVisible>,
    player: Query<
        (
            Entity,
            &GlobalTransform,
            &Health,
            Option<&FighterState>,
            Option<&CreatureRenderOffset>,
        ),
        With<Player>,
    >,
    cameras: Query<(&GlobalTransform, &CameraController)>,
    spatial: avian3d::prelude::SpatialQuery,
    sensors: Query<(), With<avian3d::prelude::Sensor>>,
    parents: Query<&ChildOf>,
    mut rings: Query<(&mut Transform, &mut Visibility), With<MeterRing>>,
    mut clocks: Query<(&mut Transform, &mut Visibility), (With<MeterClock>, Without<MeterRing>)>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let (Ok((mut ring, mut show)), Ok((mut clock, mut clock_show))) =
        (rings.single_mut(), clocks.single_mut())
    else {
        return;
    };
    meter.elapsed += time.delta_secs();
    let (Ok((entity, body, hp, fighter, offset)), Ok((view, mode))) =
        (player.single(), cameras.single())
    else {
        *show = Visibility::Hidden;
        *clock_show = Visibility::Hidden;
        return;
    };
    if !visible.0 || mode.active_mode == ActiveCameraMode::Script || hp.current <= 0.0 {
        *show = Visibility::Hidden;
        *clock_show = Visibility::Hidden;
        return;
    }
    let body_pos = body.translation();
    let height = offset.map_or(0.0, |v| v.physics_center_height);
    let filter = avian3d::prelude::SpatialQueryFilter::from_excluded_entities([entity]);
    let ground =
        spatial.cast_ray_predicate(body_pos, Dir3::NEG_Y, height + 0.5, true, &filter, &|e| {
            !sensors.contains(e) && !parents.iter_ancestors(e).any(|p| p == entity)
        });
    let center = body_pos + Vec3::Y * (meter.offset - ground.map_or(height, |hit| hit.distance));
    let towards_camera = (view.translation() - center)
        .with_y(0.0)
        .normalize_or_zero();
    let rotation = Quat::from_rotation_y(towards_camera.x.atan2(towards_camera.z));
    ring.translation = center;
    ring.rotation = rotation;
    *show = Visibility::Visible;
    let half = meter.points / 2;
    let health = (hp.fraction() * half as f32).round() as usize;
    let chrys = (fighter.map_or(0.0, |f| f.super_meter.clamp(0.0, 1.0))
        * (meter.points - half) as f32)
        .round() as usize;
    if meter.fill != Some((health, chrys)) {
        if let Some(mesh) = meshes.get_mut(&meter.mesh) {
            let mut colors = Vec::with_capacity(meter.points * 6);
            for i in 0..meter.points {
                let rgb = meter.colors[if i < half {
                    usize::from(i >= health)
                } else {
                    2 + usize::from(i - half >= chrys)
                }];
                let color = Color::srgb(rgb[0], rgb[1], rgb[2]).to_linear();
                for alpha in [
                    meter.inner_alpha,
                    meter.inner_alpha,
                    meter.outer_alpha,
                    meter.outer_alpha,
                    meter.inner_alpha,
                    meter.outer_alpha,
                ] {
                    colors.push([color.red, color.green, color.blue, alpha]);
                }
            }
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        }
        meter.fill = Some((health, chrys));
    }
    // rbGameState supplies sm_TimeElapsedInLevel to SetTimeDisplay at startup.
    *clock_show = Visibility::Visible;
    clock.translation = center;
    clock.rotation = rotation;
    let second = meter.elapsed as u32;
    if meter.last_second != Some(second) {
        if let Some(mesh) = meshes.get_mut(&meter.clock_mesh) {
            mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, clock_segments(second));
        }
        meter.last_second = Some(second);
    }
}

// gfxVecPuts (0x382e00) indexes characterSet. Each word packs the X/Z
// endpoints of one stroke into four nibbles. hudMeter::Draw uses the
// ground plane, 0.023 units per glyph unit and a six-unit advance.
fn clock_segments(seconds: u32) -> Vec<[f32; 3]> {
    let value = format!("{:02}'{:02}\"", seconds / 60, seconds % 60);
    let scale = f32::from_bits(0x3cbc6a7f);
    let mut x = 0.05 - (value.len() as f32 * 6.0 - 3.0) * 0.5 * scale;
    let mut lines = Vec::new();
    for byte in value.bytes() {
        let strokes: &[u16] = match byte {
            b'0' => &[
                0x1030, 0x3042, 0x4244, 0x4436, 0x3616, 0x1604, 0x0402, 0x0210, 0x1036,
            ],
            b'1' => &[0x0426, 0x2620, 0x4000],
            b'2' => &[
                0x0516, 0x1636, 0x3645, 0x4543, 0x4332, 0x3212, 0x1201, 0x0100, 0x0040,
            ],
            b'3' => &[
                0x0110, 0x1030, 0x3041, 0x4142, 0x4233, 0x3313, 0x3344, 0x4445, 0x4536, 0x3616,
                0x1605,
            ],
            b'4' => &[0x3036, 0x3602, 0x0242],
            b'5' => &[
                0x0110, 0x1030, 0x3041, 0x4143, 0x4334, 0x3404, 0x0406, 0x0646,
            ],
            b'6' => &[
                0x4536, 0x3616, 0x1604, 0x0401, 0x0110, 0x1030, 0x3041, 0x4143, 0x4334, 0x3414,
                0x1403,
            ],
            b'7' => &[0x2044, 0x4446, 0x4606],
            b'8' => &[
                0x1302, 0x0201, 0x0110, 0x1030, 0x3041, 0x4142, 0x4233, 0x3313, 0x1304, 0x0405,
                0x0516, 0x1636, 0x3645, 0x4544, 0x4433,
            ],
            b'9' => &[
                0x0110, 0x1030, 0x3041, 0x4145, 0x4536, 0x3616, 0x1605, 0x0503, 0x0312, 0x1232,
                0x3243,
            ],
            b'\'' => &[0x2334, 0x3436],
            b'"' => &[0x1416, 0x3634],
            _ => &[],
        };
        for stroke in strokes {
            for xy in [stroke >> 8, stroke & 255] {
                lines.push([
                    x + (xy >> 4) as f32 * scale,
                    0.0,
                    0.43 - (xy & 15) as f32 * scale,
                ]);
            }
        }
        x += 6.0 * scale;
    }
    lines
}
