//! Deterministic, engine-independent simulation of BandWurm.
//!
//! The world only changes through [`Simulation::step`]. All state uses integers,
//! so the same commands always produce the same world.

mod player;

pub use player::{Player, PLAYER_HALF_SIZE, PLAYER_SPEED};

/// Simulation steps per second of game time.
pub const TICKS_PER_SECOND: u32 = 60;
/// Integer position units along one edge of a tile.
pub const UNITS_PER_TILE: i32 = 256;
/// Half the world width in units. Placeholder until the chunk map exists.
pub const WORLD_HALF_WIDTH: i32 = 20 * UNITS_PER_TILE;
/// Half the world height in units. Placeholder until the chunk map exists.
pub const WORLD_HALF_HEIGHT: i32 = 11 * UNITS_PER_TILE;

/// A player intent. Commands are the only way to influence the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Walks for one tick. Only the sign of each axis matters.
    MovePlayer { x: i8, y: i8 },
}

/// The complete state of a running game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Simulation {
    tick: u64,
    player: Player,
}

impl Simulation {
    /// Applies the commands in order and advances the world by one tick.
    pub fn step(&mut self, commands: &[Command]) {
        for command in commands {
            match *command {
                Command::MovePlayer { x, y } => self.player.walk(x, y),
            }
        }
        self.tick += 1;
    }

    /// Number of completed ticks.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn player(&self) -> &Player {
        &self.player
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_advances_exactly_one_tick() {
        let mut sim = Simulation::default();
        sim.step(&[]);
        assert_eq!(sim.tick(), 1);
        assert_eq!(*sim.player(), Player::default());
    }

    #[test]
    fn replaying_the_same_commands_gives_the_same_world() {
        let run = || {
            let mut sim = Simulation::default();
            for tick in 0..1_000_u32 {
                let x = (tick / 7 % 3) as i8 - 1;
                let y = (tick / 11 % 3) as i8 - 1;
                sim.step(&[Command::MovePlayer { x, y }]);
            }
            sim
        };
        let first = run();
        assert_eq!(first, run());
        assert_ne!(*first.player(), Player::default());
    }
}
