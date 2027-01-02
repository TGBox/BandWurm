//! Electric networks made of poles, generators and machines.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::production::FULL_SPEED;
use crate::{Building, BuildingId, BuildingKind, Buildings, TilePos};

/// Poles connect to other poles up to this many tiles away.
pub const POLE_REACH: i32 = 7;
/// Poles supply buildings up to this many tiles away in each direction.
pub const POLE_SUPPLY_RADIUS: i32 = 3;
/// Power that a generator delivers at most, in kilowatts.
pub const GENERATOR_POWER: u32 = 900;

impl BuildingKind {
    /// Power that the building needs while it works, in kilowatts.
    pub fn power_demand(self) -> u32 {
        match self {
            Self::Inserter => 15,
            Self::Drill => 90,
            Self::Assembler => 75,
            Self::Lab => 60,
            _ => 0,
        }
    }
}

/// Supply and demand of connected buildings in the latest tick, in kilowatts.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Network {
    pub available: u32,
    pub demand: u32,
}

impl Network {
    /// Speed at which the machines run. `FULL_SPEED` if there is enough power.
    fn speed(&self) -> u32 {
        if self.demand <= self.available {
            FULL_SPEED
        } else {
            let share = u64::from(self.available) * u64::from(FULL_SPEED);
            (share / u64::from(self.demand)) as u32
        }
    }

    /// Power that actually flows.
    pub(crate) fn delivered(&self) -> u32 {
        self.demand.min(self.available)
    }
}

/// All electric networks.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Power {
    networks: Vec<Network>,
    members: BTreeMap<BuildingId, usize>,
    /// Pairs of poles joined by a wire.
    wires: Vec<(TilePos, TilePos)>,
    /// State of the buildings that the networks were made for.
    revision: u64,
}

impl Power {
    /// The network that a building belongs to.
    pub fn network(&self, id: BuildingId) -> Option<&Network> {
        self.networks.get(*self.members.get(&id)?)
    }

    pub fn wires(&self) -> &[(TilePos, TilePos)] {
        &self.wires
    }

    /// Work that an electric building can do per tick.
    pub(crate) fn speed(&self, id: BuildingId) -> u32 {
        self.network(id).map_or(0, Network::speed)
    }

    pub(crate) fn networks_mut(&mut self) -> &mut [Network] {
        &mut self.networks
    }

    pub(crate) fn network_index(&self, id: BuildingId) -> Option<usize> {
        self.members.get(&id).copied()
    }

    /// Finds the networks again if buildings have changed.
    pub(crate) fn update_connections(&mut self, buildings: &Buildings) {
        if self.revision == buildings.revision() {
            return;
        }
        self.revision = buildings.revision();
        let poles: Vec<(BuildingId, TilePos)> = buildings
            .iter()
            .filter(|(_, building)| building.kind == BuildingKind::Pole)
            .map(|(id, building)| (id, building.origin))
            .collect();

        self.wires.clear();
        // Every pole starts alone. Joining two groups renames the later one.
        let mut groups: Vec<usize> = (0..poles.len()).collect();
        for (index, &(_, pole)) in poles.iter().enumerate() {
            for (other_index, &(_, other)) in poles.iter().enumerate().take(index) {
                if !in_reach(pole, other) {
                    continue;
                }
                self.wires.push((other, pole));
                let (a, b) = (groups[index], groups[other_index]);
                let (kept, renamed) = (a.min(b), a.max(b));
                for group in &mut groups {
                    if *group == renamed {
                        *group = kept;
                    }
                }
            }
        }

        // Number the remaining groups without gaps.
        let mut numbers = BTreeMap::new();
        for &group in &groups {
            let next = numbers.len();
            numbers.entry(group).or_insert(next);
        }
        self.networks = vec![Network::default(); numbers.len()];
        self.members.clear();
        for (&(id, pole), group) in poles.iter().zip(&groups) {
            let network = numbers[group];
            self.members.insert(id, network);
            for y in -POLE_SUPPLY_RADIUS..=POLE_SUPPLY_RADIUS {
                for x in -POLE_SUPPLY_RADIUS..=POLE_SUPPLY_RADIUS {
                    let supplied = buildings.with_id_at(pole.offset(x, y));
                    if let Some((id, _)) = supplied.filter(|(_, building)| is_electric(building)) {
                        // The oldest pole decides if several networks reach a building.
                        self.members.entry(id).or_insert(network);
                    }
                }
            }
        }
    }
}

fn in_reach(a: TilePos, b: TilePos) -> bool {
    let (dx, dy) = (i64::from(a.x - b.x), i64::from(a.y - b.y));
    dx * dx + dy * dy <= i64::from(POLE_REACH * POLE_REACH)
}

fn is_electric(building: &Building) -> bool {
    building.kind == BuildingKind::Generator || building.kind.power_demand() > 0
}
