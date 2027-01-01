use serde::{Deserialize, Serialize};

use crate::UNITS_PER_TILE;

/// Tiles along one edge of a chunk.
pub const CHUNK_SIZE: i32 = 32;

/// Position of a tile. The tile covers the area from `x`/`y` up to the next tile.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct TilePos {
    pub x: i32,
    pub y: i32,
}

impl TilePos {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Returns the tile that contains a position given in world units.
    pub fn from_units(x: i32, y: i32) -> Self {
        Self::new(x.div_euclid(UNITS_PER_TILE), y.div_euclid(UNITS_PER_TILE))
    }

    pub fn offset(self, x: i32, y: i32) -> Self {
        Self::new(self.x + x, self.y + y)
    }

    /// The adjacent tile in the given direction.
    pub fn neighbor(self, direction: Direction) -> Self {
        match direction {
            Direction::North => self.offset(0, 1),
            Direction::East => self.offset(1, 0),
            Direction::South => self.offset(0, -1),
            Direction::West => self.offset(-1, 0),
        }
    }

    pub fn chunk(self) -> ChunkPos {
        ChunkPos {
            x: self.x.div_euclid(CHUNK_SIZE),
            y: self.y.div_euclid(CHUNK_SIZE),
        }
    }

    /// Row-major index of this tile inside its chunk.
    pub(crate) fn index_in_chunk(self) -> usize {
        (self.y.rem_euclid(CHUNK_SIZE) * CHUNK_SIZE + self.x.rem_euclid(CHUNK_SIZE)) as usize
    }
}

/// Position of a chunk, counted in chunks.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub struct ChunkPos {
    pub x: i32,
    pub y: i32,
}

impl ChunkPos {
    /// The bottom left tile of the chunk.
    pub fn origin(self) -> TilePos {
        TilePos::new(self.x * CHUNK_SIZE, self.y * CHUNK_SIZE)
    }

    /// All tiles of the chunk in row-major order, starting at the bottom left.
    pub fn tiles(self) -> impl Iterator<Item = TilePos> {
        let origin = self.origin();
        (0..CHUNK_SIZE).flat_map(move |y| (0..CHUNK_SIZE).map(move |x| origin.offset(x, y)))
    }

    /// All chunks in the square with the given radius around this chunk.
    pub fn neighborhood(self, radius: i32) -> impl Iterator<Item = ChunkPos> {
        (-radius..=radius).flat_map(move |y| {
            (-radius..=radius).map(move |x| ChunkPos {
                x: self.x + x,
                y: self.y + y,
            })
        })
    }
}

/// One of the four directions a building can face.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
pub enum Direction {
    #[default]
    North,
    East,
    South,
    West,
}

impl Direction {
    pub fn clockwise(self) -> Self {
        match self {
            Self::North => Self::East,
            Self::East => Self::South,
            Self::South => Self::West,
            Self::West => Self::North,
        }
    }

    pub fn opposite(self) -> Self {
        self.clockwise().clockwise()
    }

    pub fn counterclockwise(self) -> Self {
        self.opposite().clockwise()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_positions_belong_to_the_tile_and_chunk_below() {
        assert_eq!(TilePos::from_units(-1, 0), TilePos::new(-1, 0));
        assert_eq!(TilePos::new(-1, -32).chunk(), ChunkPos { x: -1, y: -1 });
        assert_eq!(TilePos::new(-1, -33).chunk(), ChunkPos { x: -1, y: -2 });
    }

    #[test]
    fn chunk_tiles_match_their_index() {
        let chunk = ChunkPos { x: -2, y: 3 };
        for (index, tile) in chunk.tiles().enumerate() {
            assert_eq!(tile.chunk(), chunk);
            assert_eq!(tile.index_in_chunk(), index);
        }
        assert_eq!(chunk.tiles().count(), (CHUNK_SIZE * CHUNK_SIZE) as usize);
    }

    #[test]
    fn four_turns_return_to_the_start() {
        let start = Direction::East;
        let turned = start.clockwise().clockwise().clockwise().clockwise();
        assert_eq!(turned, start);
    }
}
