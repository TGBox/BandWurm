//! Deterministic, engine-independent simulation of BandWurm.
//!
//! The world only changes through [`Simulation::step`]. All state uses integers
//! and ordered collections, so the same seed and commands always produce the
//! same world.

mod belt;
mod building;
mod grid;
mod item;
mod map;
mod player;

pub use belt::{BeltItem, Belts, Lane, BELT_SPEED, ITEM_SPACING};
pub use building::{Building, BuildingId, BuildingKind, Buildings, PlacementError};
pub use grid::{ChunkPos, Direction, TilePos, CHUNK_SIZE};
pub use item::{Inventory, Item};
pub use map::{Deposit, Map, Ore};
pub use player::{Player, PLAYER_HALF_SIZE, PLAYER_SPEED};

/// Simulation steps per second of game time.
pub const TICKS_PER_SECOND: u32 = 60;
/// Integer position units along one edge of a tile.
pub const UNITS_PER_TILE: i32 = 256;
/// Chunks generated in every direction around the player's chunk.
pub const EXPLORED_RADIUS: i32 = 3;
/// Number of every item that the player starts with.
const START_ITEMS: u32 = 500;

/// A player intent. Commands are the only way to influence the simulation.
///
/// Commands that are not possible, such as building on an occupied tile, are ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Walks for one tick. Only the sign of each axis matters.
    MovePlayer { x: i8, y: i8 },
    /// Builds with the bottom left corner of the footprint at `origin`.
    Build {
        kind: BuildingKind,
        origin: TilePos,
        direction: Direction,
    },
    /// Turns the building on the tile clockwise.
    Rotate { tile: TilePos },
    /// Removes the building on the tile. Items on it go to the player.
    Remove { tile: TilePos },
    /// Puts an item from the player's inventory on the belt on the tile.
    PlaceItem { tile: TilePos, item: Item },
}

/// The complete state of a running game.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Simulation {
    tick: u64,
    map: Map,
    buildings: Buildings,
    belts: Belts,
    player: Player,
    inventory: Inventory,
}

impl Simulation {
    /// Starts a new game on the map that belongs to the seed.
    pub fn new(seed: u64) -> Self {
        Self::with_inventory(seed, Inventory::with_each(START_ITEMS))
    }

    /// Starts a new game in which the player carries the given items.
    pub fn with_inventory(seed: u64, inventory: Inventory) -> Self {
        let player = Player::default();
        let mut map = Map::new(seed);
        map.generate_around(player.tile().chunk(), EXPLORED_RADIUS);
        Self {
            tick: 0,
            map,
            buildings: Buildings::default(),
            belts: Belts::default(),
            player,
            inventory,
        }
    }

    /// Applies the commands in order and advances the world by one tick.
    pub fn step(&mut self, commands: &[Command]) {
        for command in commands {
            self.apply(*command);
        }
        self.belts.advance();
        self.tick += 1;
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::MovePlayer { x, y } => {
                let previous_chunk = self.player.tile().chunk();
                self.player.walk(x, y);
                let chunk = self.player.tile().chunk();
                if chunk != previous_chunk {
                    self.map.generate_around(chunk, EXPLORED_RADIUS);
                }
            }
            Command::Build {
                kind,
                origin,
                direction,
            } => {
                if self.check_placement(kind, origin).is_ok() {
                    if kind == BuildingKind::Belt {
                        self.belts.set(origin, direction);
                    }
                    self.buildings.insert(Building {
                        kind,
                        origin,
                        direction,
                    });
                }
            }
            Command::Rotate { tile } => {
                if let Some(building) = self.buildings.rotate(tile) {
                    if building.kind == BuildingKind::Belt {
                        self.belts.set(tile, building.direction);
                    }
                }
            }
            Command::Remove { tile } => {
                if let Some(building) = self.buildings.remove(tile) {
                    if building.kind == BuildingKind::Belt {
                        for item in self.belts.remove(tile) {
                            self.inventory.add(item);
                        }
                    }
                }
            }
            Command::PlaceItem { tile, item } => {
                if self.inventory.count(item) > 0 && self.belts.place(tile, item) {
                    self.inventory.take(item);
                }
            }
        }
    }

    /// Checks whether a building fits with its bottom left corner at `origin`.
    pub fn check_placement(
        &self,
        kind: BuildingKind,
        origin: TilePos,
    ) -> Result<(), PlacementError> {
        self.buildings.check_placement(&self.map, kind, origin)
    }

    /// Number of completed ticks.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    pub fn map(&self) -> &Map {
        &self.map
    }

    pub fn buildings(&self) -> &Buildings {
        &self.buildings
    }

    pub fn belts(&self) -> &Belts {
        &self.belts
    }

    pub fn player(&self) -> &Player {
        &self.player
    }

    /// Items carried by the player.
    pub fn inventory(&self) -> &Inventory {
        &self.inventory
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHEST_TILE: TilePos = TilePos::new(2, 3);

    fn build(kind: BuildingKind, origin: TilePos) -> Command {
        Command::Build {
            kind,
            origin,
            direction: Direction::North,
        }
    }

    /// Finds a tile with or without ore near the start.
    fn find_tile(sim: &Simulation, has_ore: bool) -> TilePos {
        ChunkPos::default()
            .neighborhood(1)
            .flat_map(ChunkPos::tiles)
            .find(|tile| {
                BuildingKind::Drill
                    .footprint(*tile)
                    .all(|tile| sim.map().deposit(tile).is_some() == has_ore)
            })
            .expect("the start area has ore and free ground")
    }

    #[test]
    fn step_advances_exactly_one_tick() {
        let mut sim = Simulation::new(1);
        sim.step(&[]);
        assert_eq!(sim.tick(), 1);
        assert_eq!(*sim.player(), Player::default());
    }

    #[test]
    fn replaying_the_same_commands_gives_the_same_world() {
        let run = || {
            let mut sim = Simulation::new(42);
            for tick in 0..2_000_i32 {
                let spot = TilePos::new(tick * 7 % 41 - 20, tick * 11 % 37 - 18);
                let kind = BuildingKind::ALL[tick as usize % BuildingKind::ALL.len()];
                sim.step(&[
                    Command::MovePlayer {
                        x: 1,
                        y: (tick / 11 % 3) as i8 - 1,
                    },
                    build(kind, spot),
                    Command::Rotate {
                        tile: spot.offset(1, 0),
                    },
                    Command::Remove {
                        tile: spot.offset(-5, 2),
                    },
                ]);
            }
            sim
        };
        let first = run();
        assert_eq!(first, run());
        assert!(first.buildings().iter().count() > 0);
    }

    /// Small generator for random but repeatable test input.
    struct Dice(u64);

    impl Dice {
        fn roll(&mut self, sides: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            (self.0 >> 33) % sides
        }

        fn tile(&mut self) -> TilePos {
            TilePos::new(self.roll(6) as i32, self.roll(6) as i32)
        }
    }

    #[test]
    fn no_item_is_ever_lost_or_duplicated() {
        for seed in 0..20 {
            let mut dice = Dice(seed);
            let mut sim = Simulation::new(1);
            let mut most_on_belts = 0;
            for tick in 0..3_000 {
                let mut commands = vec![Command::PlaceItem {
                    tile: dice.tile(),
                    item: Item::ALL[dice.roll(3) as usize],
                }];
                let direction = [
                    Direction::North,
                    Direction::East,
                    Direction::South,
                    Direction::West,
                ][dice.roll(4) as usize];
                commands.push(match dice.roll(12) {
                    0..=3 => Command::Build {
                        kind: BuildingKind::Belt,
                        origin: dice.tile(),
                        direction,
                    },
                    4 => Command::Rotate { tile: dice.tile() },
                    5 => Command::Remove { tile: dice.tile() },
                    _ => Command::MovePlayer { x: 0, y: 0 },
                });
                sim.step(&commands);

                let mut counts = [0; Item::ALL.len()];
                for belt_item in sim.belts().items() {
                    assert!(sim.buildings().at(belt_item.tile).is_some());
                    counts[belt_item.item as usize] += 1;
                }
                most_on_belts = most_on_belts.max(counts.iter().sum());
                for item in Item::ALL {
                    let total = sim.inventory().count(item) + counts[item as usize];
                    assert_eq!(total, START_ITEMS, "seed {seed}, tick {tick}, {item:?}");
                }
            }
            assert!(
                most_on_belts > 50,
                "seed {seed}: only {most_on_belts} items"
            );
        }
    }

    #[test]
    fn an_empty_inventory_places_nothing() {
        let mut sim = Simulation::with_inventory(1, Inventory::default());
        sim.step(&[
            build(BuildingKind::Belt, CHEST_TILE),
            Command::PlaceItem {
                tile: CHEST_TILE,
                item: Item::Coal,
            },
        ]);
        assert_eq!(sim.belts().items().count(), 0);
    }

    #[test]
    fn walking_explores_new_chunks() {
        let mut sim = Simulation::new(1);
        let far = ChunkPos {
            x: EXPLORED_RADIUS + 1,
            y: 0,
        };
        assert!(!sim.map().is_generated(far));
        while sim.player().tile().chunk().x < 1 {
            sim.step(&[Command::MovePlayer { x: 1, y: 0 }]);
        }
        assert!(sim.map().is_generated(far));
    }

    #[test]
    fn a_building_covers_its_whole_footprint() {
        let mut sim = Simulation::new(1);
        sim.step(&[build(BuildingKind::Assembler, TilePos::new(-1, -1))]);
        for tile in BuildingKind::Assembler.footprint(TilePos::new(-1, -1)) {
            let building = sim.buildings().at(tile).expect("covered tile");
            assert_eq!(building.kind, BuildingKind::Assembler);
        }
        assert!(sim.buildings().at(TilePos::new(2, 0)).is_none());
    }

    #[test]
    fn overlapping_buildings_are_rejected() {
        let mut sim = Simulation::new(1);
        sim.step(&[
            build(BuildingKind::Chest, CHEST_TILE),
            build(BuildingKind::Assembler, CHEST_TILE.offset(-2, -2)),
        ]);
        assert_eq!(sim.buildings().iter().count(), 1);
        assert_eq!(
            sim.check_placement(BuildingKind::Belt, CHEST_TILE),
            Err(PlacementError::Occupied)
        );
    }

    #[test]
    fn unexplored_ground_is_rejected() {
        let mut sim = Simulation::new(1);
        let edge = TilePos::new((EXPLORED_RADIUS + 1) * CHUNK_SIZE - 1, 0);
        assert_eq!(
            sim.check_placement(BuildingKind::Assembler, edge),
            Err(PlacementError::Unexplored)
        );
        sim.step(&[build(BuildingKind::Assembler, edge)]);
        assert_eq!(sim.buildings().iter().count(), 0);
    }

    #[test]
    fn drills_need_ore() {
        let sim = Simulation::new(1);
        assert_eq!(
            sim.check_placement(BuildingKind::Drill, find_tile(&sim, false)),
            Err(PlacementError::NoOre)
        );
        assert_eq!(
            sim.check_placement(BuildingKind::Drill, find_tile(&sim, true)),
            Ok(())
        );
    }

    #[test]
    fn rotating_turns_only_buildings_with_a_direction() {
        let mut sim = Simulation::new(1);
        let belt_tile = CHEST_TILE.offset(1, 0);
        sim.step(&[
            build(BuildingKind::Chest, CHEST_TILE),
            build(BuildingKind::Belt, belt_tile),
            Command::Rotate { tile: CHEST_TILE },
            Command::Rotate { tile: belt_tile },
        ]);
        let direction = |tile| sim.buildings().at(tile).map(|building| building.direction);
        assert_eq!(direction(CHEST_TILE), Some(Direction::North));
        assert_eq!(direction(belt_tile), Some(Direction::East));
    }

    #[test]
    fn removing_frees_every_tile() {
        let mut sim = Simulation::new(1);
        let origin = TilePos::new(-1, -1);
        sim.step(&[
            build(BuildingKind::Assembler, origin),
            Command::Remove {
                tile: origin.offset(2, 2),
            },
        ]);
        assert_eq!(sim.buildings().iter().count(), 0);
        assert_eq!(sim.check_placement(BuildingKind::Assembler, origin), Ok(()));
    }
}
