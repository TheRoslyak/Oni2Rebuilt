use super::{
    AppState,
    pause::{canvas, rect},
};
use crate::player::sticks::{ProfileFile, StickSettings, bindable_keys};
use bevy::prelude::*;

pub struct ControlsPlugin;
#[derive(Resource)]
pub(super) struct Origin(AppState);
impl Origin {
    pub(super) fn open(&mut self, from: AppState, next: &mut NextState<AppState>) {
        self.0 = from;
        next.set(AppState::Controls);
    }
}
#[derive(Component)]
struct Title;
#[derive(Component)]
struct Start;
#[derive(Component)]
struct TitleOptions;
#[derive(Component)]
struct Panel;
#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Row {
    Tab(usize),
    Value(usize),
    Less(usize),
    More(usize),
    Prev,
    Next,
    Defaults,
    Apply,
    Back,
}
#[derive(Component)]
struct RowLabel(Row);
#[derive(Component)]
struct Status;
#[derive(Resource)]
struct Editor {
    draft: StickSettings,
    tab: usize,
    page: usize,
    focus: Row,
    capturing: bool,
    notice: String,
}
const TABS: [&str; 3] = ["Sticks", "Keyboard", "DualSense"];
const AXES: [&str; 9] = [
    "Movement: invert X",
    "Movement: invert Y",
    "Movement: swap X / Y",
    "Camera: invert X",
    "Camera: invert Y",
    "Camera: swap X / Y",
    "Stick dead zone",
    "Camera sensitivity",
    "Camera auto-follow",
];
const KEYS: &[(&str, KeyCode)] = {
    use KeyCode::*;
    &[
        ("Attack", Space),
        ("Secondary attack", KeyR),
        ("Action / Fire", KeyE),
        ("Jump", KeyQ),
        ("Block", ShiftLeft),
        ("Sweep attack", Tab),
        ("Aim / Pick up", ControlLeft),
        ("Crouch", KeyC),
        ("Draw / Holster", KeyV),
        ("Items", Numpad8),
        ("Weapons", Numpad2),
        ("Previous item", Numpad4),
        ("Next item", Numpad6),
        ("Pause", Escape),
        ("Confirm", Enter),
        ("Forward", KeyW),
        ("Backward", KeyS),
        ("Move left", KeyA),
        ("Move right", KeyD),
    ]
};
const PADS: &[(&str, GamepadButton)] = {
    use GamepadButton::*;
    &[
        ("Attack", North),
        ("Secondary attack", West),
        ("Action / Fire", East),
        ("Jump", South),
        ("Block", LeftTrigger2),
        ("Sweep attack", LeftTrigger),
        ("Aim / Pick up", RightTrigger),
        ("Crouch", RightTrigger2),
        ("Draw / Holster", RightThumb),
        ("Items", DPadUp),
        ("Weapons", DPadDown),
        ("Previous item", DPadLeft),
        ("Next item", DPadRight),
        ("Pause", Start),
        ("Controls", Select),
    ]
};
const PAGE: usize = 6;
impl Editor {
    fn len(&self) -> usize {
        [AXES.len(), KEYS.len(), PADS.len()][self.tab]
    }
    fn rows(&self) -> Vec<Row> {
        let mut rows: Vec<_> = (0..3).map(Row::Tab).collect();
        rows.extend((0..PAGE.min(self.len() - self.page * PAGE)).map(Row::Value));
        rows.extend([Row::Prev, Row::Next, Row::Defaults, Row::Apply, Row::Back]);
        rows
    }
    fn value(&self, n: usize) -> String {
        let i = self.page * PAGE + n;
        if i >= self.len() {
            return String::new();
        }
        match self.tab {
            0 => {
                let s = &self.draft;
                let v = match i {
                    6 => format!("{}%", (s.deadzone * 100.0).round()),
                    7 => format!("{:.1}x", s.camera_speed),
                    _ => {
                        let b = match i {
                            0 => s.left.invert_x,
                            1 => s.left.invert_y,
                            2 => s.left.swap_xy,
                            3 => s.right.invert_x,
                            4 => s.right.invert_y,
                            5 => s.right.swap_xy,
                            _ => s.auto_follow,
                        };
                        if b { "On" } else { "Off" }.into()
                    }
                };
                format!("{}       {}", AXES[i], v)
            }
            1 => format!(
                "{}       {}",
                KEYS[i].0,
                format!("{:?}", self.draft.key(KEYS[i].1)).trim_start_matches("Key")
            ),
            _ => format!(
                "{}       {}",
                PADS[i].0,
                pad_label(self.draft.button(PADS[i].1))
            ),
        }
    }
    fn adjust(&mut self, n: usize, step: i32) {
        let i = self.page * PAGE + n;
        let s = &mut self.draft;
        match i {
            0 => s.left.invert_x ^= true,
            1 => s.left.invert_y ^= true,
            2 => s.left.swap_xy ^= true,
            3 => s.right.invert_x ^= true,
            4 => s.right.invert_y ^= true,
            5 => s.right.swap_xy ^= true,
            6 => s.deadzone = ((s.deadzone * 100.0).round() + step as f32).clamp(0.0, 80.0) / 100.0,
            7 => {
                s.camera_speed =
                    ((s.camera_speed * 10.0).round() + step as f32).clamp(1.0, 40.0) / 10.0
            }
            _ => s.auto_follow ^= true,
        }
        self.notice.clear();
    }
}
fn pad_label(b: GamepadButton) -> String {
    use GamepadButton::*;
    match b {
        South => "Cross",
        East => "Circle",
        West => "Square",
        North => "Triangle",
        LeftTrigger => "L1",
        RightTrigger => "R1",
        LeftTrigger2 => "L2",
        RightTrigger2 => "R2",
        LeftThumb => "L3",
        RightThumb => "R3",
        Start => "Options",
        Select => "Create",
        _ => return format!("{b:?}"),
    }
    .into()
}
impl Plugin for ControlsPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(Origin(AppState::Title))
            .add_systems(OnEnter(AppState::Title), title)
            .add_systems(Update, title_input.run_if(in_state(AppState::Title)))
            .add_systems(OnExit(AppState::Title), clear::<Title>)
            .add_systems(OnEnter(AppState::Controls), open)
            .add_systems(
                Update,
                (edit, paint).chain().run_if(in_state(AppState::Controls)),
            )
            .add_systems(OnExit(AppState::Controls), clear::<Panel>)
            .add_systems(
                Update,
                shortcut.run_if(
                    in_state(AppState::InGame)
                        .or(in_state(AppState::Menu))
                        .or(in_state(AppState::Paused)),
                ),
            );
    }
}
fn clear<T: Component>(mut cmd: Commands, q: Query<Entity, With<T>>) {
    for e in &q {
        cmd.entity(e).despawn();
    }
}
fn title(mut cmd: Commands, mut images: ResMut<Assets<Image>>) {
    cmd.spawn((Camera2d, Title));
    let root = canvas(&mut cmd, (Title, BackgroundColor(Color::BLACK)));
    let bg = cmd
        .spawn((Button, Start, rect(0, 0, 512, 448), ChildOf(root)))
        .id();
    if let Some(img) = crate::vfs::read("texture", "ui_bg_oni2.tga")
        .ok()
        .and_then(|b| image::load_from_memory_with_format(&b, image::ImageFormat::Tga).ok())
    {
        cmd.entity(bg)
            .insert(ImageNode::new(images.add(Image::from_dynamic(
                img,
                true,
                default(),
            ))));
    } else {
        cmd.entity(bg).with_child((
            Text::new("ONI 2   /   PRESS START"),
            TextFont::from_font_size(30.0),
        ));
    }
    cmd.spawn((
        Button,
        TitleOptions,
        rect(15, 401, 153, 34),
        BackgroundColor(Color::srgba(0.035, 0.015, 0.055, 0.90)),
        ChildOf(root),
        Name::new("Title options"),
    ))
    .with_child((
        Text::new("OPTIONS   /   F1"),
        TextColor(gold()),
        TextFont::from_font_size(16.0),
    ));
}
fn gold() -> Color {
    Color::srgb(1.0, 0.71, 0.24)
}
fn title_input(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    profile: Res<StickSettings>,
    start: Query<&Interaction, (With<Start>, Changed<Interaction>)>,
    options: Query<&Interaction, (With<TitleOptions>, Changed<Interaction>)>,
    mut origin: ResMut<Origin>,
    mut next: ResMut<NextState<AppState>>,
) {
    let pad = |b| pads.iter().any(|p| p.just_pressed(profile.button(b)));
    if keys.just_pressed(KeyCode::F1)
        || pad(GamepadButton::Select)
        || options.iter().any(|i| *i == Interaction::Pressed)
    {
        origin.open(AppState::Title, &mut next);
    } else if keys.just_pressed(profile.key(KeyCode::Enter))
        || keys.just_pressed(KeyCode::Space)
        || pad(GamepadButton::Start)
        || pad(GamepadButton::South)
        || start.iter().any(|i| *i == Interaction::Pressed)
    {
        next.set(AppState::Menu);
    }
}
fn shortcut(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    profile: Res<StickSettings>,
    state: Res<State<AppState>>,
    mut mode: ResMut<super::pause::PageMode>,
    mut origin: ResMut<Origin>,
    mut next: ResMut<NextState<AppState>>,
) {
    if keys.just_pressed(KeyCode::F1)
        || pads
            .iter()
            .any(|p| p.just_pressed(profile.button(GamepadButton::Select)))
    {
        let from = if *state.get() == AppState::InGame {
            *mode = super::pause::PageMode::Pause;
            AppState::Paused
        } else {
            state.get().clone()
        };
        origin.open(from, &mut next);
    } else if *state.get() == AppState::Menu
        && (keys.just_pressed(profile.key(KeyCode::Escape))
            || pads
                .iter()
                .any(|p| p.just_pressed(profile.button(GamepadButton::East))))
    {
        next.set(AppState::Title);
    }
}
fn open(
    mut cmd: Commands,
    profile: Res<StickSettings>,
    origin: Res<Origin>,
    mut time: ResMut<Time<Virtual>>,
) {
    if origin.0 == AppState::Paused {
        time.pause();
    } else {
        cmd.spawn((Camera2d, Panel));
    }
    let root = canvas(
        &mut cmd,
        (
            Panel,
            GlobalZIndex(150),
            BackgroundColor(Color::srgba(
                0.035,
                0.025,
                0.045,
                if origin.0 == AppState::Paused {
                    0.55
                } else {
                    0.9
                },
            )),
        ),
    );
    cmd.spawn((
        rect(32, 23, 450, 42),
        Text::new("OPTIONS   /   CONTROLS"),
        TextFont::from_font_size(30.0),
        TextColor(gold()),
        ChildOf(root),
    ));
    for (i, title) in TABS.iter().enumerate() {
        button(
            &mut cmd,
            root,
            Row::Tab(i),
            rect(32 + i as i32 * 151, 82, 145, 27),
            title,
        );
    }
    for i in 0..PAGE {
        button(
            &mut cmd,
            root,
            Row::Value(i),
            rect(32, 118 + i as i32 * 32, 448, 29),
            "",
        );
        button(
            &mut cmd,
            root,
            Row::Less(i),
            rect(390, 118 + i as i32 * 32, 40, 29),
            "-",
        );
        button(
            &mut cmd,
            root,
            Row::More(i),
            rect(440, 118 + i as i32 * 32, 40, 29),
            "+",
        );
    }
    button(
        &mut cmd,
        root,
        Row::Prev,
        rect(32, 315, 120, 26),
        "< Previous",
    );
    button(&mut cmd, root, Row::Next, rect(355, 315, 125, 26), "Next >");
    cmd.spawn((
        rect(32, 350, 448, 35),
        Text::new(""),
        TextFont::from_font_size(16.0),
        TextColor(Color::WHITE),
        Status,
        ChildOf(root),
    ));
    for (i, (r, name)) in [
        (Row::Defaults, "Defaults"),
        (Row::Apply, "Save"),
        (Row::Back, "Back"),
    ]
    .into_iter()
    .enumerate()
    {
        button(
            &mut cmd,
            root,
            r,
            rect(32 + i as i32 * 151, 400, 145, 30),
            name,
        );
    }
    cmd.insert_resource(Editor {
        draft: (*profile).clone(),
        tab: 0,
        page: 0,
        focus: Row::Tab(0),
        capturing: false,
        notice: String::new(),
    });
}
fn button(cmd: &mut Commands, parent: Entity, r: Row, node: Node, label: &str) {
    cmd.spawn((
        Button,
        r,
        Node {
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(px(10)),
            ..node
        },
        ChildOf(parent),
    ))
    .with_child((
        Text::new(label),
        TextFont::from_font_size(18.0),
        TextColor(Color::WHITE),
        RowLabel(r),
    ));
}
fn edit(
    mut ed: ResMut<Editor>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    changed: Query<(&Row, &Interaction), Changed<Interaction>>,
    mut profile: ResMut<StickSettings>,
    mut file: ResMut<ProfileFile>,
    origin: Res<Origin>,
    mut next: ResMut<NextState<AppState>>,
) {
    let clicked = changed
        .iter()
        .find(|(_, i)| **i == Interaction::Pressed)
        .map(|(r, _)| *r);
    if ed.capturing {
        if clicked == Some(Row::Back) || keys.just_pressed(KeyCode::F1) {
            ed.capturing = false;
            ed.notice.clear();
            return;
        }
        let Row::Value(n) = ed.focus else { return };
        let i = ed.page * PAGE + n;
        if ed.tab == 1 {
            if let Some(&k) = keys
                .get_just_pressed()
                .find(|k| bindable_keys().contains(k))
            {
                let logical = KEYS[i].1;
                let old = ed.draft.key(logical);
                if let Some(&(_, other)) = KEYS
                    .iter()
                    .find(|(_, l)| *l != logical && ed.draft.key(*l) == k)
                {
                    ed.draft.bind_key(other, old);
                }
                ed.draft.bind_key(logical, k);
            } else {
                return;
            }
        } else if let Some(b) = GamepadButton::all()
            .into_iter()
            .find(|b| pads.iter().any(|p| p.just_pressed(*b)))
        {
            let logical = PADS[i].1;
            let old = ed.draft.button(logical);
            if let Some(&(_, other)) = PADS
                .iter()
                .find(|(_, l)| *l != logical && ed.draft.button(*l) == b)
            {
                ed.draft.bind_button(other, old);
            }
            ed.draft.bind_button(logical, b);
        } else {
            return;
        }
        ed.capturing = false;
        ed.notice.clear();
        return;
    }
    let pad = |b| pads.iter().any(|p| p.just_pressed(profile.button(b)));
    if keys.just_pressed(KeyCode::Escape) || pad(GamepadButton::East) {
        next.set(origin.0.clone());
        return;
    }
    if let Some(r) = clicked {
        ed.focus = r;
    }
    let dir = (keys.just_pressed(KeyCode::ArrowDown) || pad(GamepadButton::DPadDown)) as i32
        - (keys.just_pressed(KeyCode::ArrowUp) || pad(GamepadButton::DPadUp)) as i32;
    if dir != 0 {
        let rows = ed.rows();
        let idx = rows.iter().position(|r| *r == ed.focus).unwrap_or(0);
        ed.focus = rows[(idx as i32 + dir).rem_euclid(rows.len() as i32) as usize];
    }
    let dx = (keys.just_pressed(KeyCode::ArrowRight) || pad(GamepadButton::DPadRight)) as i32
        - (keys.just_pressed(KeyCode::ArrowLeft) || pad(GamepadButton::DPadLeft)) as i32;
    if dx != 0 {
        match ed.focus {
            Row::Value(n) if ed.tab == 0 => ed.adjust(n, dx),
            Row::Tab(i) => {
                ed.tab = (i as i32 + dx).rem_euclid(3) as usize;
                ed.focus = Row::Tab(ed.tab);
                ed.page = 0;
                ed.notice.clear();
            }
            _ => {}
        }
        return;
    }
    if clicked.is_none() && !keys.just_pressed(KeyCode::Enter) && !pad(GamepadButton::South) {
        return;
    }
    match ed.focus {
        Row::Tab(t) => {
            ed.tab = t;
            ed.page = 0;
            ed.notice.clear();
        }
        Row::Prev | Row::Next => {
            let pages = ed.len().div_ceil(PAGE) as i32;
            let d = if ed.focus == Row::Next { 1 } else { -1 };
            ed.page = (ed.page as i32 + d).rem_euclid(pages) as usize;
            ed.notice.clear();
        }
        Row::Less(n) | Row::More(n) => {
            let d = if ed.focus == Row::Less(n) { -1 } else { 1 };
            ed.focus = Row::Value(n);
            ed.adjust(n, d);
        }
        Row::Value(n) if ed.tab == 0 => ed.adjust(n, 1),
        Row::Value(_) => {
            ed.capturing = true;
        }
        Row::Defaults => {
            ed.draft = StickSettings::default();
            ed.notice = "Defaults selected. Save to apply.".into();
        }
        Row::Apply => match file.save(&ed.draft) {
            Ok(()) => {
                *profile = ed.draft.clone();
                ed.notice = "Controls saved.".into();
            }
            Err(e) => ed.notice = format!("Save failed: {e}"),
        },
        Row::Back => next.set(origin.0.clone()),
    }
}
fn paint(
    ed: Res<Editor>,
    mut rows: Query<(&Row, &mut Node, &mut BackgroundColor)>,
    mut labels: Query<(&RowLabel, &mut Text, &mut TextColor), Without<Status>>,
    mut status: Query<&mut Text, With<Status>>,
) {
    if !ed.is_changed() {
        return;
    }
    for (r, mut node, mut bg) in &mut rows {
        let numeric = |n: usize| ed.tab == 0 && matches!(ed.page * PAGE + n, 6 | 7);
        let visible = match *r {
            Row::Less(n) | Row::More(n) => numeric(n),
            Row::Value(n) => ed.page * PAGE + n < ed.len(),
            _ => true,
        };
        if let Row::Value(n) = *r {
            node.width = percent(if numeric(n) { 350.0 } else { 448.0 } * 100.0 / 512.0);
        }
        node.display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        bg.0 = if *r == ed.focus {
            Color::srgba(0.43, 0.26, 0.11, 0.8)
        } else {
            Color::srgba(0.10, 0.085, 0.12, 0.9)
        };
    }
    for (r, mut t, mut color) in &mut labels {
        if let Row::Value(n) = r.0 {
            t.0 = ed.value(n);
        }
        color.0 = if r.0 == ed.focus || r.0 == Row::Tab(ed.tab) {
            gold()
        } else {
            Color::srgb(0.9, 0.86, 0.80)
        };
    }
    if let Ok(mut t) = status.single_mut() {
        t.0 = if ed.capturing {
            "Press the new input. F1 or Back cancels.".into()
        } else if !ed.notice.is_empty() {
            ed.notice.clone()
        } else {
            format!(
                "{} / {}     {}",
                ed.page + 1,
                ed.len().div_ceil(PAGE),
                if ed.tab == 0 {
                    "Left / Right to adjust"
                } else {
                    "Select an action to rebind"
                }
            )
        };
    }
}
