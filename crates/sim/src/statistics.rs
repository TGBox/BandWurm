use serde::{Deserialize, Serialize};

use crate::{Inventory, ItemId};

/// Counts what has been made since the start of the game.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Statistics {
    produced: Inventory,
}

impl Statistics {
    /// Number of items that machines have mined or made.
    pub fn produced(&self, item: ItemId) -> u32 {
        self.produced.count(item)
    }

    pub(crate) fn record_production(&mut self, item: ItemId, count: u32) {
        self.produced.add(item, count);
    }
}
