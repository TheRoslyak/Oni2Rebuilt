use super::*;
use bevy::input::gamepad::{GamepadRumbleIntensity, GamepadRumbleRequest};

pub struct OptionsPlugin;
#[derive(Resource, Clone)]
pub struct GameOptions {
    pub invincible: bool,
    pub vibration: bool,
    password: [usize; 4],
}
impl Default for GameOptions {
    fn default() -> Self {
        Self {
            invincible: false,
            vibration: true,
            password: [0; 4],
        }
    }
}
#[derive(Resource)]
struct Edit {
    draft: GameOptions,
    row: usize,
    digit: Option<usize>,
    glyphs: Vec<Handle<Image>>,
}
#[derive(Component)]
struct Sheet;
#[derive(Component, Clone, Copy)]
pub(super) enum Part {
    Label(usize),
    Value(usize, bool),
    Digit(usize),
}
impl Part {
    pub(super) fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "OPT_VibrationLabel" => Self::Label(0),
            "OPT_InvincibilityLabel" => Self::Label(1),
            "OPT_PasswordLabel" => Self::Label(2),
            "OPT_OK" => Self::Label(3),
            "OPT_Cancel" => Self::Label(4),
            "OPT_Vibration_On" => Self::Value(0, true),
            "OPT_Vibration_Off" => Self::Value(0, false),
            "OPT_Invincibility_On" => Self::Value(1, true),
            "OPT_Invincibility_Off" => Self::Value(1, false),
            n => Self::Digit(
                n.strip_prefix("OPT_Pass")?
                    .parse::<usize>()
                    .ok()?
                    .checked_sub(1)?,
            ),
        })
    }
}
impl Plugin for OptionsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameOptions>()
            .add_systems(OnEnter(AppState::Options), open)
            .add_systems(
                Update,
                (input, paint).chain().run_if(in_state(AppState::Options)),
            )
            .add_systems(OnExit(AppState::Options), close);
    }
}
fn level_caption(folder: &str) -> Option<String> {
    let bytes = crate::vfs::read("fonts", "rbstrings.strtbl").ok()?;
    let read_u32 =
        |p: usize| Some(u32::from_le_bytes(bytes.get(p..p + 4)?.try_into().ok()?) as usize);
    let hash = folder.bytes().fold(0u32, |h, c| {
        let v = (h << 4) + u32::from(c);
        (v ^ ((v & 0xf0000000) >> 24)) & 0x0fffffff
    });
    let mut p = read_u32(4)?;
    let count = read_u32(p)?;
    p += 4;
    for _ in 0..count {
        let id = read_u32(p)? as u32;
        let font_len = read_u32(p + 6)?;
        p += 10 + font_len;
        let length = read_u32(p)?;
        p += 4;
        let text = bytes.get(p..p + length * 2)?;
        if id == hash {
            let words = text
                .chunks_exact(2)
                .map(|w| u16::from_le_bytes([w[0], w[1]]))
                .take_while(|c| *c != 0)
                .collect::<Vec<_>>();
            return String::from_utf16(&words).ok();
        }
        p += length * 2 + 10;
    }
    None
}
fn open(
    mut cmd: Commands,
    settings: Res<GameOptions>,
    layout: Option<Res<SelectedLayout>>,
    mut images: ResMut<Assets<Image>>,
    mut next: ResMut<NextState<AppState>>,
) {
    let Some(mut page) = crate::vfs::read_to_string("Settings", "rbgame.ui")
        .ok()
        .and_then(|s| crate::frontend::parse_ui(&s).ok())
        .and_then(|ui| ui.pages.into_iter().find(|p| p.name == "Options"))
    else {
        next.set(AppState::Paused);
        return;
    };
    let folder = layout.as_ref().map_or("", |l| l.0.as_str());
    let level = level_caption(folder)
        .or_else(|| {
            super::super::parse_gamedata_levels()
                .into_iter()
                .find(|(id, _)| id.eq_ignore_ascii_case(folder))
                .map(|(_, s)| s)
        })
        .unwrap_or_else(|| folder.to_owned());
    for item in &mut page.items {
        if Part::from_name(&item.name).is_some() {
            item.is_visible = true;
        }
    }
    let root = canvas(&mut cmd, (Sheet, GlobalZIndex(100)));
    draw_page(
        &mut cmd,
        root,
        &page,
        &level,
        &mut images,
        &mut Choices::default(),
    );
    let sheet = FontSheet::load("hudmedium");
    let glyphs = ["A", "B", "C", "D", "E", "F", "S"]
        .iter()
        .filter_map(|s| sheet.as_ref()?.label(s).map(|(img, _, _)| images.add(img)))
        .collect();
    cmd.insert_resource(Edit {
        draft: settings.clone(),
        row: 0,
        digit: None,
        glyphs,
    });
}
fn input(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<(Entity, &Gamepad)>,
    profile: Res<StickSettings>,
    mut edit: ResMut<Edit>,
    mut saved: ResMut<GameOptions>,
    mut next: ResMut<NextState<AppState>>,
    click: Query<(&Part, &Interaction), Changed<Interaction>>,
    mut rumble: MessageWriter<GamepadRumbleRequest>,
) {
    let pressed = |k| keys.just_pressed(profile.key(k));
    let pad = |b| pads.iter().any(|(_, p)| p.just_pressed(profile.button(b)));
    let accept = pressed(KeyCode::Enter) || pad(GamepadButton::South);
    if pressed(KeyCode::Escape) || pad(GamepadButton::North) {
        if edit.digit.take().is_none() {
            next.set(AppState::Paused);
        }
        return;
    }
    let down = keys.just_pressed(KeyCode::ArrowDown) || pad(GamepadButton::DPadDown);
    let up = keys.just_pressed(KeyCode::ArrowUp) || pad(GamepadButton::DPadUp);
    let left = keys.just_pressed(KeyCode::ArrowLeft) || pad(GamepadButton::DPadLeft);
    let right = keys.just_pressed(KeyCode::ArrowRight) || pad(GamepadButton::DPadRight);
    let clicked = click
        .iter()
        .find(|(_, i)| **i == Interaction::Pressed)
        .map(|(p, _)| *p);
    if let Some(part) = clicked {
        match part {
            Part::Label(i) | Part::Value(i, _) => {
                edit.row = i;
                edit.digit = None;
            }
            Part::Digit(i) => {
                edit.row = 2;
                edit.digit = Some(i);
                return;
            }
        }
    }
    if let Some(i) = edit.digit {
        if left || right {
            edit.digit = Some((i + if left { 3 } else { 1 }) % 4);
        }
        if up {
            edit.draft.password[i] = (edit.draft.password[i] + 1).min(6);
        }
        if down {
            edit.draft.password[i] = edit.draft.password[i].saturating_sub(1);
        }
        if accept {
            edit.digit = None;
        }
        return;
    }
    if up || down {
        edit.row = (edit.row + if up { 4 } else { 1 }) % 5;
    }
    let activate = accept || clicked.is_some();
    match edit.row {
        0 if activate || left || right => {
            edit.draft.vibration = !edit.draft.vibration;
            for (gamepad, _) in &pads {
                rumble.write(if edit.draft.vibration {
                    GamepadRumbleRequest::Add {
                        gamepad,
                        intensity: GamepadRumbleIntensity::weak_motor(0.35),
                        duration: std::time::Duration::from_millis(120),
                    }
                } else {
                    GamepadRumbleRequest::Stop { gamepad }
                });
            }
        }
        1 if activate || left || right => edit.draft.invincible = !edit.draft.invincible,
        2 if activate => edit.digit = Some(0),
        3 if activate => {
            *saved = edit.draft.clone();
            next.set(AppState::Paused);
        }
        4 if activate => next.set(AppState::Paused),
        _ => {}
    }
}
fn paint(
    edit: Res<Edit>,
    mut parts: Query<(
        &Part,
        &mut Visibility,
        Option<&mut ImageNode>,
        Option<&mut TextColor>,
    )>,
) {
    if !edit.is_changed() {
        return;
    }
    for (p, mut visible, mut img, text) in &mut parts {
        let selected = match *p {
            Part::Label(row) => edit.row == row,
            Part::Value(row, on) => {
                let current = if row == 0 {
                    edit.draft.vibration
                } else {
                    edit.draft.invincible
                };
                *visible = if on == current {
                    Visibility::Inherited
                } else {
                    Visibility::Hidden
                };
                edit.row == row
            }
            Part::Digit(i) => {
                if let Some(ref mut img) = img
                    && let Some(h) = edit.glyphs.get(edit.draft.password[i])
                {
                    img.image = h.clone();
                }
                edit.row == 2 && edit.digit.is_none_or(|n| i == n)
            }
        };
        let color = tint([255, 155, 0, if selected { 128 } else { 64 }]);
        if let Some(mut img) = img {
            img.color = color;
        }
        if let Some(mut text) = text {
            text.0 = color;
        }
    }
}
fn close(mut cmd: Commands, sheets: Query<Entity, With<Sheet>>) {
    for s in &sheets {
        cmd.entity(s).despawn();
    }
    cmd.remove_resource::<Edit>();
}
