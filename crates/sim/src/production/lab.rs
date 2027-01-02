use serde::{Deserialize, Serialize};

use super::{Status, FULL_SPEED};
use crate::{Content, Inventory, ItemId, Research, Statistics, TechnologyId};

/// Packs of each kind that fit into a lab.
const MAX_PACKS: u32 = 4;

/// Uses up science packs to research technologies.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Lab {
    packs: Inventory,
    /// The technology of the current unit and the work done for it.
    run: Option<(TechnologyId, u32)>,
}

impl Lab {
    pub fn packs(&self) -> &Inventory {
        &self.packs
    }

    pub(super) fn status(&self, content: &Content, research: &Research) -> Status {
        if self.run.is_some() {
            return Status::Working;
        }
        match research.open_work(content) {
            None => Status::NoResearch,
            Some(technology) => {
                let packs = &content.technology(technology).packs;
                if self.packs.contains_all(packs) {
                    Status::Working
                } else {
                    Status::MissingItems
                }
            }
        }
    }

    pub(super) fn accepts(&self, content: &Content, item: ItemId) -> bool {
        content.is_science_pack(item) && self.packs.count(item) < MAX_PACKS
    }

    pub(super) fn put(&mut self, item: ItemId) {
        self.packs.add(item, 1);
    }

    /// Returns everything inside, including the packs of an unfinished unit.
    pub(super) fn into_items(mut self, content: &Content, research: &mut Research) -> Inventory {
        if let Some((technology, _)) = self.run {
            research.cancel_unit(technology);
            let packs = &content.technology(technology).packs;
            self.packs.absorb(packs.iter().copied().collect());
        }
        self.packs
    }

    pub(super) fn advance(
        &mut self,
        content: &Content,
        research: &mut Research,
        statistics: &mut Statistics,
        speed: u32,
    ) {
        if speed == 0 {
            return;
        }
        let (technology, progress) = match self.run {
            Some(run) => run,
            None => {
                let Some(technology) = research.open_work(content) else {
                    return;
                };
                if !self.packs.take_all(&content.technology(technology).packs) {
                    return;
                }
                for stack in &content.technology(technology).packs {
                    statistics.record_consumption(*stack);
                }
                research.start_unit(technology);
                (technology, 0)
            }
        };
        let progress = progress + speed;
        if progress < content.technology(technology).unit_ticks * FULL_SPEED {
            self.run = Some((technology, progress));
        } else {
            self.run = None;
            research.finish_unit(content, technology);
        }
    }
}
