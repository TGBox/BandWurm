//! Lets the player choose a tool and use it in the world.

use bandwurm_sim::{
    BuildingKind, Command, Direction, ItemId, PlacementError, Simulation, TilePos,
    POLE_SUPPLY_RADIUS,
};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::building_panel::{status_text, OpenBuilding};
use crate::content_loader::building_name;
use crate::simulation::{tile_at, tile_corner, ActiveSimulation, CommandQueue, TILE_SIZE};
use crate::ui::{button, label, set_text, Active, ButtonAction, ButtonPressed, PointerOverUi};
use crate::world_view::{building_extent, insert_building_art, Art};

const GHOST_LAYER: f32 = 20.0;
/// Keys for the first buildings. The others are chosen by mouse.
const SELECTION_KEYS: [KeyCode; 10] = [
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::Digit0,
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
                    select_tool,
                    rotate,
                    (use_tool, remove_and_mine, collect),
                    (
                        draw_ghost,
                        highlight_selection,
                        show_hint,
                        hide_locked_buildings,
                    ),
                )
                    .chain(),
            );
    }
}

/// What a click in the world does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Build(BuildingKind),
    /// Puts an item from the inventory on belts or into buildings.
    Item(ItemId),
}

/// The tool in the player's hand.
#[derive(Resource, Default)]
pub struct BuildMode {
    selected: Option<Tool>,
    direction: Direction,
}

impl BuildMode {
    /// Selects a tool, or puts it away if it is already selected.
    fn toggle(&mut self, tool: Tool) {
        self.selected = (self.selected != Some(tool)).then_some(tool);
    }

    fn building(&self) -> Option<BuildingKind> {
        match self.selected {
            Some(Tool::Build(kind)) => Some(kind),
            _ => None,
        }
    }

    /// Puts the selected tool away. Returns whether there was one.
    pub fn cancel(&mut self) -> bool {
        self.selected.take().is_some()
    }
}

/// The tile below the mouse cursor, unless the cursor is above the interface.
#[derive(Resource, Default)]
struct HoveredTile(Option<TilePos>);

/// The button that selects a building.
#[derive(Component)]
struct BuildingEntry(BuildingKind);

#[derive(Component)]
struct HintText;

#[derive(Component)]
struct Ghost;

/// Describes what prevents a building from being placed.
fn explain(error: PlacementError, kind: BuildingKind, simulation: &Simulation) -> String {
    match error {
        PlacementError::Unexplored => "Dieses Gebiet ist noch nicht erkundet.".into(),
        PlacementError::Occupied => "Hier steht schon ein Gebäude.".into(),
        PlacementError::NoOre => "Ein Bohrer braucht Erz unter sich.".into(),
        PlacementError::NotResearched => "Dieses Gebäude musst du erst erforschen.".into(),
        PlacementError::TooExpensive => {
            format!("Dir fehlt Material. Nötig: {}", cost_text(simulation, kind))
        }
    }
}

/// Whether there is anything to see or set inside a building.
fn has_panel(kind: BuildingKind) -> bool {
    !matches!(
        kind,
        BuildingKind::Belt | BuildingKind::Tunnel | BuildingKind::Splitter
    )
}

fn cost_text(simulation: &Simulation, kind: BuildingKind) -> String {
    let content = simulation.content();
    let costs = content.building_cost(kind).iter();
    let parts: Vec<_> = costs
        .map(|cost| format!("{} {}", cost.count, content.item(cost.item).name))
        .collect();
    parts.join(", ")
}

/// The bottom left tile of a building that is centered on the hovered tile.
fn origin_below_cursor(kind: BuildingKind, hovered: TilePos) -> TilePos {
    let shift = (kind.size() - 1) / 2;
    hovered.offset(-shift, -shift)
}

fn spawn_menu(mut commands: Commands) {
    commands
        .spawn((
            Pickable::IGNORE,
            Node {
                position_type: PositionType::Absolute,
                bottom: Val::Px(16.0),
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: Val::Px(8.0),
                ..default()
            },
        ))
        .with_children(|menu| {
            menu.spawn((HintText, Pickable::IGNORE, label("", 16.0)));
            menu.spawn((
                Pickable::IGNORE,
                Node {
                    flex_wrap: FlexWrap::Wrap,
                    justify_content: JustifyContent::Center,
                    column_gap: Val::Px(8.0),
                    row_gap: Val::Px(8.0),
                    ..default()
                },
            ))
            .with_children(|row| {
                for (index, kind) in BuildingKind::ALL.into_iter().enumerate() {
                    let text = match index {
                        0..9 => format!("{} {}", index + 1, building_name(kind)),
                        9 => format!("0 {}", building_name(kind)),
                        _ => building_name(kind).to_owned(),
                    };
                    row.spawn((
                        BuildingEntry(kind),
                        button(ButtonAction::SelectTool(Tool::Build(kind))),
                    ))
                    .with_child(label(text, 16.0));
                }
            });
        });
}

fn find_hovered_tile(
    window: Single<&Window, With<PrimaryWindow>>,
    camera: Single<(&Camera, &GlobalTransform), With<Camera2d>>,
    over_ui: Res<PointerOverUi>,
    mut hovered: ResMut<HoveredTile>,
) {
    let (camera, transform) = *camera;
    hovered.0 = window
        .cursor_position()
        .filter(|_| !over_ui.0)
        .and_then(|cursor| camera.viewport_to_world_2d(transform, cursor).ok())
        .map(tile_at);
}

fn select_tool(
    keys: Res<ButtonInput<KeyCode>>,
    mut buttons: MessageReader<ButtonPressed>,
    mut mode: ResMut<BuildMode>,
) {
    for (key, kind) in SELECTION_KEYS.into_iter().zip(BuildingKind::ALL) {
        if keys.just_pressed(key) {
            mode.toggle(Tool::Build(kind));
        }
    }
    for ButtonPressed(action) in buttons.read() {
        if let ButtonAction::SelectTool(tool) = *action {
            mode.toggle(tool);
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
    if mode.building().is_some() {
        mode.direction = mode.direction.clockwise();
    } else if let Some(tile) = hovered.0 {
        queue.push(Command::Rotate { tile });
    }
}

/// Takes finished items from the building or belt below the cursor.
fn collect(
    keys: Res<ButtonInput<KeyCode>>,
    hovered: Res<HoveredTile>,
    mut queue: ResMut<CommandQueue>,
) {
    if let Some(tile) = hovered.0.filter(|_| keys.pressed(KeyCode::KeyF)) {
        queue.push(Command::Collect { tile });
    }
}

/// Uses the selected tool with the left button, or opens a building without one.
fn use_tool(
    buttons: Res<ButtonInput<MouseButton>>,
    hovered: Res<HoveredTile>,
    mode: Res<BuildMode>,
    active: Res<ActiveSimulation>,
    mut open: ResMut<OpenBuilding>,
    mut queue: ResMut<CommandQueue>,
) {
    let Some(tile) = hovered.0.filter(|_| buttons.pressed(MouseButton::Left)) else {
        return;
    };
    let simulation = active.get();
    match mode.selected {
        Some(Tool::Build(kind)) => {
            let origin = origin_below_cursor(kind, tile);
            if simulation.check_placement(kind, origin).is_ok() {
                queue.push(Command::Build {
                    kind,
                    origin,
                    direction: mode.direction,
                });
            }
        }
        Some(Tool::Item(item)) => queue.push(Command::PlaceItem { tile, item }),
        None => {
            if buttons.just_pressed(MouseButton::Left) {
                let building = simulation.buildings().at(tile);
                open.0 = building
                    .filter(|building| has_panel(building.kind))
                    .map(|_| tile);
            }
        }
    }
}

/// Removes buildings or mines ore with the right button.
///
/// The button keeps its purpose until it is released, so that removing a building
/// does not go on with mining the ore below it.
fn remove_and_mine(
    buttons: Res<ButtonInput<MouseButton>>,
    hovered: Res<HoveredTile>,
    active: Res<ActiveSimulation>,
    mut queue: ResMut<CommandQueue>,
    mut removing: Local<bool>,
) {
    let Some(tile) = hovered.0.filter(|_| buttons.pressed(MouseButton::Right)) else {
        return;
    };
    let on_building = active.get().buildings().at(tile).is_some();
    if buttons.just_pressed(MouseButton::Right) {
        *removing = on_building;
    }
    match (*removing, on_building) {
        (true, true) => queue.push(Command::Remove { tile }),
        (false, false) => queue.push(Command::Mine { tile }),
        _ => {}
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
    mut gizmos: Gizmos,
) {
    for ghost in &ghosts {
        commands.entity(ghost).despawn();
    }
    let (Some(kind), Some(tile)) = (mode.building(), hovered.0) else {
        return;
    };
    let origin = origin_below_cursor(kind, tile);
    let color = if active.get().check_placement(kind, origin).is_ok() {
        Color::srgba(0.5, 1.0, 0.5, 0.6)
    } else {
        Color::srgba(1.0, 0.35, 0.35, 0.6)
    };
    let position = tile_corner(origin) + building_extent(kind) / 2.0;
    if kind == BuildingKind::Pole {
        // The area in which the pole supplies buildings.
        let size = Vec2::splat((2 * POLE_SUPPLY_RADIUS + 1) as f32 * TILE_SIZE);
        gizmos.rect_2d(position, size, color);
    }
    let mut ghost = commands.spawn((
        Ghost,
        Transform::from_translation(position.extend(GHOST_LAYER)),
    ));
    insert_building_art(&mut ghost, &art, kind, mode.direction, color);
}

/// Shows only buildings that the player can build.
fn hide_locked_buildings(
    active: Res<ActiveSimulation>,
    mut entries: Query<(&BuildingEntry, &mut Node)>,
) {
    let simulation = active.get();
    for (entry, mut node) in &mut entries {
        let is_unlocked = simulation
            .research()
            .is_building_unlocked(simulation.content(), entry.0);
        let display = if is_unlocked {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
}

fn highlight_selection(mode: Res<BuildMode>, mut buttons: Query<(&ButtonAction, &mut Active)>) {
    if !mode.is_changed() {
        return;
    }
    for (action, mut active) in &mut buttons {
        if let ButtonAction::SelectTool(tool) = *action {
            active.0 = mode.selected == Some(tool);
        }
    }
}

/// Shows the cost of the selected building or why it does not fit at the cursor.
/// Without a selection it describes the building below the cursor.
fn show_hint(
    mode: Res<BuildMode>,
    hovered: Res<HoveredTile>,
    active: Res<ActiveSimulation>,
    mut hint: Single<&mut Text, With<HintText>>,
) {
    let simulation = active.get();
    let describe_hovered = || {
        let tile = hovered.0?;
        let name = building_name(simulation.buildings().at(tile)?.kind);
        let status = simulation.status(tile).map(status_text);
        Some(status.map_or(name.into(), |status| format!("{name}: {status}")))
    };
    let text = mode.building().map_or_else(
        || describe_hovered().unwrap_or_default(),
        |kind| {
            let problem = hovered.0.and_then(|tile| {
                simulation
                    .check_placement(kind, origin_below_cursor(kind, tile))
                    .err()
            });
            match problem {
                Some(error) => explain(error, kind, simulation),
                None => format!("Kosten: {}", cost_text(simulation, kind)),
            }
        },
    );
    set_text(&mut hint, text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::simulation::SimulationPlugin;
    use bandwurm_sim::Content;
    use bevy::time::TimeUpdateStrategy;
    use std::sync::Arc;
    use std::time::Duration;

    const TILE: TilePos = TilePos::new(2, 3);

    /// An app without a window in which the cursor rests on `TILE`.
    fn app_with_cursor() -> App {
        let game = Simulation::new(1, Arc::new(Content::standard()));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, SimulationPlugin(game)))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                50,
            )))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<OpenBuilding>()
            .insert_resource(HoveredTile(Some(TILE)))
            .insert_resource(BuildMode {
                selected: Some(Tool::Build(BuildingKind::Belt)),
                direction: Direction::East,
            })
            .add_systems(Update, (rotate, use_tool, remove_and_mine).chain());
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
