use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::{BELT_SPEED, ITEM_SPACING};
use crate::ItemId;

/// The items on one lane of a line, ordered from the exit to the start.
///
/// Positions are distances to the exit in units.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) struct LaneItems {
    /// Every item with its distance to the item ahead, or to the exit for the first one.
    items: VecDeque<(i32, ItemId)>,
    /// Number of items at the front that are known to be unable to move.
    stuck: usize,
    /// Position of the last item, which is the sum of all gaps.
    last_position: i32,
}

impl LaneItems {
    /// All items with their positions.
    pub(super) fn iter(&self) -> impl Iterator<Item = (i32, ItemId)> + '_ {
        self.items.iter().scan(0, |position, &(gap, item)| {
            *position += gap;
            Some((*position, item))
        })
    }

    /// Moves all items towards the exit until they touch the item ahead.
    pub(super) fn advance(&mut self) {
        let mut remaining = BELT_SPEED;
        while remaining > 0 {
            let smallest_gap = if self.stuck == 0 { 0 } else { ITEM_SPACING };
            let Some((gap, _)) = self.items.get_mut(self.stuck) else {
                break;
            };
            // Shrinking one gap moves this item and everything behind it.
            let step = (*gap - smallest_gap).clamp(0, remaining);
            *gap -= step;
            self.last_position -= step;
            remaining -= step;
            if remaining > 0 {
                self.stuck += 1;
            }
        }
    }

    /// Moves all items around a closed circle of the given length.
    pub(super) fn rotate(&mut self, length: i32) {
        let Some((first_gap, _)) = self.items.front_mut() else {
            return;
        };
        *first_gap -= BELT_SPEED;
        self.last_position -= BELT_SPEED;
        while let Some(&(position, item)) = self.items.front().filter(|(gap, _)| *gap < 0) {
            self.remove_first();
            self.push_back(position + length, item);
        }
    }

    /// The first item if it has reached the exit.
    pub(super) fn item_at_end(&self) -> Option<ItemId> {
        self.items
            .front()
            .filter(|(gap, _)| *gap == 0)
            .map(|&(_, item)| item)
    }

    pub(super) fn remove_first(&mut self) {
        let Some((removed_gap, _)) = self.items.pop_front() else {
            return;
        };
        match self.items.front_mut() {
            Some((gap, _)) => *gap += removed_gap,
            None => self.last_position = 0,
        }
        self.stuck = 0;
    }

    /// Takes the first item within a range of positions that fulfills a condition.
    pub(super) fn take(
        &mut self,
        range: std::ops::Range<i32>,
        wanted: impl Fn(ItemId) -> bool,
    ) -> Option<ItemId> {
        let (index, item) = self
            .iter()
            .enumerate()
            .skip_while(|(_, (position, _))| *position < range.start)
            .take_while(|(_, (position, _))| *position < range.end)
            .find(|(_, (_, item))| wanted(*item))
            .map(|(index, (_, item))| (index, item))?;
        let (removed_gap, _) = self.items.remove(index)?;
        match self.items.get_mut(index) {
            Some((gap, _)) => *gap += removed_gap,
            None => self.last_position -= removed_gap,
        }
        self.stuck = self.stuck.min(index);
        Some(item)
    }

    /// Puts an item back at the exit that was just removed from there.
    pub(super) fn push_front_at_end(&mut self, item: ItemId) {
        self.items.push_front((0, item));
        self.stuck = 0;
    }

    /// Adds an item behind all others.
    pub(super) fn push_back(&mut self, position: i32, item: ItemId) {
        self.items.push_back((position - self.last_position, item));
        self.last_position = position;
    }

    /// Adds an item at a position. Returns false if it would touch another item.
    pub(super) fn insert(&mut self, position: i32, item: ItemId) -> bool {
        let (index, ahead) = self.find_gap(position);
        if ahead.is_some_and(|ahead| position - ahead < ITEM_SPACING) {
            return false;
        }
        let ahead = ahead.unwrap_or(0);
        if let Some((gap, _)) = self.items.get_mut(index) {
            let distance_behind = ahead + *gap - position;
            if distance_behind < ITEM_SPACING {
                return false;
            }
            *gap = distance_behind;
        } else {
            self.last_position = position;
        }
        self.items.insert(index, (position - ahead, item));
        self.stuck = self.stuck.min(index);
        true
    }

    /// Finds the index for a new item and the position of the item ahead of it.
    /// Searches from the nearer end.
    fn find_gap(&self, position: i32) -> (usize, Option<i32>) {
        if position > self.last_position / 2 {
            let mut current = self.last_position;
            for (index, (gap, _)) in self.items.iter().enumerate().rev() {
                if current <= position {
                    return (index + 1, Some(current));
                }
                current -= gap;
            }
            (0, None)
        } else {
            let mut ahead = None;
            for (index, (current, _)) in self.iter().enumerate() {
                if current > position {
                    return (index, ahead);
                }
                ahead = Some(current);
            }
            (self.items.len(), ahead)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions(lane: &LaneItems) -> Vec<i32> {
        lane.iter().map(|(position, _)| position).collect()
    }

    fn lane(positions: &[i32]) -> LaneItems {
        let mut lane = LaneItems::default();
        for &position in positions {
            lane.push_back(position, ItemId(0));
        }
        lane
    }

    #[test]
    fn insert_keeps_order_and_spacing() {
        let mut lane = lane(&[0, 200, 400]);
        assert!(lane.insert(100, ItemId(0)));
        assert!(lane.insert(500, ItemId(0)));
        assert!(!lane.insert(150, ItemId(0)));
        assert!(!lane.insert(350, ItemId(0)));
        assert!(!lane.insert(200, ItemId(0)));
        assert_eq!(positions(&lane), [0, 100, 200, 400, 500]);
        assert_eq!(lane.last_position, 500);
    }

    #[test]
    fn items_behind_a_blocked_one_close_up() {
        let mut lane = lane(&[3, 100, 300]);
        lane.advance();
        assert_eq!(positions(&lane), [0, 92, 292]);
        for _ in 0..100 {
            lane.advance();
        }
        assert_eq!(positions(&lane), [0, 64, 128]);
        lane.remove_first();
        lane.advance();
        assert_eq!(positions(&lane), [56, 120]);
    }

    #[test]
    fn items_that_are_too_close_spread_out() {
        let mut lane = lane(&[100, 110]);
        for _ in 0..100 {
            lane.advance();
        }
        assert_eq!(positions(&lane)[0], 0);
        assert_eq!(lane.iter().count(), 2);
    }

    #[test]
    fn taking_an_item_leaves_the_others_in_place() {
        let mut lane = lane(&[0, 100, 200]);
        assert_eq!(lane.take(50..100, |_| true), None);
        assert_eq!(lane.take(50..150, |_| false), None);
        assert!(lane.take(50..150, |_| true).is_some());
        assert_eq!(positions(&lane), [0, 200]);
        assert!(lane.take(150..250, |_| true).is_some());
        assert_eq!(lane.last_position, 0);
    }

    #[test]
    fn rotation_wraps_around() {
        let mut lane = lane(&[4, 100]);
        lane.rotate(256);
        assert_eq!(positions(&lane), [92, 252]);
    }
}
