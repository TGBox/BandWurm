//! Runs the simulation at a fixed rate and connects it to Bevy.

use bandwurm_sim::{Command, Simulation, TilePos, TICKS_PER_SECOND, UNITS_PER_TILE};
use bevy::prelude::*;
use std::time::{SystemTime, UNIX_EPOCH};

/// Edge length of a tile in world pixels.
pub const TILE_SIZE: f32 = 32.0;

/// The running game. Everything outside this module only reads it.
#[derive(Resource)]
pub struct ActiveSimulation {
    current: Simulation,
    /// Player position before the latest tick, used to smooth rendering.
    previous_player: Vec2,
    /// Increases whenever another game is loaded or started.
    generation: u32,
}

impl ActiveSimulation {
    /// Switches to another game.
    pub fn replace(&mut self, simulation: Simulation) {
        self.previous_player = player_position(&simulation);
        self.current = simulation;
        self.generation += 1;
    }

    /// Changes whenever everything has to be drawn again.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    pub fn get(&self) -> &Simulation {
        &self.current
    }

    /// Player position between the last two ticks, in world pixels.
    pub fn smooth_player_position(&self, overstep: f32) -> Vec2 {
        self.previous_player
            .lerp(player_position(&self.current), overstep)
    }
}

/// Whether the game stands still.
#[derive(Resource, Default)]
pub struct Paused(pub bool);

/// A seed that differs for every new game.
pub fn new_seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Commands that wait for the next tick.
#[derive(Resource, Default)]
pub struct CommandQueue(Vec<Command>);

impl CommandQueue {
    pub fn push(&mut self, command: Command) {
        self.0.push(command);
    }
}

/// Runs the given game.
pub struct SimulationPlugin(pub Simulation);

impl Plugin for SimulationPlugin {
    fn build(&self, app: &mut App) {
        let current = self.0.clone();
        app.insert_resource(ActiveSimulation {
            previous_player: player_position(&current),
            current,
            generation: 0,
        })
        .init_resource::<Paused>()
        .init_resource::<CommandQueue>()
        .insert_resource(Time::<Fixed>::from_hz(f64::from(TICKS_PER_SECOND)))
        .add_systems(
            FixedUpdate,
            advance_simulation.run_if(|paused: Res<Paused>| !paused.0),
        );
    }
}

/// Converts simulation units to world pixels.
pub fn units_to_pixels(units: i32) -> f32 {
    units as f32 * TILE_SIZE / UNITS_PER_TILE as f32
}

/// The bottom left corner of a tile in world pixels.
pub fn tile_corner(tile: TilePos) -> Vec2 {
    Vec2::new(tile.x as f32, tile.y as f32) * TILE_SIZE
}

/// The tile below a position given in world pixels.
pub fn tile_at(position: Vec2) -> TilePos {
    let tile = (position / TILE_SIZE).floor();
    TilePos::new(tile.x as i32, tile.y as i32)
}

fn player_position(simulation: &Simulation) -> Vec2 {
    let player = simulation.player();
    Vec2::new(units_to_pixels(player.x()), units_to_pixels(player.y()))
}

fn advance_simulation(
    keys: Res<ButtonInput<KeyCode>>,
    mut queue: ResMut<CommandQueue>,
    mut active: ResMut<ActiveSimulation>,
) {
    let axis = |positive: [KeyCode; 2], negative: [KeyCode; 2]| {
        i8::from(keys.any_pressed(positive)) - i8::from(keys.any_pressed(negative))
    };
    queue.push(Command::MovePlayer {
        x: axis(
            [KeyCode::KeyD, KeyCode::ArrowRight],
            [KeyCode::KeyA, KeyCode::ArrowLeft],
        ),
        y: axis(
            [KeyCode::KeyW, KeyCode::ArrowUp],
            [KeyCode::KeyS, KeyCode::ArrowDown],
        ),
    });

    active.previous_player = player_position(&active.current);
    active.current.step(&queue.0);
    queue.0.clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use bandwurm_sim::{BuildingKind, Content, Direction};
    use bevy::time::TimeUpdateStrategy;
    use std::sync::Arc;
    use std::time::Duration;

    /// Runs two seconds of game time at the given frame length while D is held.
    fn run_two_seconds(frame: Duration) -> Simulation {
        let game = Simulation::new(1, Arc::new(Content::standard()));
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, SimulationPlugin(game)))
            .insert_resource(TimeUpdateStrategy::ManualDuration(frame))
            .init_resource::<ButtonInput<KeyCode>>();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyD);
        app.world_mut()
            .resource_mut::<CommandQueue>()
            .push(Command::Build {
                kind: BuildingKind::Chest,
                origin: TilePos::new(2, 2),
                direction: Direction::North,
            });

        // The first update only starts the clock.
        let frames = Duration::from_secs(2).as_millis() / frame.as_millis();
        for _ in 0..=frames {
            app.update();
        }
        app.world().resource::<ActiveSimulation>().current.clone()
    }

    #[test]
    fn simulation_does_not_depend_on_frame_rate() {
        let slow = run_two_seconds(Duration::from_millis(50));
        let fast = run_two_seconds(Duration::from_millis(8));
        assert!((119..=121).contains(&slow.tick()), "{}", slow.tick());
        assert_eq!(slow, fast);
        assert!(slow.player().x() > 0);
        assert_eq!(slow.buildings().iter().count(), 1);
    }

    #[test]
    fn positions_map_to_the_tile_below_them() {
        assert_eq!(tile_at(Vec2::new(0.0, 31.9)), TilePos::new(0, 0));
        assert_eq!(tile_at(Vec2::new(-0.1, 32.0)), TilePos::new(-1, 1));
        let tile = TilePos::new(-7, 5);
        assert_eq!(tile_at(tile_corner(tile) + TILE_SIZE / 2.0), tile);
    }
}
