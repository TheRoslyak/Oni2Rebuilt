//! In-world player meter from hudManager and hudMeter in the prototype.
mod systems;
mod reticle;

use crate::menu::{AppState, pause::starting_level};
use crate::oni2_loader::TestAnimMode;
use bevy::prelude::*;

#[derive(Resource)]
pub struct HudVisible(pub bool);

pub struct HudPlugin;
impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, reticle::update.after(TransformSystems::Propagate).run_if(in_state(AppState::InGame)))
        .add_systems(
            OnEnter(AppState::InGame),
            systems::setup
                .run_if(starting_level)
                .run_if(not(resource_exists::<TestAnimMode>)),
        )
        .add_systems(
            PostUpdate,
            systems::update
                .after(TransformSystems::Propagate)
                .run_if(in_state(AppState::InGame))
                .run_if(resource_exists::<systems::Meter>),
        );
    }
}
