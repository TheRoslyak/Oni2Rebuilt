/*
 * camera/targeting.rs — targeting / ADS camera mode.
 *
 * targeting_camera_system runs when mode is GameTargeting.  Applies an
 * over-the-shoulder, zoomed-in view suitable for ranged weapon aiming.
 */
use super::channel::CameraChannel;
use super::components::{ActiveCameraMode, CameraController};
use bevy::prelude::*;

/// Calculates optimal desired azimuth, incline, and distance for the targeting state.
/// This applies an over-the-shoulder, zoomed-in view, matching sniper ADS behavior natively.
pub fn targeting_camera_system(
    time: Res<Time>,
    mut camera_query: Query<(&CameraController, &mut CameraChannel)>,
) {
    let _dt = time.delta_secs();

    for (controller, mut channel) in &mut camera_query {
        if controller.active_mode != ActiveCameraMode::GameTargeting {
            continue;
        }

        // --- Targeting Mode Logic ---
        // Lock desired heading directly onto the reticle's X/Y aim.
        // Ignores zone tracking — heading is driven purely by reticle position.
        channel.desired_azimuth = channel.reticle_x;
        channel.desired_incline = -channel.reticle_y;

        channel.desired_distance = channel.package_distance;
        channel.desired_fov = channel.package_fov;
        channel.desired_focus_offset = channel.package_focus_offset;
    }
}
