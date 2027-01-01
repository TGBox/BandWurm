mod game;

use bevy::app::AppExit;
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode, WindowResolution};
use game::{GameState, CONTROLS_HINT, PLAYER_SIZE, WINDOW_HEIGHT, WINDOW_TITLE, WINDOW_WIDTH};

#[derive(Resource)]
struct AppGameState(GameState);

#[derive(Component)]
struct Player;

fn main() {
    App::new()
        .insert_resource(ClearColor(Color::srgb_u8(26, 27, 38)))
        .insert_resource(AppGameState(GameState::new(0.0, 0.0)))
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
        .add_systems(Startup, setup_scene)
        .add_systems(Update, (handle_window_controls, move_player_system))
        .run();
}

fn setup_scene(mut commands: Commands) {
    commands.spawn(Camera2d);

    commands.spawn((
        Player,
        Sprite::from_color(Color::srgb_u8(122, 162, 247), Vec2::splat(PLAYER_SIZE)),
        Transform::from_xyz(0.0, 0.0, 0.0),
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
    mut app_state: ResMut<AppGameState>,
    mut window_query: Query<&mut Window, With<PrimaryWindow>>,
    mut exit_writer: MessageWriter<AppExit>,
) {
    if keyboard_input.just_pressed(KeyCode::Escape) {
        exit_writer.write(AppExit::Success);
    }

    if keyboard_input.just_pressed(KeyCode::F11) {
        let fullscreen = app_state.0.toggle_fullscreen();
        if let Ok(mut window) = window_query.single_mut() {
            window.mode = if fullscreen {
                WindowMode::BorderlessFullscreen(MonitorSelection::Current)
            } else {
                WindowMode::Windowed
            };
        }
    }
}

fn move_player_system(
    keyboard_input: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut app_state: ResMut<AppGameState>,
    window_query: Query<&Window, With<PrimaryWindow>>,
    mut player_query: Query<&mut Transform, With<Player>>,
) {
    let mut dir_x = 0.0_f32;
    let mut dir_y = 0.0_f32;

    if keyboard_input.pressed(KeyCode::KeyA) || keyboard_input.pressed(KeyCode::ArrowLeft) {
        dir_x -= 1.0;
    }
    if keyboard_input.pressed(KeyCode::KeyD) || keyboard_input.pressed(KeyCode::ArrowRight) {
        dir_x += 1.0;
    }
    if keyboard_input.pressed(KeyCode::KeyW) || keyboard_input.pressed(KeyCode::ArrowUp) {
        dir_y += 1.0;
    }
    if keyboard_input.pressed(KeyCode::KeyS) || keyboard_input.pressed(KeyCode::ArrowDown) {
        dir_y -= 1.0;
    }

    let (half_w, half_h) = window_query
        .single()
        .map(|w| (w.width() / 2.0, w.height() / 2.0))
        .unwrap_or((WINDOW_WIDTH as f32 / 2.0, WINDOW_HEIGHT as f32 / 2.0));
    let half_player = PLAYER_SIZE / 2.0;
    let bound_x = (half_w - half_player).max(0.0);
    let bound_y = (half_h - half_player).max(0.0);

    app_state.0.move_player(
        dir_x,
        dir_y,
        time.delta_secs(),
        -bound_x,
        bound_x,
        -bound_y,
        bound_y,
    );

    if let Ok(mut transform) = player_query.single_mut() {
        transform.translation.x = app_state.0.player_x;
        transform.translation.y = app_state.0.player_y;
    }
}
