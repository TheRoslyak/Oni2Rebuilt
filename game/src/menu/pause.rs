use super::{AppState, OgMenuMode, SelectedLayout};
use crate::frontend::{EventKind, HandlerKind, ItemKind, Page, StringSource};
use crate::player::sticks::StickSettings;
use bevy::prelude::*;

#[path = "options.rs"]
mod options;
pub use options::GameOptions;
pub struct PausePlugin;
#[derive(Resource, Default, PartialEq, Eq)]
pub enum PageMode {
    #[default]
    Pause,
    Failure,
}
#[derive(Event)]
pub struct MissionFailed;
#[derive(Component)]
struct Overlay;
#[derive(Component)]
struct Choice(usize);
#[derive(Default, Resource)]
struct Choices {
    actions: Vec<HandlerKind>,
    selected: usize,
}

pub fn starting_level(mut events: MessageReader<StateTransitionEvent<AppState>>) -> bool {
    events
        .read()
        .last()
        .is_none_or(|e| e.exited != Some(AppState::Paused))
}
pub fn leaving_level(mut events: MessageReader<StateTransitionEvent<AppState>>) -> bool {
    events
        .read()
        .last()
        .is_none_or(|e| !matches!(e.entered, Some(AppState::Paused | AppState::Controls | AppState::Options | AppState::InGame)))
}

impl Plugin for PausePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(options::OptionsPlugin).init_resource::<Choices>()
            .init_resource::<PageMode>()
            .add_observer(mission_failed)
            .add_systems(Update, player_death.run_if(in_state(AppState::InGame)))
            .add_systems(OnEnter(AppState::Paused), open)
            .add_systems(Update, input.run_if(in_state(AppState::Paused)))
            .add_systems(OnExit(AppState::Paused), close)
            .add_systems(
                OnExit(AppState::Paused),
                (
                    super::cleanup_game,
                    crate::blast_fx::reset_blast_flash_on_exit,
                    crate::oni2_loader::environment::reset_debug_light_grid_on_exit,
                )
                    .run_if(leaving_level),
            );
    }
}

fn mission_failed(
    _: On<MissionFailed>,
    state: Res<State<AppState>>,
    layout: Option<Res<SelectedLayout>>,
    mut mode: ResMut<PageMode>,
    mut next: ResMut<NextState<AppState>>,
) {
    if *state.get() == AppState::InGame && layout.is_some() {
        *mode = PageMode::Failure;
        next.set(AppState::Paused);
    }
}
fn player_death(
    mut events: MessageReader<crate::combat::events::DeathMessage>,
    players: Query<(), With<crate::player::components::Player>>,
    mut commands: Commands,
) {
    if events.read().any(|e| players.contains(e.entity)) {
        commands.trigger(MissionFailed);
    }
}
pub(super) fn rect(x: i32, y: i32, w: i32, h: i32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: percent(x as f32 * 100.0 / 512.0),
        top: percent(y as f32 * 100.0 / 448.0),
        width: percent(w as f32 * 100.0 / 512.0),
        height: percent(h as f32 * 100.0 / 448.0),
        ..default()
    }
}
// All authored coordinates and glyphs use the same scale on either axis.
pub(super) fn canvas(commands: &mut Commands, owner: impl Bundle) -> Entity {
    let outer = commands
        .spawn((
            owner,
            Node {
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .id();
    commands
        .spawn((
            Node {
                width: Val::Vh(100.0 * 512.0 / 448.0),
                max_width: percent(100),
                aspect_ratio: Some(512.0 / 448.0),
                ..default()
            },
            ChildOf(outer),
        ))
        .id()
}
fn tint([r, g, b, a]: [u8; 4]) -> Color {
    // The original GS uses 0x80 for full opacity.
    Color::srgba_u8(r, g, b, a.saturating_mul(2))
}

fn open(
    mut commands: Commands,
    mode: Res<PageMode>,
    layout: Option<Res<SelectedLayout>>,
    mut time: ResMut<Time<Virtual>>,
    mut choices: ResMut<Choices>,
    mut images: ResMut<Assets<Image>>,
    mut next: ResMut<NextState<AppState>>,
) {
    let name = if *mode == PageMode::Failure {
        "Mission_Failure"
    } else {
        "Pause_Menu"
    };
    let page = crate::vfs::read_to_string("Settings", "rbgame.ui")
        .ok()
        .and_then(|s| crate::frontend::parse_ui(&s).ok())
        .and_then(|ui| ui.pages.into_iter().find(|p| p.name == name));
    let Some(page) = page else {
        warn!("Unable to load {name} from Settings/rbgame.ui");
        next.set(AppState::InGame);
        return;
    };
    time.pause();
    *choices = Choices::default();
    let root = canvas(&mut commands, (Overlay, GlobalZIndex(100)));
    let level = layout.as_ref().map_or("", |v| v.0.as_str());
    draw_page(&mut commands, root, &page, level, &mut images, &mut choices);
    info!(
        "Opened {name} over {level} ({} actions)",
        choices.actions.len()
    );
}

fn draw_page(
    commands: &mut Commands,
    root: Entity,
    page: &Page,
    level: &str,
    images: &mut Assets<Image>,
    choices: &mut Choices,
) {
    let fonts = [
        ("hudlarge", FontSheet::load("hudlarge")),
        ("hudmedium", FontSheet::load("hudmedium")),
        ("fetitle", FontSheet::load("fetitle")),
    ];
    // Backdrops must be behind the grid even though the file lists the grid first.
    let mut items: Vec<_> = page.items.iter().filter(|i| i.is_visible).collect();
    items.sort_by_key(|i| {
        if i.name.contains("Screen_Darken") {
            0
        } else if i.name.contains("Behind_Grid") {
            1
        } else {
            2
        }
    });
    for item in items {
        match &item.kind {
            ItemKind::Rect2D(props) | ItemKind::Rect2DGrid { rect: props, .. } => {
                let (x, y) = props.top_left;
                let rgba = props.color;
                if let ItemKind::Rect2DGrid {
                    cell_dimensions, ..
                } = &item.kind
                {
                    let (dx, dy) = cell_dimensions.unwrap_or((16, 16));
                    let color = Color::srgba_u8(rgba[0], rgba[1], rgba[2], rgba[3] / 3);
                    for i in (0..props.width).step_by(dx.max(1) as usize) {
                        commands.spawn((
                            rect(x + i, y, 1, props.height),
                            BackgroundColor(color),
                            ChildOf(root),
                        ));
                    }
                    for j in (0..props.height).step_by(dy.max(1) as usize) {
                        commands.spawn((
                            rect(x, y + j, props.width, 1),
                            BackgroundColor(color),
                            ChildOf(root),
                        ));
                    }
                } else {
                    let mut e =
                        commands.spawn((rect(x, y, props.width, props.height), ChildOf(root)));
                    if let Some(texture) = &props.texture {
                        if let Some((img, _)) = crate::oni2_loader::parsers::texture::load_texture(
                            "texture", texture, images,
                        ) {
                            e.insert(ImageNode {
                                image: img,
                                color: tint(rgba),
                                ..default()
                            });
                        }
                    } else {
                        // Let the frozen level remain visible through the dark veil.
                        e.insert(BackgroundColor(Color::srgba_u8(
                            rgba[0], rgba[1], rgba[2], rgba[3],
                        )));
                    }
                }
            }
            ItemKind::QuadList2D(q) => {
                let (x, y) = q.top_left.unwrap_or_default();
                for quad in &q.quads {
                    let xmin = quad.iter().map(|p| p.0).min().unwrap_or(0);
                    let xmax = quad.iter().map(|p| p.0).max().unwrap_or(0);
                    let ymin = quad.iter().map(|p| p.1).min().unwrap_or(0);
                    let ymax = quad.iter().map(|p| p.1).max().unwrap_or(0);
                    commands.spawn((
                        rect(x + xmin, y + ymin, xmax - xmin, ymax - ymin),
                        BackgroundColor(tint(q.color)),
                        ChildOf(root),
                    ));
                }
            }
            ItemKind::Rect2DText {
                rect: props,
                string,
            } => {
                let (label, font) = match string {
                    StringSource::LevelName => (level, "hudmedium"),
                    StringSource::StringId(id) => match id.as_str() {
                        "Level_Select" => ("LEVEL SELECT", "fetitle"),
                        "PauseMenu_Cancel" => ("CANCEL", "hudmedium"),
                        "GamePaused" => ("GAME PAUSED", "fetitle"),
                        "Mission_Failure" => ("MISSION FAILURE", "fetitle"),
                        "ResumeGame" => ("RESUME GAME", "hudlarge"),
                        "Options_Title" => ("OPTIONS", "fetitle"),
                        "Options_On" => ("ON", "hudmedium"),
                        "Options_Off" => ("OFF", "hudmedium"),
                        "Vibration" => ("PAD VIBRATION", "hudmedium"),
                        "Invincibility" => ("INVINCIBILITY", "hudmedium"),
                        "OK" => ("OK", "hudlarge"),
                        "Cancel" => ("CANCEL", "hudlarge"),
                        "Options" => ("OPTIONS", "hudlarge"),
                        "AbortGame" => ("ABORT GAME", "hudlarge"),
                        "Main_Menu" => ("MAIN MENU", "hudlarge"),
                        "Retry" => ("RETRY", "hudlarge"),
                        "PauseMenu_Accept" => ("ACCEPT", "hudmedium"),
                        "PauseMenu_Resume" => ("RESUME", "hudmedium"),
                        other => (other, "hudmedium"),
                    },
                };
                let action = item
                    .events
                    .iter()
                    .filter(|ev| matches!(ev.kind, EventKind::InputOk))
                    .flat_map(|ev| &ev.handlers)
                    .map(|h| &h.kind)
                    .find(|h| {
                        matches!(
                            h,
                            HandlerKind::GameUnpause
                                | HandlerKind::GameAbort
                                | HandlerKind::GameReset
                                | HandlerKind::GoToPage(_)
                        )
                    });
                let (x, y) = props.top_left;
                let index = choices.actions.len();
                let color = if action.is_some() {
                    tint([255, 155, 0, if index == 0 { 128 } else { 64 }])
                } else {
                    tint(props.color)
                };
                if let Some(h) = action {
                    choices.actions.push(h.clone());
                }
                let sprite = fonts
                    .iter()
                    .find(|(k, _)| *k == font)
                    .and_then(|(_, f)| f.as_ref())
                    .and_then(|f| f.label(label));
                let id = if let Some((img, w, h)) = sprite {
                    let h = h.min(props.height);
                    let w = w.min(props.width);
                    let left = if item.name.ends_with("_Title") {
                        x.max(60)
                    } else {
                        x + (props.width - w) / 2
                    };
                    commands
                        .spawn((
                            rect(left, y, w, h),
                            ImageNode {
                                image: images.add(img),
                                color,
                                ..default()
                            },
                            ChildOf(root),
                        ))
                        .id()
                } else {
                    commands
                        .spawn((
                            rect(x, y, props.width, props.height),
                            Text::new(label),
                            TextLayout::new_with_justify(Justify::Center),
                            TextColor(color),
                            ChildOf(root),
                        ))
                        .id()
                };
                if let Some(part) = options::Part::from_name(&item.name) {
                    commands.entity(id).insert((Button, part));
                }
                if action.is_some() {
                    commands.entity(id).insert((Button, Choice(index)));
                }
            }
            _ => {}
        }
    }
}

fn input(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    profile: Res<StickSettings>,
    mode: Res<PageMode>,
    mut choices: ResMut<Choices>,
    mut next: ResMut<NextState<AppState>>,
    og: Option<Res<OgMenuMode>>,
    mut labels: Query<(&Choice, Option<&mut ImageNode>, Option<&mut TextColor>)>,
    clicks: Query<(&Choice,&Interaction),Changed<Interaction>>,
) {
    let clicked = clicks.iter().find(|(_,i)| **i==Interaction::Pressed).map(|(choice,_)|choice.0);
    if let Some(index)=clicked {choices.selected=index;}
    let key = |k| keys.just_pressed(profile.key(k));
    let pad = |b| pads.iter().any(|p| p.just_pressed(profile.button(b)));
    if *mode == PageMode::Pause && (key(KeyCode::Escape) || pad(GamepadButton::Start)) {
        next.set(AppState::InGame);
        return;
    }
    let n = choices.actions.len();
    if n == 0 {
        return;
    }
    if keys.just_pressed(KeyCode::ArrowDown) || key(KeyCode::KeyS) || pad(GamepadButton::DPadDown) {
        choices.selected = (choices.selected + 1) % n;
    }
    if keys.just_pressed(KeyCode::ArrowUp) || key(KeyCode::KeyW) || pad(GamepadButton::DPadUp) {
        choices.selected = (choices.selected + n - 1) % n;
    }
    for (choice, img, text) in &mut labels {
        let c = tint([
            255,
            155,
            0,
            if choice.0 == choices.selected {
                128
            } else {
                64
            },
        ]);
        if let Some(mut img) = img {
            img.color = c;
        }
        if let Some(mut text) = text {
            text.0 = c;
        }
    }
    if clicked.is_some() || key(KeyCode::Enter) || pad(GamepadButton::South) {
        match &choices.actions[choices.selected] {
            HandlerKind::GameUnpause => next.set(AppState::InGame),
            HandlerKind::GameAbort => next.set(if og.is_some() {
                AppState::FrontEnd
            } else {
                AppState::Title
            }),
            HandlerKind::GameReset => next.set(AppState::LoadingLayout),
            HandlerKind::GoToPage(page) if page == "Options" => next.set(AppState::Options),
            _ => {}
        }
    }
}
fn close(mut commands: Commands, q: Query<Entity, With<Overlay>>, mut time: ResMut<Time<Virtual>>, mut transitions: MessageReader<StateTransitionEvent<AppState>>) {
    for entity in &q {
        commands.entity(entity).despawn();
    }
    if !transitions.read().any(|e| matches!(e.entered, Some(AppState::Controls | AppState::Options))) { time.unpause(); }
}

/// Use the retail level-select layout while keeping development layouts accessible at the end.
pub(super) fn level_select(
    commands: &mut Commands,
    images: &mut Assets<Image>,
    all: &[(String, String)],
    first: usize,
    controls: bool,
) -> bool {
    use crate::frontend::ItemKind;
    let page = crate::vfs::read_to_string("Settings", "rbfrontend.ui")
        .ok()
        .and_then(|s| crate::frontend::parse_ui(&s).ok())
        .and_then(|ui| ui.pages.into_iter().find(|p| p.name == "Choose_Level"));
    let Some(page) = page else {
        return false;
    };
    let Some(list) = page.items.iter().find_map(|i| {
        if let ItemKind::LevelList(p) = &i.kind {
            Some(p)
        } else {
            None
        }
    }) else {
        return false;
    };
    let root = canvas(
        commands,
        (
            super::MenuRoot,
            BackgroundColor(Color::srgb(0.055, 0.038, 0.028)),
        ),
    );
    draw_page(commands, root, &page, "", images, &mut Choices::default());
    let mut entries = super::parse_gamedata_levels();
    let campaign: std::collections::HashSet<_> = entries
        .iter()
        .map(|(k, _)| k.to_ascii_lowercase())
        .collect();
    entries.extend(
        all.iter()
            .filter(|(k, _)| !campaign.contains(&k.to_ascii_lowercase()))
            .cloned(),
    );
    let (x, _) = list.rect.top_left;
    let Some(grid) = page.items.iter().find_map(|item| match &item.kind {
        ItemKind::Rect2DGrid { rect, .. } => Some(rect),
        _ => None,
    }) else { return false; };
    let font = FontSheet::load(
        list.font
            .as_deref()
            .unwrap_or("hudLarge")
            .to_ascii_lowercase()
            .as_str(),
    );
    let row_height = 24;
    let visible_height = row_height * super::LEVEL_ROWS as i32;
    let y = grid.top_left.1 + (grid.height - visible_height) / 2;
    let first = first.min(entries.len().saturating_sub(super::LEVEL_ROWS));
    let bright = tint(list.color_highlight.unwrap_or([255, 155, 0, 128]));
    let normal = tint(list.color_normal.unwrap_or([255, 155, 0, 64]));
    let container = commands
        .spawn((
            Node {
                flex_direction: FlexDirection::Column,
                overflow: Overflow::clip(),
                ..rect(x, y, list.rect.width, visible_height)
            },
            super::LevelWindow { first, wheel: 0.0, bright, normal },
            super::LayoutCursor {
                index: Some(first),
                ..default()
            },
            ScrollPosition::default(),
            ChildOf(root),
        ))
        .id();
    for (index, (folder, label)) in entries.iter().enumerate() {
        let button = commands
            .spawn((
                Button,
                Node {
                    width: percent(100),
                    display: if (first..first + super::LEVEL_ROWS).contains(&index) { Display::Flex } else { Display::None },
                    height: percent(row_height as f32 * 100.0 / visible_height as f32),
                    flex_shrink: 0.0,
                    align_items: AlignItems::Center,
                    ..default()
                },
                BackgroundColor(Color::NONE),
                super::LayoutButton(folder.clone()),
                ChildOf(container),
            ))
            .id();
        let color = if index == first { bright } else { normal };
        if let Some((img, w, h)) = font.as_ref().and_then(|f| f.label(label)) {
            commands.spawn((
                ImageNode {
                    image: images.add(img),
                    color,
                    ..default()
                },
                Node {
                    width: percent(w as f32 * 100.0 / list.rect.width as f32),
                    aspect_ratio: Some(w as f32 / h as f32),
                    height: Val::Auto,
                    ..default()
                },
                ChildOf(button),
            ));
        } else {
            commands.spawn((Text::new(label.clone()), TextColor(color), ChildOf(button)));
        }
    }
    if controls {
        commands
            .spawn((
                Button,
                super::ControlsButton,
                rect(424, 8, 84, 20),
                ChildOf(root),
            ))
            .with_child((
                Text::new("Controls (F1)"),
                TextFont {
                    font_size: 14.0,
                    ..default()
                },
                TextColor(tint([255, 155, 0, 90])),
            ));
    }
    true
}

pub(super) fn highlight_levels(
    lists: Query<(&super::LayoutCursor, &super::LevelWindow, &Children),
        Or<(Changed<super::LayoutCursor>, Changed<super::LevelWindow>)>>,
    mut rows: Query<(&Children, &mut Node), With<super::LayoutButton>>,
    mut labels: Query<(Option<&mut ImageNode>, Option<&mut TextColor>)>,
) {
    for (cursor, page, buttons) in &lists {
        for (index, row) in buttons.iter().enumerate() {
            if let Ok((children, mut node)) = rows.get_mut(row) {
                node.display = if (page.first..page.first + super::LEVEL_ROWS).contains(&index) {
                    Display::Flex
                } else { Display::None };
                let color = if cursor.index == Some(index) { page.bright } else { page.normal };
                for child in children {
                    if let Ok((image, text)) = labels.get_mut(*child) {
                        if let Some(mut image) = image { image.color = color; }
                        if let Some(mut text) = text { text.0 = color; }
                    }
                }
            }
        }
    }
}

// The source font project contains a UTF-16 header, glyph rectangles, bearings
// and advances. The accompanying TGA is the original artist's glyph atlas.
struct FontSheet {
    atlas: image::RgbaImage,
    glyphs: std::collections::HashMap<char, [i32; 6]>,
}
impl FontSheet {
    fn load(name: &str) -> Option<Self> {
        let data = crate::vfs::read("fonts", &format!("{name}.fontproj")).ok()?;
        let i = data.windows(6).position(|w| w == b"2\x00.\x000\x00")? + 6;
        let mut words = data
            .get(i..)?
            .chunks_exact(4)
            .map(|w| i32::from_le_bytes(w.try_into().unwrap()));
        let count = usize::try_from(words.next()?).ok()?;
        let mut glyphs = std::collections::HashMap::new();
        for _ in 0..count {
            let ch = char::from_u32(words.next()? as u32)?;
            glyphs.insert(
                ch,
                [
                    words.next()?,
                    words.next()?,
                    words.next()?,
                    words.next()?,
                    words.next()?,
                    words.next()?,
                ],
            );
        }
        let bytes = crate::vfs::read("fonts", &format!("{name}.tga")).ok()?;
        let atlas = image::load_from_memory_with_format(&bytes, image::ImageFormat::Tga)
            .ok()?
            .to_rgba8();
        Some(Self { atlas, glyphs })
    }
    fn label(&self, text: &str) -> Option<(Image, i32, i32)> {
        let mut cursor = 0;
        let mut glyphs = Vec::new();
        for ch in text.chars() {
            if let Some(&[x, r, y, b, bearing, advance]) = self.glyphs.get(&ch) {
                if x >= 0
                    && y >= 0
                    && r >= x
                    && b >= y
                    && r < self.atlas.width() as i32
                    && b < self.atlas.height() as i32
                {
                    glyphs.push((cursor, x, r, y, b, bearing));
                }
                cursor += advance.max(r - x + 1) + 1;
            } else {
                cursor += 8;
            }
        }
        // The bearing locates the BOTTOM of each glyph relative to the baseline.
        // Fixed face metrics keep strings with and without descenders on the same line.
        let top = self.glyphs.values().map(|g| g[4] - (g[3] - g[2])).min()?;
        let bottom = self.glyphs.values().map(|g| g[4]).max()?;
        let height = bottom - top + 1;
        let width = glyphs
            .iter()
            .map(|(start, x, r, _, _, _)| start + r - x + 1)
            .max()?
            .max(cursor);
        let mut out = image::RgbaImage::new(width as u32, height as u32);
        for (start, x, r, y, b, bearing) in glyphs {
            for j in y..=b {
                for i in x..=r {
                    let src = *self.atlas.get_pixel(i as u32, j as u32);
                    let dst =
                        out.get_pixel_mut((start + i - x) as u32, (bearing - (b - j) - top) as u32);
                    if src[3] > dst[3] {
                        *dst = src;
                    }
                }
            }
        }
        let img = Image::from_dynamic(image::DynamicImage::ImageRgba8(out), true, default());
        Some((img, width, height))
    }
}
