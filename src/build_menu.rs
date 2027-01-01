//! Lets the player choose, place, rotate and remove buildings.

use bandwurm_sim::{BuildingKind, Command, Direction, PlacementError, TilePos};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::simulation::{tile_at, tile_corner, ActiveSimulation, CommandQueue};
use crate::world_view::{building_extent, insert_building_art, Art};

const GHOST_LAYER: f32 = 20.0;
const SELECTION_KEYS: [KeyCode; BuildingKind::ALL.len()] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
];

pub struct BuildMenuPlugin;

impl Plugin for BuildMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<BuildMode>()
            .init_resource::<HoveredTile>()
            .add_systems(Startup, spawn_menu)
            .add_systems(
                Update,
                (
                    find_hovered_tile,
                    select_building,
                    rotate,
                    place_and_remove,
                    (draw_ghost, highlight_selection, show_hint),
                )
                    .chain(),
            );
    }
}

/// What the player is about to build.
#[derive(Resource, Default)]
pub struct BuildMode {
    selected: Option<BuildingKind>,
    direction: Direction,
}

impl BuildMode {
    /// Puts the selected building away. Returns whether there was one.
    pub fn cancel(&mut self) -> bool {
        self.selected.take().is_some()
    }
}

/// The tile below the mouse cursor.
#[derive(Resource, Default)]
struct HoveredTile(Option<TilePos>);

#[derive(Component)]
struct MenuEntry(BuildingKind);

#[derive(Component)]
struct HintText;

#[derive(Component)]
struct Ghost;

fn name(kind: BuildingKind) -> &'static str {
    match kind {
        BuildingKind::Belt => "Förderband",
        BuildingKind::Drill => "Bohrer",
        BuildingKind::Furnace => "Ofen",
        BuildingKind::Assembler => "Montagemaschine",
        BuildingKind::Chest => "Kiste",
    }
}

fn explain(error: PlacementError) -> &'static str {
    match error {
        PlacementError::Unexplored => "Dieses Gebiet ist noch nicht erkundet.",
        PlacementError::Occupied => "Hier steht schon ein Gebäude.",
        PlacementError::NoOre => "Ein Bohrer braucht Erz unter sich.",
    }
}

/// The bottom left tile of a building that is centered on the hovered tile.
fn origin_below_cursor(kind: BuildingKind, hovered: TilePos) -> TilePos {
    let shift = (kind.size() - 1) / 2;
    hovered.offset(-shift, -shift)
}

fn spawn_menu(mut commands: Commands) {
    let font = TextFont {
        font_size: FontSize::Px(16.0),
        ..default()
    };
    commands
        .spawn(Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(16.0),
            width: Val::Percent(100.0),
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            row_gap: Val::Px(8.0),
            ..default()
        })
        .with_children(|menu| {
            menu.spawn((HintText, Text::default(), font.clone()));
            menu.spawn(Node {
                flex_wrap: FlexWrap::Wrap,
                justify_content: JustifyContent::Center,
                column_gap: Val::Px(8.0),
                row_gap: Val::Px(8.0),
                ..default()
            })
            .with_children(|row| {
                for (index, kind) in BuildingKind::ALL.into_iter().enumerate() {
                    row.spawn((
                        MenuEntry(kind),
                        Node {
                            padding: UiRect::axes(Val::Px(12.0), Val::Px(8.0)),
                            ..default()
                        },
                        BackgroundColor::default(),
                        children![(
                            Text::new(format!("{} {}", index + 1, name(kind))),
                            font.clone()
                        )],
                    ));
                }
            });
        });
}

fn find_hovered_tile(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    mut hovered: ResMut<HoveredTile>,
) {
    let (camera, transform) = *camera;
    hovered.0 = window
        .cursor_position()
        .and_then(|cursor| camera.viewport_to_world_2d(transform, cursor).ok())
        .map(tile_at);
}

fn select_building(keys: Res<ButtonInput<KeyCode>>, mut mode: ResMut<BuildMode>) {
    for (key, kind) in SELECTION_KEYS.into_iter().zip(BuildingKind::ALL) {
        if keys.just_pressed(key) {
            mode.selected = if mode.selected == Some(kind) {
                None
            } else {
                Some(kind)
            };
        }
    }
}

/// Turns the selected building, or the one below the cursor if none is selected.
fn rotate(
    keys: Res<ButtonInput<KeyCode>>,
    hovered: Res<HoveredTile>,
    mut mode: ResMut<BuildMode>,
    mut queue: ResMut<CommandQueue>,
) {
    if !keys.just_pressed(KeyCode::KeyR) {
        return;
    }
    if mode.selected.is_some() {
        mode.direction = mode.direction.clockwise();
    } else if let Some(tile) = hovered.0 {
        queue.push(Command::Rotate { tile });
    }
}

fn place_and_remove(
    buttons: Res<ButtonInput<MouseButton>>,
    hovered: Res<HoveredTile>,
    mode: Res<BuildMode>,
    active: Res<ActiveSimulation>,
    mut queue: ResMut<CommandQueue>,
) {
    let Some(tile) = hovered.0 else {
        return;
    };
    let simulation = active.get();
    if buttons.pressed(MouseButton::Right) {
        if simulation.buildings().at(tile).is_some() {
            queue.push(Command::Remove { tile });
        }
    } else if let (true, Some(kind)) = (buttons.pressed(MouseButton::Left), mode.selected) {
        let origin = origin_below_cursor(kind, tile);
        if simulation.check_placement(kind, origin).is_ok() {
            queue.push(Command::Build {
                kind,
                origin,
                direction: mode.direction,
            });
        }
    }
}

/// Shows where the selected building would go, in red if it does not fit.
fn draw_ghost(
    mut commands: Commands,
    mode: Res<BuildMode>,
    hovered: Res<HoveredTile>,
    active: Res<ActiveSimulation>,
    art: Res<Art>,
    ghosts: Query<Entity, With<Ghost>>,
) {
    for ghost in &ghosts {
        commands.entity(ghost).despawn();
    }
    let (Some(kind), Some(tile)) = (mode.selected, hovered.0) else {
        return;
    };
    let origin = origin_below_cursor(kind, tile);
    let color = if active.get().check_placement(kind, origin).is_ok() {
        Color::srgba(0.5, 1.0, 0.5, 0.6)
    } else {
        Color::srgba(1.0, 0.35, 0.35, 0.6)
    };
    let position = tile_corner(origin) + building_extent(kind) / 2.0;
    let mut ghost = commands.spawn((
        Ghost,
        Transform::from_translation(position.extend(GHOST_LAYER)),
    ));
    insert_building_art(&mut ghost, &art, kind, mode.direction, color);
}

fn highlight_selection(
    mode: Res<BuildMode>,
    mut entries: Query<(&MenuEntry, &mut BackgroundColor)>,
) {
    if !mode.is_changed() {
        return;
    }
    for (entry, mut background) in &mut entries {
        background.0 = if mode.selected == Some(entry.0) {
            Color::srgb_u8(61, 89, 161)
        } else {
            Color::srgba_u8(36, 40, 59, 230)
        };
    }
}

/// Explains why the selected building does not fit at the cursor.
fn show_hint(
    mode: Res<BuildMode>,
    hovered: Res<HoveredTile>,
    active: Res<ActiveSimulation>,
    mut hint: Single<&mut Text, With<HintText>>,
) {
    let problem = mode.selected.zip(hovered.0).and_then(|(kind, tile)| {
        active
            .get()
            .check_placement(kind, origin_below_cursor(kind, tile))
            .err()
    });
    let text = problem.map(explain).unwrap_or_default();
    if hint.0 != text {
        hint.0 = text.to_owned();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::SimulationPlugin;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    const TILE: TilePos = TilePos::new(2, 3);

    /// An app without a window in which the cursor rests on `TILE`.
    fn app_with_cursor() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, SimulationPlugin { seed: 1 }))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                50,
            )))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .insert_resource(HoveredTile(Some(TILE)))
            .insert_resource(BuildMode {
                selected: Some(BuildingKind::Belt),
                direction: Direction::East,
            })
            .add_systems(Update, (rotate, place_and_remove).chain());
        app
    }

    fn hold_button(app: &mut App, button: MouseButton) {
        let mut buttons = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
        buttons.reset_all();
        buttons.press(button);
        for _ in 0..3 {
            app.update();
        }
    }

    fn direction_on_tile(app: &App) -> Option<Direction> {
        let simulation = app.world().resource::<ActiveSimulation>().get();
        simulation.buildings().at(TILE).map(|b| b.direction)
    }

    #[test]
    fn mouse_buttons_build_and_remove() {
        let mut app = app_with_cursor();
        hold_button(&mut app, MouseButton::Left);
        assert_eq!(direction_on_tile(&app), Some(Direction::East));
        hold_button(&mut app, MouseButton::Right);
        assert_eq!(direction_on_tile(&app), None);
    }

    #[test]
    fn r_turns_the_hovered_building_when_nothing_is_selected() {
        let mut app = app_with_cursor();
        hold_button(&mut app, MouseButton::Left);
        app.world_mut().resource_mut::<BuildMode>().cancel();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.press(KeyCode::KeyR);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .clear();
        app.update();
        assert_eq!(direction_on_tile(&app), Some(Direction::South));
    }

    #[test]
    fn buildings_are_centered_on_the_cursor() {
        let tile = TilePos::new(5, -5);
        assert_eq!(origin_below_cursor(BuildingKind::Belt, tile), tile);
        assert_eq!(
            origin_below_cursor(BuildingKind::Assembler, tile),
            TilePos::new(4, -6)
        );
    }
}
