use std::collections::BTreeMap;

use crate::Ore;

/// Something that can be carried, stored and transported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Item {
    IronOre,
    CopperOre,
    Coal,
}

impl Item {
    pub const ALL: [Self; 3] = [Self::IronOre, Self::CopperOre, Self::Coal];
}

impl From<Ore> for Item {
    fn from(ore: Ore) -> Self {
        match ore {
            Ore::Iron => Self::IronOre,
            Ore::Copper => Self::CopperOre,
            Ore::Coal => Self::Coal,
        }
    }
}

/// Counts items by kind, without a size limit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Inventory(BTreeMap<Item, u32>);

impl Inventory {
    /// An inventory with the same number of every item.
    pub fn with_each(count: u32) -> Self {
        Self(Item::ALL.into_iter().map(|item| (item, count)).collect())
    }

    pub fn count(&self, item: Item) -> u32 {
        self.0.get(&item).copied().unwrap_or(0)
    }

    pub(crate) fn add(&mut self, item: Item) {
        *self.0.entry(item).or_default() += 1;
    }

    /// Takes one item. Returns whether there was one.
    pub(crate) fn take(&mut self, item: Item) -> bool {
        match self.0.get_mut(&item) {
            Some(count) if *count > 0 => {
                *count -= 1;
                true
            }
            _ => false,
        }
    }
}
