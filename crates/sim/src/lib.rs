//! Deterministic, engine-independent simulation of BandWurm.
//!
//! The world only changes through [`Simulation::step`]. All state uses integers
//! and ordered collections, so the same seed and commands always produce the
//! same world.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

mod belt;
mod building;
mod content;
mod grid;
mod item;
mod map;
mod player;
mod production;
mod save;

pub use belt::{BeltItem, Belts, Lane, BELT_SPEED, ITEM_SPACING};
pub use building::{Building, BuildingId, BuildingKind, Buildings, PlacementError};
pub use content::{Content, ContentError, ItemDefinition, ItemShape, Recipe, RecipeId};
pub use grid::{ChunkPos, Direction, TilePos, CHUNK_SIZE};
pub use item::{Inventory, ItemId, ItemStack};
pub use map::{Deposit, Map, Ore};
pub use player::{Player, PLAYER_HALF_SIZE, PLAYER_SPEED};
use production::Surroundings;
pub use production::{Container, Crafter, Drill, Inserter, Production, Status, CHEST_CAPACITY};
pub use save::LoadError;

/// Simulation steps per second of game time.
pub const TICKS_PER_SECOND: u32 = 60;
/// Integer position units along one edge of a tile.
pub const UNITS_PER_TILE: i32 = 256;
/// Chunks generated in every direction around the player's chunk.
pub const EXPLORED_RADIUS: i32 = 3;
/// Ticks that the player needs to mine one piece of ore by hand.
pub const HAND_MINING_TICKS: u32 = 30;

/// A player intent. Commands are the only way to influence the simulation.
///
/// Commands that are not possible, such as building on an occupied tile, are ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Walks for one tick. Only the sign of each axis matters.
    MovePlayer { x: i8, y: i8 },
    /// Builds from items in the inventory, with the bottom left corner of the footprint at `origin`.
    Build {
        kind: BuildingKind,
        origin: TilePos,
        direction: Direction,
    },
    /// Turns the building on the tile clockwise.
    Rotate { tile: TilePos },
    /// Removes the building on the tile. Its cost and its items go to the player.
    Remove { tile: TilePos },
    /// Puts an item from the player's inventory on the belt or into the building on
    /// the tile.
    PlaceItem { tile: TilePos, item: ItemId },
    /// Moves finished and stored items from the belt or building to the player.
    Collect { tile: TilePos },
    /// Changes what the machine on the tile makes. Ingredients go to the player.
    SetRecipe {
        tile: TilePos,
        recipe: Option<RecipeId>,
    },
    /// Mines ore by hand for one tick.
    Mine { tile: TilePos },
}

/// The complete state of a running game.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Simulation {
    #[serde(skip)]
    content: Arc<Content>,
    tick: u64,
    map: Map,
    buildings: Buildings,
    belts: Belts,
    production: Production,
    player: Player,
    inventory: Inventory,
    /// Ticks spent on the current piece of ore when mining by hand.
    hand_mining: u32,
}

impl Simulation {
    /// Starts a new game on the map that belongs to the seed.
    pub fn new(seed: u64, content: Arc<Content>) -> Self {
        let inventory = content.start_items().clone();
        Self::with_inventory(seed, content, inventory)
    }

    /// Starts a new game in which the player carries the given items.
    pub fn with_inventory(seed: u64, content: Arc<Content>, inventory: Inventory) -> Self {
        let player = Player::default();
        let mut map = Map::new(seed);
        map.generate_around(player.tile().chunk(), EXPLORED_RADIUS);
        Self {
            content,
            tick: 0,
            map,
            buildings: Buildings::default(),
            belts: Belts::default(),
            production: Production::default(),
            player,
            inventory,
            hand_mining: 0,
        }
    }

    /// Applies the commands in order and advances the world by one tick.
    pub fn step(&mut self, commands: &[Command]) {
        let mut mined_tile = None;
        for command in commands {
            match *command {
                // Counted once per tick, however often it was requested.
                Command::Mine { tile } => mined_tile = Some(tile),
                command => self.apply(command),
            }
        }
        if let Some(tile) = mined_tile {
            self.mine_by_hand(tile);
        }
        self.belts.advance();
        self.production.advance(Surroundings {
            content: &self.content,
            buildings: &self.buildings,
            belts: &mut self.belts,
            map: &mut self.map,
        });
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
                    self.inventory.take_all(self.content.building_cost(kind));
                    if kind == BuildingKind::Belt {
                        self.belts.set(origin, direction);
                    }
                    let id = self.buildings.insert(Building {
                        kind,
                        origin,
                        direction,
                    });
                    self.production.add(id, kind);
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
                if let Some((id, building)) = self.buildings.remove(tile) {
                    let contents = self.production.remove(&self.content, id);
                    self.inventory.absorb(contents);
                    for stack in self.content.building_cost(building.kind) {
                        self.inventory.add(stack.item, stack.count);
                    }
                    if building.kind == BuildingKind::Belt {
                        for item in self.belts.remove(tile) {
                            self.inventory.add(item, 1);
                        }
                    }
                }
            }
            Command::PlaceItem { tile, item } => {
                if self.inventory.count(item) > 0 && self.hand_over(tile, item) {
                    self.inventory.take(item, 1);
                }
            }
            Command::Collect { tile } => {
                while let Some(item) = self.belts.take(tile, |_| true) {
                    self.inventory.add(item, 1);
                }
                if let Some((id, _)) = self.buildings.with_id_at(tile) {
                    self.inventory.absorb(self.production.collect(id));
                }
            }
            Command::SetRecipe { tile, recipe } => {
                if let Some((id, _)) = self.buildings.with_id_at(tile) {
                    let unused = self.production.set_recipe(&self.content, id, recipe);
                    self.inventory.absorb(unused);
                }
            }
            // Handled by `step`, which counts it once per tick.
            Command::Mine { .. } => {}
        }
    }

    /// Puts an item on a belt or into a building. Returns whether there was room.
    fn hand_over(&mut self, tile: TilePos, item: ItemId) -> bool {
        match self.buildings.with_id_at(tile) {
            Some((_, building)) if building.kind == BuildingKind::Belt => {
                self.belts.place(tile, item)
            }
            Some((id, _)) => self.production.put(&self.content, id, item),
            None => false,
        }
    }

    fn mine_by_hand(&mut self, tile: TilePos) {
        if self.map.deposit(tile).is_none() {
            return;
        }
        self.hand_mining += 1;
        if self.hand_mining >= HAND_MINING_TICKS {
            self.hand_mining = 0;
            if let Some(ore) = self.map.mine(tile) {
                self.inventory.add(self.content.ore_item(ore), 1);
            }
        }
    }

    /// What the building on a tile is doing, or `None` if it never works.
    pub fn status(&self, tile: TilePos) -> Option<Status> {
        let (id, building) = self.buildings.with_id_at(tile)?;
        self.production
            .status(&self.content, &self.map, id, building)
    }

    /// Checks whether a building fits with its bottom left corner at `origin`.
    pub fn check_placement(
        &self,
        kind: BuildingKind,
        origin: TilePos,
    ) -> Result<(), PlacementError> {
        self.buildings.check_placement(&self.map, kind, origin)?;
        if !self
            .inventory
            .contains_all(self.content.building_cost(kind))
        {
            return Err(PlacementError::TooExpensive);
        }
        Ok(())
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    /// The content for another game with the same rules.
    pub fn shared_content(&self) -> Arc<Content> {
        self.content.clone()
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

    pub fn production(&self) -> &Production {
        &self.production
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
    /// Number of every item that the player carries in most tests.
    const PLENTY: u32 = 100_000;

    fn rich_simulation(seed: u64) -> Simulation {
        let content = Arc::new(Content::standard());
        let inventory = content
            .items()
            .map(|(item, _)| ItemStack {
                item,
                count: PLENTY,
            })
            .collect();
        Simulation::with_inventory(seed, content, inventory)
    }

    fn item(sim: &Simulation, key: &str) -> ItemId {
        sim.content().item_by_key(key).expect("known item")
    }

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
        let mut sim = rich_simulation(1);
        sim.step(&[]);
        assert_eq!(sim.tick(), 1);
        assert_eq!(*sim.player(), Player::default());
    }

    #[test]
    fn replaying_the_same_commands_gives_the_same_world() {
        let run = || {
            let mut sim = rich_simulation(42);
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
            let mut sim = rich_simulation(1);
            let kinds = ["iron_ore", "copper_ore", "coal"].map(|key| item(&sim, key));
            let mut most_on_belts = 0;
            for tick in 0..3_000 {
                let mut commands = vec![Command::PlaceItem {
                    tile: dice.tile(),
                    item: kinds[dice.roll(3) as usize],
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

                let mut on_belts = Inventory::default();
                for belt_item in sim.belts().items() {
                    assert!(sim.buildings().at(belt_item.tile).is_some());
                    on_belts.add(belt_item.item, 1);
                }
                most_on_belts = most_on_belts.max(on_belts.total());
                for item in kinds {
                    let total = sim.inventory().count(item) + on_belts.count(item);
                    assert_eq!(total, PLENTY, "seed {seed}, tick {tick}, {item:?}");
                }
            }
            assert!(
                most_on_belts > 50,
                "seed {seed}: only {most_on_belts} items"
            );
        }
    }

    #[test]
    fn building_costs_items_and_removing_returns_them() {
        let mut sim = Simulation::new(1, Arc::new(Content::standard()));
        let before = sim.inventory().clone();
        sim.step(&[build(BuildingKind::Chest, CHEST_TILE)]);
        let plate = item(&sim, "iron_plate");
        assert!(sim.inventory().count(plate) < before.count(plate));
        sim.step(&[Command::Remove { tile: CHEST_TILE }]);
        assert_eq!(*sim.inventory(), before);
    }

    #[test]
    fn an_empty_inventory_builds_and_places_nothing() {
        let content = Arc::new(Content::standard());
        let mut sim = Simulation::with_inventory(1, content, Inventory::default());
        assert_eq!(
            sim.check_placement(BuildingKind::Belt, CHEST_TILE),
            Err(PlacementError::TooExpensive)
        );
        let coal = item(&sim, "coal");
        sim.step(&[
            build(BuildingKind::Belt, CHEST_TILE),
            Command::PlaceItem {
                tile: CHEST_TILE,
                item: coal,
            },
        ]);
        assert_eq!(sim.buildings().iter().count(), 0);
        assert_eq!(sim.belts().items().count(), 0);
    }

    #[test]
    fn walking_explores_new_chunks() {
        let mut sim = rich_simulation(1);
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
        let mut sim = rich_simulation(1);
        sim.step(&[build(BuildingKind::Assembler, TilePos::new(-1, -1))]);
        for tile in BuildingKind::Assembler.footprint(TilePos::new(-1, -1)) {
            let building = sim.buildings().at(tile).expect("covered tile");
            assert_eq!(building.kind, BuildingKind::Assembler);
        }
        assert!(sim.buildings().at(TilePos::new(2, 0)).is_none());
    }

    #[test]
    fn overlapping_buildings_are_rejected() {
        let mut sim = rich_simulation(1);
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
        let mut sim = rich_simulation(1);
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
        let sim = rich_simulation(1);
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
        let mut sim = rich_simulation(1);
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
        let mut sim = rich_simulation(1);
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

    fn place(kind: BuildingKind, x: i32, y: i32, direction: Direction) -> Command {
        Command::Build {
            kind,
            origin: TilePos::new(x, y),
            direction,
        }
    }

    fn run(sim: &mut Simulation, ticks: u32) {
        for _ in 0..ticks {
            sim.step(&[]);
        }
    }

    fn chest_items(sim: &Simulation, tile: TilePos) -> Inventory {
        let (id, _) = sim.buildings().with_id_at(tile).expect("a building");
        match sim.production().container(id) {
            Some(Container::Chest(items)) => items.clone(),
            other => panic!("expected a chest, found {other:?}"),
        }
    }

    fn recipe(sim: &Simulation, kind: BuildingKind, key: &str) -> Option<RecipeId> {
        sim.content()
            .recipes_for(kind)
            .find(|(_, recipe)| recipe.key == key)
            .map(|(id, _)| id)
    }

    /// Ore to plate to gear, with coal arriving on a belt of its own. Ends in a chest.
    fn gear_factory() -> (Simulation, TilePos) {
        use BuildingKind::{Assembler, Belt, Chest, Drill, Furnace, Inserter};
        use Direction::{East, North, South};
        // On this map iron lies to the south of the start and coal to the west.
        let mut sim = rich_simulation(1);
        let mut commands = vec![
            place(Drill, 0, -20, North),
            place(Drill, -18, 8, South),
            place(Furnace, 2, -3, North),
            place(Inserter, 1, -3, East),
            place(Inserter, 2, -1, South),
            place(Inserter, 4, -3, East),
            place(Assembler, 5, -4, North),
            place(Inserter, 8, -3, East),
            place(Chest, 9, -3, North),
        ];
        commands.extend((-18..=-2).map(|y| place(Belt, 0, y, North)));
        commands.extend((1..=7).map(|y| place(Belt, -17, y, South)));
        commands.extend((-17..=2).map(|x| place(Belt, x, 0, East)));
        commands.push(Command::SetRecipe {
            tile: TilePos::new(5, -4),
            recipe: recipe(&sim, Assembler, "gear"),
        });
        let expected = commands.len() - 1;
        sim.step(&commands);
        assert_eq!(sim.buildings().iter().count(), expected);
        (sim, TilePos::new(9, -3))
    }

    #[test]
    fn ore_becomes_gears_for_ten_minutes_without_help() {
        let (mut sim, chest) = gear_factory();
        let gear = item(&sim, "gear");
        let minute = 60 * TICKS_PER_SECOND;
        run(&mut sim, minute);
        let mut previous = 0;
        for minute_number in 2..=10 {
            run(&mut sim, minute);
            let gears = chest_items(&sim, chest).count(gear);
            assert!(
                gears >= previous + 10,
                "only {} gears in minute {minute_number}",
                gears - previous
            );
            previous = gears;
        }
        assert_eq!(chest_items(&sim, chest).total(), previous);
    }

    #[test]
    fn a_factory_runs_the_same_every_time() {
        let run_factory = || {
            let (mut sim, _) = gear_factory();
            run(&mut sim, 5_000);
            sim
        };
        assert_eq!(run_factory(), run_factory());
    }

    #[test]
    fn furnaces_need_fuel_and_choose_their_recipe() {
        let mut sim = rich_simulation(1);
        let tile = CHEST_TILE;
        let (ore, coal) = (item(&sim, "copper_ore"), item(&sim, "coal"));
        sim.step(&[
            build(BuildingKind::Furnace, tile),
            Command::PlaceItem { tile, item: ore },
        ]);
        run(&mut sim, 200);
        assert_eq!(sim.status(tile), Some(Status::NoFuel));
        sim.step(&[Command::PlaceItem { tile, item: coal }]);
        assert_eq!(sim.status(tile), Some(Status::Working));
        run(&mut sim, 200);
        let plate = item(&sim, "copper_plate");
        let before = sim.inventory().count(plate);
        sim.step(&[Command::Collect { tile }]);
        assert_eq!(sim.inventory().count(plate), before + 1);
        // An empty furnace accepts a different ore.
        let iron_ore = item(&sim, "iron_ore");
        let iron_before = sim.inventory().count(iron_ore);
        sim.step(&[Command::PlaceItem {
            tile,
            item: iron_ore,
        }]);
        assert_eq!(sim.inventory().count(iron_ore), iron_before - 1);
    }

    #[test]
    fn removing_a_machine_in_the_middle_of_a_run_returns_everything() {
        let mut sim = rich_simulation(1);
        let before = sim.inventory().clone();
        let tile = CHEST_TILE;
        let plate = item(&sim, "iron_plate");
        let gear = recipe(&sim, BuildingKind::Assembler, "gear");
        sim.step(&[
            build(BuildingKind::Assembler, tile),
            Command::SetRecipe { tile, recipe: gear },
            Command::PlaceItem { tile, item: plate },
            Command::PlaceItem { tile, item: plate },
            Command::PlaceItem { tile, item: plate },
        ]);
        run(&mut sim, 5);
        assert_eq!(sim.status(tile), Some(Status::Working));
        sim.step(&[Command::Remove { tile }]);
        assert_eq!(*sim.inventory(), before);
    }

    #[test]
    fn machines_reject_items_they_cannot_use() {
        let mut sim = rich_simulation(1);
        let before = sim.inventory().count(item(&sim, "coal"));
        let coal = item(&sim, "coal");
        let tile = CHEST_TILE;
        sim.step(&[
            build(BuildingKind::Assembler, tile),
            Command::SetRecipe {
                tile,
                recipe: recipe(&sim, BuildingKind::Assembler, "gear"),
            },
            Command::PlaceItem { tile, item: coal },
        ]);
        assert_eq!(sim.inventory().count(coal), before);
    }

    #[test]
    fn full_chests_stop_the_inserter_without_losing_items() {
        let mut sim = rich_simulation(1);
        let coal = item(&sim, "coal");
        let (source, target) = (TilePos::new(0, 0), TilePos::new(2, 0));
        let mut commands = vec![
            place(BuildingKind::Chest, 0, 0, Direction::North),
            place(BuildingKind::Inserter, 1, 0, Direction::East),
            place(BuildingKind::Chest, 2, 0, Direction::North),
        ];
        let fill = |tile| (0..CHEST_CAPACITY).map(move |_| Command::PlaceItem { tile, item: coal });
        commands.extend(fill(source));
        commands.extend(fill(target));
        sim.step(&commands);
        run(&mut sim, 500);
        assert_eq!(chest_items(&sim, source).total(), CHEST_CAPACITY);
        sim.step(&[Command::Collect { tile: target }]);
        run(&mut sim, 500);
        let moved = chest_items(&sim, target).total();
        assert!(moved >= 9, "{moved}");
        let (hand, _) = sim
            .buildings()
            .with_id_at(TilePos::new(1, 0))
            .expect("the inserter");
        let held = sim.production().inserter(hand).and_then(Inserter::held);
        let left = chest_items(&sim, source).total();
        assert_eq!(left + moved + u32::from(held.is_some()), CHEST_CAPACITY);
    }

    #[test]
    fn mining_by_hand_takes_time_and_counts_once_per_tick() {
        let mut sim = rich_simulation(1);
        let tile = find_tile(&sim, true);
        let ore = sim.map().deposit(tile).expect("ore").ore;
        let ore = sim.content().ore_item(ore);
        let before = sim.inventory().count(ore);
        for _ in 0..HAND_MINING_TICKS {
            assert_eq!(sim.inventory().count(ore), before);
            sim.step(&[Command::Mine { tile }, Command::Mine { tile }]);
        }
        assert_eq!(sim.inventory().count(ore), before + 1);
    }

    fn content() -> Arc<Content> {
        Arc::new(Content::standard())
    }

    #[test]
    fn continuing_a_save_is_the_same_as_playing_on() {
        let (mut sim, _) = gear_factory();
        let ore_tile = find_tile(&sim, true);
        for _ in 0..2_000 {
            sim.step(&[
                Command::MovePlayer { x: 1, y: 1 },
                Command::Mine { tile: ore_tile },
            ]);
        }
        let text = sim.save().expect("the state can be written");
        let mut loaded = Simulation::load(&text, content()).expect("the save is valid");
        assert_eq!(loaded, sim);
        for tick in 0..3_000 {
            let commands = [Command::Remove {
                tile: TilePos::new(0, tick / 100 - 18),
            }];
            sim.step(&commands);
            loaded.step(&commands);
        }
        assert_eq!(loaded, sim);
    }

    #[test]
    fn saves_survive_used_up_ore() {
        let mut sim = rich_simulation(1);
        let tile = find_tile(&sim, true);
        while sim.map().deposit(tile).is_some() {
            sim.step(&[Command::Mine { tile }]);
        }
        let text = sim.save().expect("the state can be written");
        assert_eq!(Simulation::load(&text, content()), Ok(sim));
    }

    #[test]
    fn unusable_saves_are_rejected() {
        let sim = rich_simulation(1);
        let text = sim.save().expect("the state can be written");
        let load = |text: &str| Simulation::load(text, content()).expect_err("invalid save");
        assert_eq!(load(""), LoadError::NotASave);
        assert_eq!(load("something else\n"), LoadError::NotASave);
        assert_eq!(load(&text[..text.len() - 10]), LoadError::Damaged);
        assert_eq!(
            load(&text.replacen("seed:1", "seed:2", 1)),
            LoadError::Damaged
        );
        let newer = text.replacen("Spielstand 1 ", "Spielstand 999 ", 1);
        assert_eq!(load(&newer), LoadError::UnsupportedVersion(999));
    }

    #[test]
    fn saves_allow_new_items_but_no_reordered_ones() {
        let sim = rich_simulation(1);
        let text = sim.save().expect("the state can be written");
        let standard = include_str!("../../../assets/data/content.ron");
        let extra = "(key: \"new\", name: \"Neu\", shape: Lump, color: (0, 0, 0)),\n";
        let standard = standard.replace("\r\n", "\n");
        let with_extra_at = |marker: &str| {
            assert!(standard.contains(marker));
            let changed = standard.replacen(marker, &format!("{extra}{marker}"), 1);
            Arc::new(Content::parse(&changed).expect("valid content"))
        };
        let at_end = with_extra_at("],\n    recipes:");
        assert!(Simulation::load(&text, at_end).is_ok());
        let at_start = with_extra_at("(key: \"iron_ore\", name");
        assert_eq!(
            Simulation::load(&text, at_start),
            Err(LoadError::DifferentContent)
        );
    }
}
