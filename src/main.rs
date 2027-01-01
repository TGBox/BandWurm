mod simulation;

use bandwurm_sim::{WORLD_HALF_HEIGHT, WORLD_HALF_WIDTH};
use bevy::app::AppExit;
use bevy::camera::ScalingMode;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode, WindowResolution};
use simulation::{units_to_pixels, SimulationPlugin};

const WINDOW_TITLE: &str = "BandWurm";
const WINDOW_WIDTH: u32 = 1280;
const WINDOW_HEIGHT: u32 = 720;
const CONTROLS_HINT: &str = "WASD / Pfeiltasten: Bewegen | F11: Vollbild | ESC: Beenden";

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb_u8(26, 27, 38)))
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
        .add_plugins(SimulationPlugin)
        .add_systems(Startup, setup_scene)
        .add_systems(Update, handle_window_controls)
        .run();
}

fn setup_scene(mut commands: Commands) {
    // Keeps the whole world visible at every window size.
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMin {
                min_width: units_to_pixels(WORLD_HALF_WIDTH * 2),
                min_height: units_to_pixels(WORLD_HALF_HEIGHT * 2),
            },
            ..OrthographicProjection::default_2d()
        }),
    ));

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
                Text::new("Willkommen bei BandWurm!"),
                TextFont {
                    font_size: FontSize::Px(24.0),
                    ..default()
                },
                TextColor(Color::WHITE),
            ),
            (
                Text::new(CONTROLS_HINT),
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
    mut exit_writer: MessageWriter<AppExit>,
) {
    if keyboard_input.just_pressed(KeyCode::Escape) {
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
