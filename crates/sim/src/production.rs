//! Buildings that hold or process items.

mod container;
mod drill;
mod inserter;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    Belts, Building, BuildingId, BuildingKind, Buildings, Content, Direction, Inventory, ItemId,
    Map, RecipeId, TilePos,
};
pub use container::{Container, Crafter, CHEST_CAPACITY};
pub use drill::Drill;
pub use inserter::Inserter;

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
}

impl Production {
    pub fn container(&self, id: BuildingId) -> Option<&Container> {
        self.containers.get(&id)
    }

    pub fn inserter(&self, id: BuildingId) -> Option<&Inserter> {
        self.inserters.get(&id)
    }

    /// What a building is doing, or `None` for belts.
    pub fn status(
        &self,
        content: &Content,
        map: &Map,
        id: BuildingId,
        building: &Building,
    ) -> Option<Status> {
        if let Some(container) = self.containers.get(&id) {
            container.status(content)
        } else if let Some(drill) = self.drills.get(&id) {
            Some(drill.status(map, building))
        } else {
            self.inserters.get(&id).map(Inserter::status)
        }
    }

    pub(crate) fn add(&mut self, id: BuildingId, kind: BuildingKind) {
        match kind {
            BuildingKind::Belt => {}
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
        }
    }

    /// Removes a building and returns the items it held.
    pub(crate) fn remove(&mut self, content: &Content, id: BuildingId) -> Inventory {
        self.drills.remove(&id);
        if let Some(container) = self.containers.remove(&id) {
            return container.into_items(content);
        }
        let held = self.inserters.remove(&id).and_then(|hand| hand.held());
        let mut items = Inventory::default();
        if let Some(item) = held {
            items.add(item, 1);
        }
        items
    }

    /// Puts an item into a building. Returns whether it was accepted.
    pub(crate) fn put(&mut self, content: &Content, id: BuildingId, item: ItemId) -> bool {
        self.containers
            .get_mut(&id)
            .is_some_and(|container| container.put(content, item))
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
        for (id, drill) in &mut self.drills {
            if let Some(building) = world.buildings.get(*id) {
                drill.advance(&mut world, &mut self.containers, building);
            }
        }
        for (id, inserter) in &mut self.inserters {
            if let Some(building) = world.buildings.get(*id) {
                inserter.advance(&mut world, &mut self.containers, building);
            }
        }
        for container in self.containers.values_mut() {
            container.advance(world.content);
        }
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
    if building.kind == BuildingKind::Belt {
        return world.belts.drop_from_side(tile, movement, item);
    }
    containers
        .get_mut(&id)
        .is_some_and(|container| container.put(world.content, item))
}
