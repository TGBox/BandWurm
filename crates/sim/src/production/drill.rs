use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{deliver, Container, Status, Surroundings, FULL_SPEED};
use crate::{Building, BuildingId, ItemStack, Map, TilePos};

/// Work needed to mine one piece of ore.
const WORK_PER_ORE: u32 = 60 * FULL_SPEED;

/// Mines the ore below it and pushes it out in the direction it faces.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Drill {
    progress: u32,
}

impl Drill {
    pub(super) fn status(&self, map: &Map, building: &Building) -> Status {
        if richest_tile(map, building).is_none() {
            Status::OreExhausted
        } else if self.progress >= WORK_PER_ORE {
            Status::OutputFull
        } else {
            Status::Working
        }
    }

    pub(super) fn advance(
        &mut self,
        world: &mut Surroundings,
        containers: &mut BTreeMap<BuildingId, Container>,
        building: &Building,
        speed: u32,
    ) {
        if self.progress < WORK_PER_ORE {
            self.progress += speed;
            return;
        }
        let Some((tile, output)) = richest_tile(world.map, building).zip(building.output_tile())
        else {
            return;
        };
        let Some(deposit) = world.map.deposit(tile) else {
            return;
        };
        let item = world.content.ore_item(deposit.ore);
        if deliver(world, containers, output, building.direction, item) {
            world.map.mine(tile);
            world
                .statistics
                .record_production(ItemStack { item, count: 1 });
            self.progress = 0;
        }
    }
}

/// The tile below the drill with the most ore left.
fn richest_tile(map: &Map, building: &Building) -> Option<TilePos> {
    building
        .kind
        .footprint(building.origin)
        .filter_map(|tile| Some((map.deposit(tile)?.amount, tile)))
        .max()
        .map(|(_, tile)| tile)
}
