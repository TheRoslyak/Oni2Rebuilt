use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Axes {
    pub(crate) invert_x: bool,
    pub(crate) invert_y: bool,
    pub(crate) swap_xy: bool,
}

impl Axes {
    fn apply(&self, raw: Vec2, deadzone: f32) -> Vec2 {
        let mut v = if self.swap_xy {
            Vec2::new(raw.y, raw.x)
        } else {
            raw
        };
        if self.invert_x {
            v.x = -v.x;
        }
        if self.invert_y {
            v.y = -v.y;
        }
        let length = v.length();
        if length <= deadzone {
            return Vec2::ZERO;
        }
        v / length * ((length.min(1.0) - deadzone) / (1.0 - deadzone))
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(try_from = "HashMap<String, String>")]
struct ButtonBindings(HashMap<GamepadButton, GamepadButton>);

impl TryFrom<HashMap<String, String>> for ButtonBindings {
    type Error = String;

    fn try_from(entries: HashMap<String, String>) -> Result<Self, Self::Error> {
        let parse = |name: &str| {
            GamepadButton::all()
                .into_iter()
                .find(|key| format!("{key:?}") == name)
                .ok_or_else(|| format!("Unknown gamepad button {name}"))
        };
        let mut buttons = HashMap::new();
        for (logical, physical) in entries {
            buttons.insert(parse(&logical)?, parse(&physical)?);
        }
        Ok(Self(buttons))
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(try_from = "HashMap<String, String>")]
struct KeyBindings(HashMap<KeyCode, KeyCode>);

pub fn bindable_keys() -> &'static [KeyCode] {
    use KeyCode::*;
    &[
        KeyA,
        KeyB,
        KeyC,
        KeyD,
        KeyE,
        KeyF,
        KeyG,
        KeyH,
        KeyI,
        KeyJ,
        KeyK,
        KeyL,
        KeyM,
        KeyN,
        KeyO,
        KeyP,
        KeyQ,
        KeyR,
        KeyS,
        KeyT,
        KeyU,
        KeyV,
        KeyW,
        KeyX,
        KeyY,
        KeyZ,
        Space,
        Tab,
        ShiftLeft,
        ControlLeft,
        ShiftRight,
        ControlRight,
        Numpad0,
        Numpad1,
        Numpad2,
        Numpad3,
        Numpad4,
        Numpad5,
        Numpad6,
        Numpad7,
        Numpad8,
        Numpad9,
        Escape,
        Enter,
        ArrowLeft,
        ArrowRight,
        ArrowUp,
        ArrowDown,
        Digit0,
        Digit1,
        Digit2,
        Digit3,
        Digit4,
        Digit5,
        Digit6,
        Digit7,
        Digit8,
        Digit9,
        Backspace,
        AltLeft,
        AltRight,
    ]
}

impl TryFrom<HashMap<String, String>> for KeyBindings {
    type Error = String;

    fn try_from(entries: HashMap<String, String>) -> Result<Self, Self::Error> {
        let parse = |name: &str| {
            bindable_keys()
                .iter()
                .copied()
                .find(|k| format!("{k:?}") == name)
                .ok_or_else(|| format!("Unknown keyboard key {name}"))
        };
        let mut keys = HashMap::new();
        for (logical, physical) in entries {
            keys.insert(parse(&logical)?, parse(&physical)?);
        }
        Ok(Self(keys))
    }
}

#[derive(Resource, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct StickSettings {
    #[serde(serialize_with = "serialize_keys")]
    keys: KeyBindings,
    #[serde(serialize_with = "serialize_buttons")]
    buttons: ButtonBindings,
    pub(crate) left: Axes,
    pub(crate) right: Axes,
    pub(crate) deadzone: f32,
    pub camera_speed: f32,
    pub auto_follow: bool,
}

fn serialize_bindings<K: std::fmt::Debug, S: serde::Serializer>(
    map: &HashMap<K, K>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serializer.collect_map(
        map.iter()
            .map(|(k, v)| (format!("{k:?}"), format!("{v:?}"))),
    )
}
fn serialize_keys<S: serde::Serializer>(v: &KeyBindings, s: S) -> Result<S::Ok, S::Error> {
    serialize_bindings(&v.0, s)
}
fn serialize_buttons<S: serde::Serializer>(v: &ButtonBindings, s: S) -> Result<S::Ok, S::Error> {
    serialize_bindings(&v.0, s)
}

impl Default for StickSettings {
    fn default() -> Self {
        Self {
            keys: KeyBindings::default(),
            buttons: ButtonBindings::default(),
            left: Axes::default(),
            right: Axes::default(),
            deadzone: 0.12,
            camera_speed: 1.0,
            auto_follow: true,
        }
    }
}

impl StickSettings {
    pub fn bind_key(&mut self, logical: KeyCode, physical: KeyCode) {
        self.keys.0.insert(logical, physical);
    }
    pub fn bind_button(&mut self, logical: GamepadButton, physical: GamepadButton) {
        self.buttons.0.insert(logical, physical);
    }

    pub fn binds_key(&self, physical: KeyCode) -> bool {
        self.keys.0.values().any(|key| *key == physical)
    }

    pub fn key(&self, logical: KeyCode) -> KeyCode {
        self.keys.0.get(&logical).copied().unwrap_or(logical)
    }

    pub fn button(&self, logical: GamepadButton) -> GamepadButton {
        self.buttons.0.get(&logical).copied().unwrap_or(logical)
    }

    pub fn left(&self, pad: &Gamepad) -> Vec2 {
        self.left.apply(pad.left_stick(), self.deadzone)
    }
    pub fn right(&self, pad: &Gamepad) -> Vec2 {
        self.right.apply(pad.right_stick(), self.deadzone)
    }
}

#[derive(Resource, Default)]
pub struct ProfileFile {
    path: Option<PathBuf>,
    last_poll: Option<Instant>,
    contents: Vec<u8>,
}

impl ProfileFile {
    pub fn editor_available(&self) -> bool {
        self.path.is_some()
    }

    pub fn save(&mut self, settings: &StickSettings) -> Result<(), String> {
        let path = self
            .path
            .as_ref()
            .ok_or("Missing controller profile path")?;
        let data = serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?;
        let temp = path.with_extension(format!("{}.tmp", std::process::id()));
        std::fs::write(&temp, &data)
            .and_then(|_| std::fs::rename(&temp, path))
            .map_err(|e| {
                let _ = std::fs::remove_file(&temp);
                e.to_string()
            })?;
        self.contents = data;
        Ok(())
    }

    pub fn from_args() -> Self {
        let path = std::env::args()
            .skip_while(|arg| arg != "--stick-settings")
            .nth(1)
            .map(PathBuf::from)
            .or_else(|| Some(PathBuf::from("sticks.json")));
        Self { path, ..default() }
    }
}

pub fn refresh(mut file: ResMut<ProfileFile>, mut settings: ResMut<StickSettings>) {
    let Some(path) = file.path.clone() else {
        return;
    };
    let now = Instant::now();
    if file
        .last_poll
        .is_some_and(|t| now.duration_since(t) < Duration::from_millis(450))
    {
        return;
    }
    file.last_poll = Some(now);
    let Ok(data) = std::fs::read(path) else {
        return;
    };
    if data == file.contents {
        return;
    }
    match serde_json::from_slice::<StickSettings>(&data) {
        Ok(mut profile) => {
            profile.deadzone = profile.deadzone.clamp(0.0, 0.8);
            profile.camera_speed = profile.camera_speed.clamp(0.1, 4.0);
            info!(
                "Controller profile applied: deadzone {:.2}, camera speed {:.2}",
                profile.deadzone, profile.camera_speed
            );
            *settings = profile;
        }
        Err(e) => warn!("Invalid controller profile: {e}"),
    }
    file.contents = data;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn remapped_buttons_reach_both_gameplay_input_paths() {
        use crate::control_map::{PadMapper, PadTuneSettings, parser};
        use crate::player::{components::*, padscript::PadScript, systems::*};
        let profile: StickSettings = serde_json::from_str(
            r#"{"buttons":{"North":"East","East":"North"},"keys":{"ShiftLeft":"KeyG"}}"#,
        )
        .unwrap();
        let map = parser::parse("COMMAND ATTACK\n{\nMETHOD\n{\nINPUT\n{\nBUTTON_PRESS Rup\n}\n}\n}\nCOMMAND INVENTORY\n{\nMETHOD\n{\nINPUT\n{\nBUTTON_PRESS Lup\n}\n}\n}").unwrap();
        let mut app = App::new();
        app.insert_resource(profile)
            .init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<PadScript>()
            .init_resource::<PadTuneSettings>()
            .init_resource::<MenuTransitionInputCushion>()
            .insert_resource(PadMapper::new(map))
            .add_systems(
                Update,
                (
                    keyboard_input_system,
                    gamepad_input_system,
                    pad_mapper_update_system,
                )
                    .chain(),
            );
        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::East);
        pad.digital_mut().press(GamepadButton::DPadUp);
        app.world_mut().spawn(pad);
        let id = app.world_mut().spawn((Player, InputState::default())).id();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyG);
        app.update();
        let input = app.world().get::<InputState>(id).unwrap();
        assert!(input.attack && input.blocking && !input.grab);
        let mapped = app.world().resource::<PadMapper>();
        assert_eq!(mapped.get("ATTACK"), 1.0);
        assert_eq!(mapped.get("INVENTORY"), 1.0);
    }

    #[test]
    fn armed_fire_button_and_key_match_mouse() {
        use crate::control_map::{PadMapper, PadTuneSettings, parser};
        use crate::inventory::components::{Inventory, WeaponSlot};
        use crate::player::{components::*, padscript::PadScript, systems::*};
        for device in ["mouse", "pad", "keyboard"] {
            let profile: StickSettings = serde_json::from_str(
                r#"{"buttons":{"East":"RightTrigger2","RightTrigger2":"East"},"keys":{"KeyE":"KeyF"}}"#
            ).unwrap();
            let map =
                parser::parse("COMMAND FIRE\n{\nMETHOD\n{\nINPUT\n{\nBUTTON_HOLD Rleft\n}\n}\n}")
                    .unwrap();
            let mut app = App::new();
            app.insert_resource(profile)
                .init_resource::<Time>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<PadScript>()
                .init_resource::<PadTuneSettings>()
                .init_resource::<MenuTransitionInputCushion>()
                .insert_resource(PadMapper::new(map))
                .add_systems(
                    Update,
                    (
                        keyboard_input_system,
                        gamepad_input_system,
                        pad_mapper_update_system,
                    )
                        .chain(),
                );
            let mut inv = Inventory::new(default());
            inv.weapon_slots.push(WeaponSlot {
                ty: default(),
                weapon_entity: Entity::PLACEHOLDER,
            });
            inv.current_weapon = Some(0);
            let player = app
                .world_mut()
                .spawn((Player, InputState::default(), inv))
                .id();
            let mut pad = Gamepad::default();
            match device {
                "pad" => pad.digital_mut().press(GamepadButton::RightTrigger2),
                "keyboard" => app
                    .world_mut()
                    .resource_mut::<ButtonInput<KeyCode>>()
                    .press(KeyCode::KeyF),
                _ => app
                    .world_mut()
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .press(MouseButton::Left),
            }
            app.world_mut().spawn(pad);
            app.update();
            let input = app.world().get::<InputState>(player).unwrap();
            assert!(input.attack && !input.grab && !input.evade, "{device}");
            assert_eq!(
                app.world().resource::<PadMapper>().get("FIRE"),
                1.0,
                "{device}"
            );
        }
    }

    #[test]
    fn in_game_profile_roundtrips_keyboard_pad_and_sticks() {
        let mut settings = StickSettings::default();
        settings.bind_key(KeyCode::KeyE, KeyCode::KeyF);
        settings.bind_button(GamepadButton::East, GamepadButton::RightTrigger2);
        settings.right.invert_y = true;
        settings.camera_speed = 1.7;
        let path = std::env::temp_dir().join(format!(
            "oni2-profile-roundtrip-{}.json",
            std::process::id()
        ));
        let mut file = ProfileFile {
            path: Some(path.clone()),
            ..Default::default()
        };
        file.save(&settings).unwrap();
        settings.left.swap_xy = true;
        file.save(&settings).unwrap();
        let loaded: StickSettings = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        std::fs::remove_file(path).unwrap();
        assert_eq!(loaded.key(KeyCode::KeyE), KeyCode::KeyF);
        assert_eq!(
            loaded.button(GamepadButton::East),
            GamepadButton::RightTrigger2
        );
        assert!(loaded.right.invert_y && loaded.left.swap_xy);
        assert_eq!(loaded.camera_speed, 1.7);
    }

    #[test]
    fn movement_axes_keep_analog_direction_and_magnitude() {
        let axes = Axes::default();
        assert_eq!(-axes.apply(Vec2::Y, 0.1), Vec2::NEG_Y);
        assert_eq!(-axes.apply(Vec2::X, 0.1), Vec2::NEG_X);
        assert_eq!(axes.apply(Vec2::splat(0.03), 0.1), Vec2::ZERO);
        assert!((axes.apply(Vec2::X * 0.55, 0.1).x - 0.5).abs() < 0.0001);
        let swapped = Axes {
            swap_xy: true,
            invert_y: true,
            ..Default::default()
        };
        assert_eq!(swapped.apply(Vec2::X, 0.1), Vec2::NEG_Y);
    }
}
