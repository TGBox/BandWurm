use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{deliver, Container, Status, Surroundings, FULL_SPEED};
use crate::{Building, BuildingId, BuildingKind, ItemId};

/// Work needed to swing the arm from one side to the other.
const SWING_WORK: u32 = 24 * FULL_SPEED;

/// Moves single items from the tile behind it to the tile in front of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Inserter {
    held: Option<ItemId>,
    /// Zero when the arm is above the source, `SWING_WORK` above the target.
    swing: u32,
}

impl Inserter {
    /// The item in the hand.
    pub fn held(&self) -> Option<ItemId> {
        self.held
    }

    /// Position of the arm between the source (0.0) and the target (1.0), for drawing.
    pub fn arm_position(&self) -> f32 {
        self.swing as f32 / SWING_WORK as f32
    }

    pub(super) fn status(&self) -> Status {
        match (self.held, self.swing) {
            (None, 0) => Status::Waiting,
            (Some(_), SWING_WORK) => Status::OutputFull,
            _ => Status::Working,
        }
    }

    pub(super) fn advance(
        &mut self,
        world: &mut Surroundings,
        containers: &mut BTreeMap<BuildingId, Container>,
        building: &Building,
        speed: u32,
    ) {
        let direction = building.direction;
        let target = building.origin.neighbor(direction);
        if let Some(item) = self.held {
            if self.swing < SWING_WORK {
                self.swing = (self.swing + speed).min(SWING_WORK);
            } else if deliver(world, containers, target, direction, item) {
                self.held = None;
            }
        } else if self.swing > 0 {
            self.swing = self.swing.saturating_sub(speed);
        } else if speed > 0 {
            self.held = take_wanted_item(world, containers, building);
        }
    }
}

/// Takes an item from behind the inserter that the building in front can use.
fn take_wanted_item(
    world: &mut Surroundings,
    containers: &mut BTreeMap<BuildingId, Container>,
    building: &Building,
) -> Option<ItemId> {
    let source_tile = building.origin.neighbor(building.direction.opposite());
    let target_tile = building.origin.neighbor(building.direction);
    let (source_id, source) = world.buildings.with_id_at(source_tile)?;
    let (target_id, target) = world.buildings.with_id_at(target_tile)?;
    let (content, research) = (world.content, &*world.research);

    // Source and target are different buildings. Taking the source out of the
    // collection for a moment allows changing it while looking at the target.
    let mut source_container = containers.remove(&source_id);
    let target_container = containers.get(&target_id);
    let wanted = |item: ItemId| {
        target.kind == BuildingKind::Belt
            || target_container.is_some_and(|container| container.accepts(content, research, item))
    };
    let taken = if source.kind == BuildingKind::Belt {
        world.belts.take(source_tile, wanted)
    } else {
        source_container
            .as_mut()
            .and_then(|container| container.take(wanted))
    };
    if let Some(container) = source_container {
        containers.insert(source_id, container);
    }
    taken
}
