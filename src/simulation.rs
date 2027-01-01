//! Runs the simulation at a fixed rate and mirrors it into Bevy entities.

use bandwurm_sim::{Command, Simulation, PLAYER_HALF_SIZE, TICKS_PER_SECOND, UNITS_PER_TILE};
use bevy::prelude::*;

/// Edge length of a tile in world pixels.
pub const TILE_SIZE: f32 = 32.0;

/// The running game. Only `advance_simulation` may change it.
#[derive(Resource, Default)]
struct ActiveSimulation {
    current: Simulation,
    /// Player position before the latest tick, used to smooth rendering.
    previous_player: Vec2,
}

#[derive(Component)]
struct PlayerSprite;

pub struct SimulationPlugin;

impl Plugin for SimulationPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ActiveSimulation>()
            .insert_resource(Time::<Fixed>::from_hz(f64::from(TICKS_PER_SECOND)))
            .add_systems(Startup, spawn_player)
            .add_systems(FixedUpdate, advance_simulation)
            .add_systems(Update, draw_player);
    }
}

/// Converts simulation units to world pixels.
pub fn units_to_pixels(units: i32) -> f32 {
    units as f32 * TILE_SIZE / UNITS_PER_TILE as f32
}

fn player_position(simulation: &Simulation) -> Vec2 {
    let player = simulation.player();
    Vec2::new(units_to_pixels(player.x()), units_to_pixels(player.y()))
}

fn spawn_player(mut commands: Commands) {
    commands.spawn((
        PlayerSprite,
        Sprite::from_color(
            Color::srgb_u8(122, 162, 247),
            Vec2::splat(units_to_pixels(PLAYER_HALF_SIZE * 2)),
        ),
        Transform::default(),
    ));
}

fn advance_simulation(keys: Res<ButtonInput<KeyCode>>, mut active: ResMut<ActiveSimulation>) {
    let axis = |positive: [KeyCode; 2], negative: [KeyCode; 2]| {
        i8::from(keys.any_pressed(positive)) - i8::from(keys.any_pressed(negative))
    };
    let x = axis(
        [KeyCode::KeyD, KeyCode::ArrowRight],
        [KeyCode::KeyA, KeyCode::ArrowLeft],
    );
    let y = axis(
        [KeyCode::KeyW, KeyCode::ArrowUp],
        [KeyCode::KeyS, KeyCode::ArrowDown],
    );

    active.previous_player = player_position(&active.current);
    active.current.step(&[Command::MovePlayer { x, y }]);
}

fn draw_player(
    time: Res<Time<Fixed>>,
    active: Res<ActiveSimulation>,
    mut player: Single<&mut Transform, With<PlayerSprite>>,
) {
    let position = active
        .previous_player
        .lerp(player_position(&active.current), time.overstep_fraction());
    player.translation = position.extend(player.translation.z);
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    /// Runs two seconds of game time at the given frame length while D is held.
    fn run_two_seconds(frame: Duration) -> Simulation {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, SimulationPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
            .init_resource::<ButtonInput<KeyCode>>();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyD);

        // The first update only starts the clock.
        let frames = Duration::from_secs(2).as_millis() / frame.as_millis();
        for _ in 0..=frames {
            app.update();
        }
        app.world().resource::<ActiveSimulation>().current.clone()
    }

    #[test]
    fn simulation_speed_does_not_depend_on_frame_rate() {
        let slow = run_two_seconds(Duration::from_millis(50));
        let fast = run_two_seconds(Duration::from_millis(8));
        assert!((119..=121).contains(&slow.tick()), "{}", slow.tick());
        assert_eq!(slow, fast);
        assert!(slow.player().x() > 0);
    }
}
