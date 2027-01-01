use serde::{Deserialize, Serialize};

use std::collections::BTreeMap;

/// A kind of item, defined by the game content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ItemId(pub(crate) u16);

/// A number of items of one kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ItemStack {
    pub item: ItemId,
    pub count: u32,
}

/// Counts items by kind.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Inventory(BTreeMap<ItemId, u32>);

impl Inventory {
    pub fn count(&self, item: ItemId) -> u32 {
        self.0.get(&item).copied().unwrap_or(0)
    }

    /// Number of items of all kinds together.
    pub fn total(&self) -> u32 {
        self.0.values().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// All items with a count above zero.
    pub fn iter(&self) -> impl Iterator<Item = ItemStack> + '_ {
        self.0
            .iter()
            .map(|(&item, &count)| ItemStack { item, count })
    }

    pub fn contains_all(&self, stacks: &[ItemStack]) -> bool {
        stacks
            .iter()
            .all(|stack| self.count(stack.item) >= stack.count)
    }

    pub fn add(&mut self, item: ItemId, count: u32) {
        if count > 0 {
            *self.0.entry(item).or_default() += count;
        }
    }

    /// Takes the given number of items, or none if there are too few.
    pub(crate) fn take(&mut self, item: ItemId, count: u32) -> bool {
        match self.0.get_mut(&item) {
            Some(available) if *available > count => *available -= count,
            Some(available) if *available == count => {
                self.0.remove(&item);
            }
            _ => return count == 0,
        }
        true
    }

    /// Takes all stacks, or none if anything is missing.
    pub(crate) fn take_all(&mut self, stacks: &[ItemStack]) -> bool {
        let complete = self.contains_all(stacks);
        if complete {
            for stack in stacks {
                self.take(stack.item, stack.count);
            }
        }
        complete
    }

    /// Moves everything from another inventory into this one.
    pub(crate) fn absorb(&mut self, other: Inventory) {
        for stack in other.iter() {
            self.add(stack.item, stack.count);
        }
    }
}

impl FromIterator<ItemStack> for Inventory {
    fn from_iter<T: IntoIterator<Item = ItemStack>>(stacks: T) -> Self {
        let mut inventory = Self::default();
        for stack in stacks {
            inventory.add(stack.item, stack.count);
        }
        inventory
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: ItemId = ItemId(0);
    const B: ItemId = ItemId(1);

    fn stack(item: ItemId, count: u32) -> ItemStack {
        ItemStack { item, count }
    }

    #[test]
    fn taking_too_much_changes_nothing() {
        let mut inventory: Inventory = [stack(A, 2), stack(B, 1)].into_iter().collect();
        let before = inventory.clone();
        assert!(!inventory.take(A, 3));
        assert!(!inventory.take_all(&[stack(A, 1), stack(B, 2)]));
        assert_eq!(inventory, before);
    }

    #[test]
    fn empty_stacks_disappear() {
        let mut inventory: Inventory = [stack(A, 2)].into_iter().collect();
        assert!(inventory.take(A, 2));
        assert!(inventory.is_empty());
        assert_eq!(inventory, Inventory::default());
    }
}
