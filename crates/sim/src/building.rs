use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Direction, Map, TilePos};

/// Everything the player can build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
pub enum BuildingKind {
    Belt,
    Inserter,
    Drill,
    Furnace,
    Assembler,
    Chest,
    Pole,
    Generator,
    Lab,
    Splitter,
    Tunnel,
}

impl BuildingKind {
    pub const ALL: [Self; 11] = [
        Self::Belt,
        Self::Inserter,
        Self::Drill,
        Self::Furnace,
        Self::Assembler,
        Self::Chest,
        Self::Pole,
        Self::Generator,
        Self::Lab,
        Self::Splitter,
        Self::Tunnel,
    ];

    /// Edge length of the square footprint in tiles.
    pub fn size(self) -> i32 {
        match self {
            Self::Belt
            | Self::Inserter
            | Self::Chest
            | Self::Pole
            | Self::Splitter
            | Self::Tunnel => 1,
            Self::Drill | Self::Furnace | Self::Generator => 2,
            Self::Assembler | Self::Lab => 3,
        }
    }

    /// Whether the building faces a direction and can be rotated.
    pub fn has_direction(self) -> bool {
        matches!(
            self,
            Self::Belt | Self::Inserter | Self::Drill | Self::Splitter | Self::Tunnel
        )
    }

    /// Whether items can be put on and taken from the building like a belt.
    pub fn is_belt(self) -> bool {
        matches!(self, Self::Belt | Self::Tunnel)
    }

    /// Whether the building is part of the belt network.
    pub(crate) fn moves_items(self) -> bool {
        self.is_belt() || self == Self::Splitter
    }

    /// Whether the building turns items into others by recipe.
    pub fn uses_recipes(self) -> bool {
        matches!(self, Self::Furnace | Self::Assembler)
    }

    /// All tiles covered when the bottom left corner is at `origin`.
    pub fn footprint(self, origin: TilePos) -> impl Iterator<Item = TilePos> {
        let size = self.size();
        (0..size).flat_map(move |y| (0..size).map(move |x| origin.offset(x, y)))
    }
}

/// Identifies a building for its whole lifetime. Ids are never reused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct BuildingId(u32);

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Building {
    pub kind: BuildingKind,
    /// The bottom left tile of the footprint.
    pub origin: TilePos,
    pub direction: Direction,
}

impl Building {
    /// The tile that receives items from the building, if it faces a direction.
    pub fn output_tile(&self) -> Option<TilePos> {
        let last = self.kind.size() - 1;
        let exit = match self.direction {
            Direction::North => self.origin.offset(0, last),
            Direction::East => self.origin.offset(last, last),
            Direction::South => self.origin.offset(last, 0),
            Direction::West => self.origin,
        };
        self.kind
            .has_direction()
            .then(|| exit.neighbor(self.direction))
    }
}

/// Why a building cannot be placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PlacementError {
    #[error("the area has not been explored yet")]
    Unexplored,
    #[error("another building is in the way")]
    Occupied,
    #[error("a drill needs ore below it")]
    NoOre,
    #[error("the player does not carry the required items")]
    TooExpensive,
    #[error("the building has not been researched yet")]
    NotResearched,
}

/// All buildings in the world, ordered by age.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Buildings {
    by_id: BTreeMap<BuildingId, Building>,
    /// Follows from `by_id`, so saves leave it out.
    #[serde(skip)]
    by_tile: BTreeMap<TilePos, BuildingId>,
    next_id: u32,
    revision: u64,
}

impl Buildings {
    pub fn iter(&self) -> impl Iterator<Item = (BuildingId, &Building)> {
        self.by_id.iter().map(|(&id, building)| (id, building))
    }

    /// Number of buildings in the world.
    pub fn count(&self) -> usize {
        self.by_id.len()
    }

    pub fn get(&self, id: BuildingId) -> Option<&Building> {
        self.by_id.get(&id)
    }

    /// The building that covers a tile.
    pub fn at(&self, tile: TilePos) -> Option<&Building> {
        self.with_id_at(tile).map(|(_, building)| building)
    }

    /// The building that covers a tile, together with its id.
    pub fn with_id_at(&self, tile: TilePos) -> Option<(BuildingId, &Building)> {
        let id = *self.by_tile.get(&tile)?;
        Some((id, self.by_id.get(&id)?))
    }

    /// Changes whenever a building is added, rotated or removed.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Fills in the data that saves leave out.
    pub(crate) fn restore_index(&mut self) {
        self.by_tile = self
            .by_id
            .iter()
            .flat_map(|(&id, building)| {
                let tiles = building.kind.footprint(building.origin);
                tiles.map(move |tile| (tile, id))
            })
            .collect();
    }

    pub(crate) fn check_placement(
        &self,
        map: &Map,
        kind: BuildingKind,
        origin: TilePos,
    ) -> Result<(), PlacementError> {
        if kind
            .footprint(origin)
            .any(|tile| !map.is_generated(tile.chunk()))
        {
            return Err(PlacementError::Unexplored);
        }
        if kind
            .footprint(origin)
            .any(|tile| self.by_tile.contains_key(&tile))
        {
            return Err(PlacementError::Occupied);
        }
        if kind == BuildingKind::Drill
            && !kind
                .footprint(origin)
                .any(|tile| map.deposit(tile).is_some())
        {
            return Err(PlacementError::NoOre);
        }
        Ok(())
    }

    /// Adds a building. The caller has checked the placement.
    pub(crate) fn insert(&mut self, building: Building) -> BuildingId {
        let id = BuildingId(self.next_id);
        self.next_id += 1;
        for tile in building.kind.footprint(building.origin) {
            self.by_tile.insert(tile, id);
        }
        self.by_id.insert(id, building);
        self.revision += 1;
        id
    }

    /// Turns the building on the tile clockwise and returns it, if it can turn.
    pub(crate) fn rotate(&mut self, tile: TilePos) -> Option<&Building> {
        let building = self.by_id.get_mut(self.by_tile.get(&tile)?)?;
        if !building.kind.has_direction() {
            return None;
        }
        building.direction = building.direction.clockwise();
        self.revision += 1;
        Some(building)
    }

    /// Removes the building on the tile and returns it, if there is one.
    pub(crate) fn remove(&mut self, tile: TilePos) -> Option<(BuildingId, Building)> {
        let id = *self.by_tile.get(&tile)?;
        let building = self.by_id.remove(&id)?;
        for tile in building.kind.footprint(building.origin) {
            self.by_tile.remove(&tile);
        }
        self.revision += 1;
        Some((id, building))
    }
}
