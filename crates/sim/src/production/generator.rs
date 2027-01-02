use serde::{Deserialize, Serialize};

use super::Status;
use crate::power::GENERATOR_POWER;
use crate::{Content, Inventory, ItemId, ItemStack, Statistics};

/// Pieces of fuel that fit into a generator.
const MAX_FUEL: u32 = 5;

/// Burns fuel to make electricity. Uses only as much as the network needs.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Generator {
    fuel: Inventory,
    /// Energy left in the burning fuel, in kilowatts times ticks.
    energy: u32,
}

impl Generator {
    pub fn fuel(&self) -> &Inventory {
        &self.fuel
    }

    pub(super) fn status(&self) -> Status {
        if self.energy == 0 && self.fuel.is_empty() {
            Status::NoFuel
        } else {
            Status::Working
        }
    }

    pub(super) fn accepts(&self, content: &Content, item: ItemId) -> bool {
        content.item(item).fuel_ticks > 0 && self.fuel.total() < MAX_FUEL
    }

    pub(super) fn put(&mut self, item: ItemId) {
        self.fuel.add(item, 1);
    }

    pub(super) fn into_items(self) -> Inventory {
        self.fuel
    }

    /// Power that the generator can deliver in this tick.
    pub(super) fn prepare(&mut self, content: &Content, statistics: &mut Statistics) -> u32 {
        if self.energy < GENERATOR_POWER {
            let next = self.fuel.iter().next();
            if let Some(fuel) = next {
                self.fuel.take(fuel.item, 1);
                statistics.record_consumption(ItemStack {
                    item: fuel.item,
                    count: 1,
                });
                self.energy += content.item(fuel.item).fuel_ticks * GENERATOR_POWER;
            }
        }
        self.energy.min(GENERATOR_POWER)
    }

    pub(super) fn consume(&mut self, energy: u32) {
        self.energy = self.energy.saturating_sub(energy);
    }
}
