use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::{Inventory, ItemId, ItemStack, TICKS_PER_SECOND};

/// Seconds that the rates look back.
const SECONDS: usize = 60;

/// Items made and used up within some time.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Flow {
    produced: Inventory,
    consumed: Inventory,
}

/// Counts what machines make and use up.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Statistics {
    total: Flow,
    /// The last complete seconds, the newest one at the end.
    recent: VecDeque<Flow>,
    current: Flow,
    ticks_in_current: u32,
}

impl Statistics {
    /// Number of items that machines have mined or made since the start of the game.
    pub fn produced(&self, item: ItemId) -> u32 {
        self.total.produced.count(item)
    }

    /// Number of items that machines have used up since the start of the game.
    pub fn consumed(&self, item: ItemId) -> u32 {
        self.total.consumed.count(item)
    }

    /// Items made and used up during the last minute.
    pub fn last_minute(&self, item: ItemId) -> (u32, u32) {
        self.recent.iter().fold((0, 0), |(made, used), second| {
            (
                made + second.produced.count(item),
                used + second.consumed.count(item),
            )
        })
    }

    pub(crate) fn record_production(&mut self, stack: ItemStack) {
        for flow in [&mut self.total, &mut self.current] {
            flow.produced.add(stack.item, stack.count);
        }
    }

    pub(crate) fn record_consumption(&mut self, stack: ItemStack) {
        for flow in [&mut self.total, &mut self.current] {
            flow.consumed.add(stack.item, stack.count);
        }
    }

    /// Ends the tick.
    pub(crate) fn advance(&mut self) {
        self.ticks_in_current += 1;
        if self.ticks_in_current < TICKS_PER_SECOND {
            return;
        }
        self.ticks_in_current = 0;
        self.recent.push_back(std::mem::take(&mut self.current));
        if self.recent.len() > SECONDS {
            self.recent.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_cover_the_last_minute_only() {
        let item = ItemId(0);
        let stack = |count| ItemStack { item, count };
        let mut statistics = Statistics::default();
        statistics.record_production(stack(5));
        for _ in 0..TICKS_PER_SECOND {
            statistics.advance();
        }
        statistics.record_production(stack(2));
        statistics.record_consumption(stack(1));
        for _ in 0..TICKS_PER_SECOND {
            statistics.advance();
        }
        assert_eq!(statistics.last_minute(item), (7, 1));
        for _ in 0..59 * TICKS_PER_SECOND {
            statistics.advance();
        }
        assert_eq!(statistics.last_minute(item), (2, 1));
        assert_eq!(statistics.produced(item), 7);
        assert_eq!(statistics.consumed(item), 1);
    }
}
