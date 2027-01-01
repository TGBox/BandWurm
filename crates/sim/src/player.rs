use serde::{Deserialize, Serialize};

use crate::{TilePos, TICKS_PER_SECOND, UNITS_PER_TILE};

/// Half the edge length of the player's square body in units.
pub const PLAYER_HALF_SIZE: i32 = UNITS_PER_TILE * 3 / 8;
/// Walking speed in units per tick.
pub const PLAYER_SPEED: i32 = 2_400 / TICKS_PER_SECOND as i32;
/// Speed per axis when walking diagonally: `PLAYER_SPEED / sqrt(2)`, rounded down.
const DIAGONAL_SPEED: i32 = PLAYER_SPEED * 7_071 / 10_000;
/// Farthest distance from the start per axis, far below the limits of `i32`.
pub const WORLD_LIMIT: i32 = 1_000_000 * UNITS_PER_TILE;

/// The player character, positioned by its center in world units.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Player {
    x: i32,
    y: i32,
}

impl Player {
    pub fn x(&self) -> i32 {
        self.x
    }

    pub fn y(&self) -> i32 {
        self.y
    }

    pub fn tile(&self) -> TilePos {
        TilePos::from_units(self.x, self.y)
    }

    /// Walks one tick in the given direction and stays inside the world.
    pub(crate) fn walk(&mut self, x: i8, y: i8) {
        let speed = if x != 0 && y != 0 {
            DIAGONAL_SPEED
        } else {
            PLAYER_SPEED
        };
        let step = |position: i32, direction: i8| {
            (position + i32::from(direction.signum()) * speed).clamp(-WORLD_LIMIT, WORLD_LIMIT)
        };
        self.x = step(self.x, x);
        self.y = step(self.y, y);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_straight_at_full_speed() {
        let mut player = Player::default();
        player.walk(1, 0);
        assert_eq!((player.x(), player.y()), (PLAYER_SPEED, 0));
        player.walk(0, -1);
        assert_eq!((player.x(), player.y()), (PLAYER_SPEED, -PLAYER_SPEED));
    }

    #[test]
    fn diagonal_walking_is_not_faster() {
        let mut player = Player::default();
        player.walk(1, 1);
        let distance_squared = player.x().pow(2) + player.y().pow(2);
        assert!(distance_squared <= PLAYER_SPEED.pow(2));
        assert!(distance_squared > (PLAYER_SPEED - 2).pow(2));
    }

    #[test]
    fn direction_strength_is_ignored() {
        let mut player = Player::default();
        player.walk(i8::MAX, 0);
        assert_eq!(player.x(), PLAYER_SPEED);
    }

    #[test]
    fn stops_at_the_world_edge() {
        let mut player = Player {
            x: WORLD_LIMIT - 1,
            y: 0,
        };
        player.walk(1, 0);
        player.walk(1, 0);
        assert_eq!(player.x(), WORLD_LIMIT);
    }
}
