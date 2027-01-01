mod build_menu;
mod building_panel;
mod content_loader;
mod inventory_view;
mod item_view;
mod placeholder_art;
mod simulation;
mod ui;
mod world_view;

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bandwurm_sim::{Content, Simulation};
use bevy::app::AppExit;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode, WindowResolution};
use build_menu::{BuildMenuPlugin, BuildMode};
use building_panel::BuildingPanelPlugin;
use inventory_view::InventoryViewPlugin;
use item_view::ItemViewPlugin;
use simulation::{ActiveSimulation, SimulationPlugin};
use ui::UiPlugin;
use world_view::WorldViewPlugin;

const WINDOW_TITLE: &str = "BandWurm";
const WINDOW_WIDTH: u32 = 1280;
const WINDOW_HEIGHT: u32 = 720;
const CONTROLS_HINT: &str =
    "WASD / Pfeiltasten: Bewegen | Mausrad: Zoom | F11: Vollbild | ESC: Beenden
1-6: Gebäude wählen | Linksklick: Bauen, ablegen, öffnen | R: Drehen
Rechtsklick: Abreißen, Erz abbauen | F: Fertiges nehmen";

fn main() {
    let mut app = App::new();
    app.insert_resource(ClearColor(Color::srgb_u8(26, 27, 38)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: WINDOW_TITLE.into(),
                resolution: WindowResolution::new(WINDOW_WIDTH, WINDOW_HEIGHT),
                mode: WindowMode::Windowed,
                resizable: true,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(replace_default_font)
        .init_resource::<BuildMode>()
        .add_systems(Update, handle_window_controls);
    match content_loader::load_content() {
        Ok(content) => add_game(&mut app, content),
        Err(message) => show_error(&mut app, message),
    }
    app.run();
}

fn add_game(app: &mut App, content: Content) {
    app.add_plugins((
        SimulationPlugin(Simulation::new(choose_seed(), Arc::new(content))),
        WorldViewPlugin,
        ItemViewPlugin,
        UiPlugin,
        BuildMenuPlugin,
        BuildingPanelPlugin,
        InventoryViewPlugin,
    ))
    .add_systems(Startup, spawn_help);
}

/// Shows only a message, because the game cannot start.
fn show_error(app: &mut App, message: String) {
    error!("{message}");
    app.add_systems(Startup, move |mut commands: Commands| {
        commands.spawn(Camera2d);
        commands.spawn((
            Node {
                margin: UiRect::all(Val::Auto),
                max_width: Val::Percent(80.0),
                ..default()
            },
            children![ui::label(
                format!("BandWurm kann nicht starten.\n\n{message}\n\nESC: Beenden"),
                18.0
            )],
        ));
    });
}

/// Bevy's built-in font has no umlauts, so all text uses a complete one instead.
fn replace_default_font(app: &mut App) {
    let font = Font::from_bytes(include_bytes!("../assets/fonts/FiraSans-Regular.ttf").to_vec());
    let mut fonts = app.world_mut().resource_mut::<Assets<Font>>();
    if let Err(error) = fonts.insert(AssetId::default(), font) {
        error!("could not replace the default font: {error}");
    }
}

/// Uses the seed from the command line, or a new one for every start.
fn choose_seed() -> u64 {
    std::env::args()
        .nth(1)
        .and_then(|argument| argument.parse().ok())
        .unwrap_or_else(|| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_secs())
        })
}

fn spawn_help(mut commands: Commands, active: Res<ActiveSimulation>) {
    let seed = active.get().map().seed();
    commands.spawn((
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(20.0),
            top: Val::Px(16.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            ..default()
        },
        children![
            (
                Text::new("BandWurm"),
                TextFont {
                    font_size: FontSize::Px(24.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ),
            (
                Text::new(format!("{CONTROLS_HINT}\nKarte: {seed}")),
                TextFont {
                    font_size: FontSize::Px(16.0),
                    ..default()
                },
                TextColor(Color::srgb_u8(192, 202, 245)),
            ),
        ],
    ));
}

fn handle_window_controls(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    mut window_query: Query<&mut Window, With<PrimaryWindow>>,
    mut build_mode: ResMut<BuildMode>,
    mut exit_writer: MessageWriter<AppExit>,
) {
    // ESC first puts the selected building away and quits only without one.
    if keyboard_input.just_pressed(KeyCode::Escape) && !build_mode.cancel() {
        exit_writer.write(AppExit::Success);
    }

    if keyboard_input.just_pressed(KeyCode::F11) {
        if let Ok(mut window) = window_query.single_mut() {
            window.mode = if window.mode == WindowMode::Windowed {
                WindowMode::BorderlessFullscreen(MonitorSelection::Current)
            } else {
                WindowMode::Windowed
            };
        }
    }
}
