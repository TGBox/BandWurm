//! Buildings that hold or process items.

mod container;
mod drill;
mod generator;
mod inserter;
mod lab;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    Belts, Building, BuildingId, BuildingKind, Buildings, Content, Direction, Inventory, ItemId,
    Map, Power, RecipeId, Research, Statistics, TilePos,
};
pub use container::{Container, Crafter, CHEST_CAPACITY};
pub use drill::Drill;
pub use generator::Generator;
pub use inserter::Inserter;
pub use lab::Lab;

/// Work that a machine does per tick when nothing slows it down.
pub(crate) const FULL_SPEED: u32 = 1_000;

/// What keeps a building from working.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Working,
    /// Nothing to do, for example an inserter without items to move.
    Waiting,
    NoRecipe,
    MissingItems,
    NoFuel,
    OutputFull,
    OreExhausted,
    NoResearch,
    /// Not connected to a generator that runs.
    NoPower,
    /// Runs slower than it could.
    LowPower,
}

/// The contents and progress of all buildings that are not belts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Production {
    containers: BTreeMap<BuildingId, Container>,
    drills: BTreeMap<BuildingId, Drill>,
    inserters: BTreeMap<BuildingId, Inserter>,
}

/// The parts of the world that buildings exchange items with.
pub(crate) struct Surroundings<'a> {
    pub content: &'a Content,
    pub buildings: &'a Buildings,
    pub belts: &'a mut Belts,
    pub map: &'a mut Map,
    pub power: &'a mut Power,
    pub research: &'a mut Research,
    pub statistics: &'a mut Statistics,
}

impl Production {
    pub fn container(&self, id: BuildingId) -> Option<&Container> {
        self.containers.get(&id)
    }

    pub fn inserter(&self, id: BuildingId) -> Option<&Inserter> {
        self.inserters.get(&id)
    }

    /// What a building is doing, or `None` for buildings that never work.
    pub(crate) fn status(
        &self,
        content: &Content,
        map: &Map,
        power: &Power,
        research: &Research,
        id: BuildingId,
        building: &Building,
    ) -> Option<Status> {
        let status = if let Some(container) = self.containers.get(&id) {
            container.status(content, research)?
        } else if let Some(drill) = self.drills.get(&id) {
            drill.status(map, building)
        } else {
            self.inserters.get(&id)?.status()
        };
        let needs_power = building.kind.power_demand() > 0;
        Some(match power.speed(id) {
            0 if needs_power => Status::NoPower,
            1..FULL_SPEED if needs_power && status == Status::Working => Status::LowPower,
            _ => status,
        })
    }

    pub(crate) fn add(&mut self, id: BuildingId, kind: BuildingKind) {
        match kind {
            BuildingKind::Belt
            | BuildingKind::Tunnel
            | BuildingKind::Splitter
            | BuildingKind::Pole => {}
            BuildingKind::Drill => {
                self.drills.insert(id, Drill::default());
            }
            BuildingKind::Inserter => {
                self.inserters.insert(id, Inserter::default());
            }
            BuildingKind::Chest => {
                self.containers
                    .insert(id, Container::Chest(Inventory::default()));
            }
            BuildingKind::Furnace | BuildingKind::Assembler => {
                self.containers
                    .insert(id, Container::Crafter(Crafter::new(kind)));
            }
            BuildingKind::Generator => {
                self.containers
                    .insert(id, Container::Generator(Generator::default()));
            }
            BuildingKind::Lab => {
                self.containers.insert(id, Container::Lab(Lab::default()));
            }
        }
    }

    /// Removes a building and returns the items it held.
    pub(crate) fn remove(
        &mut self,
        content: &Content,
        research: &mut Research,
        id: BuildingId,
    ) -> Inventory {
        self.drills.remove(&id);
        if let Some(container) = self.containers.remove(&id) {
            return container.into_items(content, research);
        }
        let held = self.inserters.remove(&id).and_then(|hand| hand.held());
        let mut items = Inventory::default();
        if let Some(item) = held {
            items.add(item, 1);
        }
        items
    }

    /// Puts an item into a building. Returns whether it was accepted.
    pub(crate) fn put(
        &mut self,
        content: &Content,
        research: &Research,
        id: BuildingId,
        item: ItemId,
    ) -> bool {
        self.containers
            .get_mut(&id)
            .is_some_and(|container| container.put(content, research, item))
    }

    /// Takes everything out of a building that an inserter could take.
    pub(crate) fn collect(&mut self, id: BuildingId) -> Inventory {
        self.containers
            .get_mut(&id)
            .map(Container::take_output)
            .unwrap_or_default()
    }

    /// Changes the recipe and returns the items that are no longer needed.
    pub(crate) fn set_recipe(
        &mut self,
        content: &Content,
        id: BuildingId,
        recipe: Option<RecipeId>,
    ) -> Inventory {
        match self.containers.get_mut(&id) {
            Some(Container::Crafter(crafter)) => crafter.set_recipe(content, recipe),
            _ => Inventory::default(),
        }
    }

    /// Lets all buildings work for one tick.
    pub(crate) fn advance(&mut self, mut world: Surroundings) {
        self.distribute_power(&mut world);
        for (id, drill) in &mut self.drills {
            if let Some(building) = world.buildings.get(*id) {
                let speed = world.power.speed(*id);
                drill.advance(&mut world, &mut self.containers, building, speed);
            }
        }
        for (id, inserter) in &mut self.inserters {
            if let Some(building) = world.buildings.get(*id) {
                let speed = world.power.speed(*id);
                inserter.advance(&mut world, &mut self.containers, building, speed);
            }
        }
        for (id, container) in &mut self.containers {
            let speed = world.power.speed(*id);
            match container {
                Container::Crafter(crafter) => {
                    crafter.advance(world.content, world.statistics, speed);
                }
                Container::Lab(lab) => {
                    lab.advance(world.content, world.research, world.statistics, speed);
                }
                Container::Chest(_) | Container::Generator(_) => {}
            }
        }
    }

    /// Compares supply and demand of every network and burns the fuel for it.
    fn distribute_power(&mut self, world: &mut Surroundings) {
        for network in world.power.networks_mut() {
            *network = Default::default();
        }
        for (id, building) in world.buildings.iter() {
            let Some(index) = world.power.network_index(id) else {
                continue;
            };
            let available = match self.containers.get_mut(&id) {
                Some(Container::Generator(generator)) => {
                    generator.prepare(world.content, world.statistics)
                }
                _ => 0,
            };
            let demand = if self.wants_to_work(world, id, building) {
                building.kind.power_demand()
            } else {
                0
            };
            let network = &mut world.power.networks_mut()[index];
            network.available += available;
            network.demand += demand;
        }

        // Generators share the load in order of age.
        let mut open_demand: Vec<u32> = world
            .power
            .networks_mut()
            .iter()
            .map(|network| network.delivered())
            .collect();
        for (id, container) in &mut self.containers {
            if let (Container::Generator(generator), Some(index)) =
                (container, world.power.network_index(*id))
            {
                let share =
                    open_demand[index].min(generator.prepare(world.content, world.statistics));
                generator.consume(share);
                open_demand[index] -= share;
            }
        }
    }

    fn wants_to_work(&self, world: &Surroundings, id: BuildingId, building: &Building) -> bool {
        let status = if let Some(container) = self.containers.get(&id) {
            container.status(world.content, world.research)
        } else if let Some(drill) = self.drills.get(&id) {
            Some(drill.status(world.map, building))
        } else {
            self.inserters.get(&id).map(Inserter::status)
        };
        status == Some(Status::Working)
    }
}

/// Puts an item that moves in the given direction on the belt or into the building
/// on a tile. Returns whether there was room.
fn deliver(
    world: &mut Surroundings,
    containers: &mut BTreeMap<BuildingId, Container>,
    tile: TilePos,
    movement: Direction,
    item: ItemId,
) -> bool {
    let Some((id, building)) = world.buildings.with_id_at(tile) else {
        return false;
    };
    if building.kind.is_belt() {
        return world.belts.drop_from_side(tile, movement, item);
    }
    containers
        .get_mut(&id)
        .is_some_and(|container| container.put(world.content, world.research, item))
}
