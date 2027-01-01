use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{ChunkPos, TilePos};

/// Ore fields are scattered over square regions of this many tiles.
const REGION_SIZE: i32 = 64;
/// Scattered ore fields keep this distance from the start, in tiles per axis.
const START_AREA: i32 = 40;
/// Centers of the three ore fields that every map offers near the start.
const START_FIELDS: [TilePos; 3] = [
    TilePos::new(18, 8),
    TilePos::new(-18, 8),
    TilePos::new(0, -20),
];
const START_FIELD_RADIUS: i32 = 6;

/// A raw material that lies in the ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
pub enum Ore {
    Iron,
    Copper,
    Coal,
}

impl Ore {
    pub const ALL: [Self; 3] = [Self::Iron, Self::Copper, Self::Coal];
}

/// Ore in a single tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Deposit {
    pub ore: Ore,
    pub amount: u32,
}

/// The ground of the world. Chunks are generated once and depend only on the seed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(from = "SavedMap")]
pub struct Map {
    seed: u64,
    chunks: BTreeMap<ChunkPos, Chunk>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Chunk {
    deposits: Vec<Option<Deposit>>,
    /// Number of tiles whose ore has been used up.
    exhausted: u32,
}

impl Map {
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            seed,
            chunks: BTreeMap::new(),
        }
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn is_generated(&self, chunk: ChunkPos) -> bool {
        self.chunks.contains_key(&chunk)
    }

    /// The ore in a tile, or `None` if there is none or the chunk does not exist yet.
    pub fn deposit(&self, tile: TilePos) -> Option<Deposit> {
        self.chunks.get(&tile.chunk())?.deposits[tile.index_in_chunk()]
    }

    /// Number of tiles in a chunk whose ore has been used up. Changes whenever the
    /// ground has to be drawn again.
    pub fn exhausted_tiles(&self, chunk: ChunkPos) -> u32 {
        self.chunks.get(&chunk).map_or(0, |chunk| chunk.exhausted)
    }

    /// Takes one piece of ore out of the ground.
    pub(crate) fn mine(&mut self, tile: TilePos) -> Option<Ore> {
        let chunk = self.chunks.get_mut(&tile.chunk())?;
        let slot = &mut chunk.deposits[tile.index_in_chunk()];
        let deposit = slot.as_mut()?;
        let ore = deposit.ore;
        deposit.amount -= 1;
        if deposit.amount == 0 {
            *slot = None;
            chunk.exhausted += 1;
        }
        Some(ore)
    }

    /// Generates all missing chunks in the square around `center`.
    pub(crate) fn generate_around(&mut self, center: ChunkPos, radius: i32) {
        for chunk in center.neighborhood(radius) {
            let seed = self.seed;
            self.chunks
                .entry(chunk)
                .or_insert_with(|| generate_chunk(seed, chunk));
        }
    }
}

/// What a save has to remember about the map. Untouched ground is generated again.
#[derive(Serialize, Deserialize)]
struct SavedMap {
    seed: u64,
    chunks: Vec<ChunkPos>,
    /// Remaining ore in tiles where some has been mined.
    mined: Vec<(TilePos, u32)>,
}

impl Serialize for Map {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut mined = Vec::new();
        for (&position, chunk) in &self.chunks {
            let original = generate_chunk(self.seed, position);
            let pairs = chunk.deposits.iter().zip(&original.deposits);
            for (tile, (now, before)) in position.tiles().zip(pairs) {
                if now != before {
                    mined.push((tile, now.map_or(0, |deposit| deposit.amount)));
                }
            }
        }
        let saved = SavedMap {
            seed: self.seed,
            chunks: self.chunks.keys().copied().collect(),
            mined,
        };
        saved.serialize(serializer)
    }
}

impl From<SavedMap> for Map {
    fn from(saved: SavedMap) -> Self {
        let mut map = Self::new(saved.seed);
        for chunk in saved.chunks {
            map.generate_around(chunk, 0);
        }
        for (tile, amount) in saved.mined {
            let Some(chunk) = map.chunks.get_mut(&tile.chunk()) else {
                continue;
            };
            let slot = &mut chunk.deposits[tile.index_in_chunk()];
            if amount == 0 {
                *slot = None;
                chunk.exhausted += 1;
            } else if let Some(deposit) = slot {
                deposit.amount = amount;
            }
        }
        map
    }
}

/// A roughly circular ore field.
struct Field {
    ore: Ore,
    center: TilePos,
    radius: i32,
}

impl Field {
    /// Positive inside the field and highest at its center.
    fn strength(&self, seed: u64, tile: TilePos) -> i32 {
        let (dx, dy) = (tile.x - self.center.x, tile.y - self.center.y);
        let radius_squared = self.radius * self.radius;
        let distance_squared = dx * dx + dy * dy;
        if distance_squared >= radius_squared {
            return 0;
        }
        let frayed_edge = random(seed, 1, tile.x, tile.y) % (radius_squared as u64 / 3);
        radius_squared - distance_squared - frayed_edge as i32
    }
}

fn generate_chunk(seed: u64, chunk: ChunkPos) -> Chunk {
    let fields = fields_near(seed, chunk);
    let deposits = chunk
        .tiles()
        .map(|tile| {
            fields
                .iter()
                .map(|field| (field.strength(seed, tile), field.ore))
                .max()
                .filter(|(strength, _)| *strength > 0)
                .map(|(strength, ore)| Deposit {
                    ore,
                    amount: 200 + 20 * strength.unsigned_abs(),
                })
        })
        .collect();
    Chunk {
        deposits,
        exhausted: 0,
    }
}

/// Collects every field that could reach into the chunk.
fn fields_near(seed: u64, chunk: ChunkPos) -> Vec<Field> {
    let rotation = random(seed, 2, 0, 0) as usize;
    let mut fields: Vec<Field> = START_FIELDS
        .iter()
        .enumerate()
        .map(|(index, &center)| Field {
            ore: Ore::ALL[(index + rotation % Ore::ALL.len()) % Ore::ALL.len()],
            center,
            radius: START_FIELD_RADIUS,
        })
        .collect();

    let origin = chunk.origin();
    let region = ChunkPos {
        x: origin.x.div_euclid(REGION_SIZE),
        y: origin.y.div_euclid(REGION_SIZE),
    };
    for region in region.neighborhood(1) {
        for (ore, salt) in Ore::ALL.into_iter().zip(3..) {
            let mut roll = random(seed, salt, region.x, region.y);
            let mut pick = |choices: i32| {
                let value = roll % choices as u64;
                roll /= choices as u64;
                value as i32
            };
            let exists = pick(2) == 0;
            let center = TilePos::new(
                region.x * REGION_SIZE + pick(REGION_SIZE),
                region.y * REGION_SIZE + pick(REGION_SIZE),
            );
            let radius = 5 + pick(6);
            let in_start_area = center.x.abs() < START_AREA && center.y.abs() < START_AREA;
            if exists && !in_start_area {
                fields.push(Field {
                    ore,
                    center,
                    radius,
                });
            }
        }
    }
    fields
}

/// Derives a well-mixed number from the seed, a purpose and a position (SplitMix64).
fn random(seed: u64, salt: u64, x: i32, y: i32) -> u64 {
    let position = (u64::from(x as u32) << 32) | u64::from(y as u32);
    mix(mix(seed ^ mix(salt)) ^ position)
}

fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CHUNK_SIZE;

    fn generated(seed: u64, center: ChunkPos, radius: i32) -> Map {
        let mut map = Map::new(seed);
        map.generate_around(center, radius);
        map
    }

    #[test]
    fn same_seed_gives_the_same_map_in_any_order() {
        let at_once = generated(7, ChunkPos::default(), 3);
        let mut stepwise = Map::new(7);
        for chunk in ChunkPos::default().neighborhood(3).collect::<Vec<_>>() {
            stepwise.generate_around(
                ChunkPos {
                    x: -chunk.x,
                    y: chunk.y,
                },
                0,
            );
        }
        assert_eq!(at_once, stepwise);
    }

    #[test]
    fn mining_uses_up_the_ore() {
        let mut map = generated(1, ChunkPos::default(), 1);
        let (tile, deposit) = ChunkPos::default()
            .neighborhood(1)
            .flat_map(ChunkPos::tiles)
            .find_map(|tile| Some((tile, map.deposit(tile)?)))
            .expect("there is ore near the start");
        for _ in 0..deposit.amount {
            assert_eq!(map.mine(tile), Some(deposit.ore));
        }
        assert_eq!(map.mine(tile), None);
        assert_eq!(map.deposit(tile), None);
        assert_eq!(map.exhausted_tiles(tile.chunk()), 1);
    }

    #[test]
    fn different_seeds_give_different_maps() {
        let center = ChunkPos { x: 10, y: 10 };
        assert_ne!(
            generated(1, center, 3).chunks,
            generated(2, center, 3).chunks
        );
    }

    #[test]
    fn every_ore_is_close_to_the_start() {
        for seed in 0..50 {
            let map = generated(seed, ChunkPos::default(), 1);
            for ore in Ore::ALL {
                let tiles = map.chunks.values().flat_map(|chunk| &chunk.deposits);
                let count = tiles.flatten().filter(|d| d.ore == ore).count();
                assert!(count >= 40, "seed {seed}: {count} tiles of {ore:?}");
            }
        }
    }

    #[test]
    fn ore_fields_continue_across_chunk_borders() {
        // A field cut off at a border would leave long straight edges.
        let map = generated(3, ChunkPos::default(), 6);
        let (mut both, mut either) = (0, 0);
        for y in -192..192 {
            for border in (-160..=160).step_by(CHUNK_SIZE as usize) {
                let left = map.deposit(TilePos::new(border - 1, y)).is_some();
                let right = map.deposit(TilePos::new(border, y)).is_some();
                both += i32::from(left && right);
                either += i32::from(left || right);
            }
        }
        assert!(either > 0);
        assert!(both * 2 > either, "{both} of {either}");
    }
}
