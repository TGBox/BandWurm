//! Transport belts.
//!
//! Connected belts form a line. Each lane of a line stores only the gaps between
//! its items, so a freely moving or fully blocked lane costs the same no matter
//! how many items it carries.

mod lane;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{BuildingKind, Direction, ItemId, TilePos, UNITS_PER_TILE};
use lane::LaneItems;

/// Distance that belts move per tick, in units.
pub const BELT_SPEED: i32 = 8;
/// Smallest distance between two items on the same lane, in units.
pub const ITEM_SPACING: i32 = UNITS_PER_TILE / 4;
/// Largest distance between the two ends of a tunnel, in tiles.
pub const TUNNEL_REACH: i32 = 5;

/// One of the two item tracks of a belt, seen in its direction of travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Lane {
    Left,
    Right,
}

impl Lane {
    pub const BOTH: [Self; 2] = [Self::Left, Self::Right];
}

/// An item on a belt, described relative to its tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BeltItem {
    pub item: ItemId,
    pub tile: TilePos,
    pub lane: Lane,
    /// Direction in which items enter the tile. Differs from `direction` in curves.
    pub entry: Direction,
    /// Direction in which items leave the tile.
    pub direction: Direction,
    /// Distance to the exit edge of the tile in units.
    pub offset: i32,
    /// Whether the item is between the ends of a tunnel.
    pub is_hidden: bool,
}

/// What happens to items at the end of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
enum Output {
    Blocked,
    /// The line is a closed circle.
    Loop,
    /// Both lanes merge from the side onto one lane of another line.
    Side {
        line: usize,
        lane: Lane,
        /// Where items from the left and right lane arrive.
        positions: [i32; 2],
    },
    /// Both lanes enter the splitter on this tile.
    Splitter(TilePos),
}

/// A tile inside a line.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Segment {
    tile: TilePos,
    entry: Direction,
    direction: Direction,
    /// Whether the segment runs below the tile.
    is_hidden: bool,
}

/// A maximal chain of belts that pass on both lanes unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Line {
    /// Ordered from the exit to the start.
    segments: Vec<Segment>,
    lanes: [LaneItems; 2],
    output: Output,
}

impl Line {
    /// Adds a segment at the start, together with the items that lie on it.
    fn push(&mut self, segment: Segment, items: &mut BTreeMap<TileKey, TileItems>) {
        let start = self.segments.len() as i32 * UNITS_PER_TILE;
        let key = (segment.tile, segment.is_hidden.then_some(segment.direction));
        let tile_items = items.remove(&key).unwrap_or_default();
        for (lane, lane_items) in self.lanes.iter_mut().zip(tile_items) {
            for (offset, item) in lane_items {
                lane.push_back(start + offset, item);
            }
        }
        self.segments.push(segment);
    }
}

/// Items of a single tile as offset and kind, sorted by offset.
type TileItems = [Vec<(i32, ItemId)>; 2];

/// A tile and, for items below it, the direction of the tunnel.
type TileKey = (TilePos, Option<Direction>);

/// Role of a tunnel tile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
enum TunnelEnd {
    /// Leads down to the exit, or nowhere without one.
    Entrance(Option<TilePos>),
    /// Comes up from the entrance.
    Exit(TilePos),
}

/// Passes items from the belt behind it on to up to three belts in turn.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Splitter {
    direction: Direction,
    /// The output that is tried first for the next item of each lane.
    next_output: [usize; 2],
}

impl Splitter {
    fn output_directions(&self) -> [Direction; 3] {
        [
            self.direction,
            self.direction.counterclockwise(),
            self.direction.clockwise(),
        ]
    }
}

/// All belts and the items on them.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Belts {
    /// Belts and tunnel ends.
    directions: BTreeMap<TilePos, Direction>,
    tunnels: BTreeSet<TilePos>,
    tunnel_ends: BTreeMap<TilePos, TunnelEnd>,
    splitters: BTreeMap<TilePos, Splitter>,
    lines: Vec<Line>,
    /// Line and position within it for every belt. Follows from `lines`, so saves
    /// leave it out.
    #[serde(skip)]
    locations: BTreeMap<TilePos, (usize, usize)>,
    /// Items by tile while the lines are outdated. `None` if the lines are current.
    unsorted: Option<BTreeMap<TileKey, TileItems>>,
    /// Items that lost their place because a tunnel changed.
    homeless: Vec<ItemId>,
}

impl Belts {
    /// Every item on a belt. Lines are current after each simulation step.
    pub fn items(&self) -> impl Iterator<Item = BeltItem> + '_ {
        self.lines.iter().flat_map(|line| {
            Lane::BOTH.into_iter().flat_map(move |lane| {
                line.lanes[lane as usize]
                    .iter()
                    .map(move |(position, item)| {
                        let segment = &line.segments[(position / UNITS_PER_TILE) as usize];
                        BeltItem {
                            item,
                            tile: segment.tile,
                            lane,
                            entry: segment.entry,
                            direction: segment.direction,
                            offset: position % UNITS_PER_TILE,
                            is_hidden: segment.is_hidden,
                        }
                    })
            })
        })
    }

    /// Fills in the data that saves leave out.
    pub(crate) fn restore_index(&mut self) {
        self.locations = self
            .lines
            .iter()
            .enumerate()
            .flat_map(|(line, content)| {
                let segments = content.segments.iter().enumerate();
                let visible = segments.filter(|(_, segment)| !segment.is_hidden);
                visible.map(move |(index, segment)| (segment.tile, (line, index)))
            })
            .collect();
    }

    /// Entrance and exit of every complete tunnel.
    pub fn tunnels(&self) -> impl Iterator<Item = (TilePos, TilePos)> + '_ {
        self.tunnel_ends
            .iter()
            .filter_map(|(&tile, end)| match end {
                TunnelEnd::Entrance(Some(exit)) => Some((tile, *exit)),
                _ => None,
            })
    }

    /// Adds a belt, tunnel end or splitter, or turns an existing one.
    pub(crate) fn set(&mut self, kind: BuildingKind, tile: TilePos, direction: Direction) {
        self.unsorted_items();
        if kind == BuildingKind::Splitter {
            let splitter = Splitter {
                direction,
                next_output: [0; 2],
            };
            self.splitters.insert(tile, splitter);
            return;
        }
        self.directions.insert(tile, direction);
        if kind == BuildingKind::Tunnel {
            self.tunnels.insert(tile);
        }
    }

    /// Returns items that no longer have a place since a tunnel changed.
    pub(crate) fn take_homeless(&mut self) -> Vec<ItemId> {
        std::mem::take(&mut self.homeless)
    }

    /// Removes a belt, tunnel end or splitter and returns the items that were on it.
    pub(crate) fn remove(&mut self, tile: TilePos) -> Vec<ItemId> {
        self.directions.remove(&tile);
        self.tunnels.remove(&tile);
        self.splitters.remove(&tile);
        let items = self.unsorted_items().remove(&(tile, None));
        let items = items.unwrap_or_default();
        items.into_iter().flatten().map(|(_, item)| item).collect()
    }

    /// Puts an item in the middle of a belt. Returns whether there was room.
    pub(crate) fn place(&mut self, tile: TilePos, item: ItemId) -> bool {
        Lane::BOTH
            .into_iter()
            .any(|lane| self.place_on_lane(tile, lane, item))
    }

    /// Puts an item that arrives from the side on the far lane of a belt.
    pub(crate) fn drop_from_side(
        &mut self,
        tile: TilePos,
        movement: Direction,
        item: ItemId,
    ) -> bool {
        let Some(&direction) = self.directions.get(&tile) else {
            return false;
        };
        let lane = if movement == direction.counterclockwise() {
            Lane::Left
        } else {
            Lane::Right
        };
        self.place_on_lane(tile, lane, item)
    }

    fn place_on_lane(&mut self, tile: TilePos, lane: Lane, item: ItemId) -> bool {
        self.rebuild_lines();
        let Some(&(line, segment)) = self.locations.get(&tile) else {
            return false;
        };
        let position = segment as i32 * UNITS_PER_TILE + UNITS_PER_TILE / 2;
        self.lines[line].lanes[lane as usize].insert(position, item)
    }

    /// Takes an item that fulfills a condition from a belt.
    pub(crate) fn take(
        &mut self,
        tile: TilePos,
        wanted: impl Fn(ItemId) -> bool,
    ) -> Option<ItemId> {
        self.rebuild_lines();
        let &(line, segment) = self.locations.get(&tile)?;
        let start = segment as i32 * UNITS_PER_TILE;
        let lanes = &mut self.lines[line].lanes;
        lanes
            .iter_mut()
            .find_map(|lane| lane.take(start..start + UNITS_PER_TILE, &wanted))
    }

    /// Moves all items by one tick.
    pub(crate) fn advance(&mut self) {
        self.rebuild_lines();
        for line in &mut self.lines {
            let length = line.segments.len() as i32 * UNITS_PER_TILE;
            for lane in &mut line.lanes {
                if line.output == Output::Loop {
                    lane.rotate(length);
                } else {
                    lane.advance();
                }
            }
        }
        self.merge_from_sides();
        self.split();
    }

    /// Lets splitters pass on the items that have reached them.
    fn split(&mut self) {
        for index in 0..self.lines.len() {
            let Output::Splitter(tile) = self.lines[index].output else {
                continue;
            };
            let Some(splitter) = self.splitters.get(&tile).cloned() else {
                continue;
            };
            let outputs = splitter.output_directions();
            for lane in Lane::BOTH {
                let lane = lane as usize;
                let Some(item) = self.lines[index].lanes[lane].item_at_end() else {
                    continue;
                };
                let first = splitter.next_output[lane];
                let used = (first..first + outputs.len())
                    .map(|output| output % outputs.len())
                    .find(|&output| self.leave_splitter(tile, outputs[output], lane, item));
                if let Some(used) = used {
                    self.lines[index].lanes[lane].remove_first();
                    if let Some(splitter) = self.splitters.get_mut(&tile) {
                        splitter.next_output[lane] = (used + 1) % outputs.len();
                    }
                }
            }
        }
    }

    /// Puts an item at the start of the belt that leads away from a splitter.
    fn leave_splitter(
        &mut self,
        splitter: TilePos,
        direction: Direction,
        lane: usize,
        item: ItemId,
    ) -> bool {
        let target = splitter.neighbor(direction);
        if !self.is_fed_by_splitter(target) || self.directions.get(&target) != Some(&direction) {
            return false;
        }
        let Some(&(line, segment)) = self.locations.get(&target) else {
            return false;
        };
        let position = (segment as i32 + 1) * UNITS_PER_TILE - BELT_SPEED;
        self.lines[line].lanes[lane].insert(position, item)
    }

    /// Whether the belt on a tile starts at a splitter.
    fn is_fed_by_splitter(&self, tile: TilePos) -> bool {
        let Some(&direction) = self.directions.get(&tile) else {
            return false;
        };
        let splitter = self.splitters.get(&tile.neighbor(direction.opposite()));
        splitter.is_some_and(|splitter| splitter.output_directions().contains(&direction))
            && !matches!(self.tunnel_ends.get(&tile), Some(TunnelEnd::Exit(_)))
    }

    /// Hands items at the end of a line over to the line they merge into.
    fn merge_from_sides(&mut self) {
        for index in 0..self.lines.len() {
            let Output::Side {
                line,
                lane,
                positions,
            } = self.lines[index].output
            else {
                continue;
            };
            for (source, position) in positions.into_iter().enumerate() {
                let Some(item) = self.lines[index].lanes[source].item_at_end() else {
                    continue;
                };
                // A line may merge into itself, so the item leaves only after it has arrived.
                if line == index && lane as usize == source {
                    let own_lane = &mut self.lines[index].lanes[source];
                    own_lane.remove_first();
                    if !own_lane.insert(position, item) {
                        own_lane.push_front_at_end(item);
                    }
                } else if self.lines[line].lanes[lane as usize].insert(position, item) {
                    self.lines[index].lanes[source].remove_first();
                }
            }
        }
    }

    /// Takes the lines apart so that belts can change, and returns the items by tile.
    fn unsorted_items(&mut self) -> &mut BTreeMap<TileKey, TileItems> {
        if self.unsorted.is_none() {
            let mut by_tile: BTreeMap<TileKey, TileItems> = BTreeMap::new();
            for entry in self.items() {
                let key = (entry.tile, entry.is_hidden.then_some(entry.direction));
                by_tile.entry(key).or_default()[entry.lane as usize]
                    .push((entry.offset, entry.item));
            }
            self.lines.clear();
            self.locations.clear();
            self.unsorted = Some(by_tile);
        }
        self.unsorted.get_or_insert_default()
    }

    /// Joins belts into lines again after they have changed.
    fn rebuild_lines(&mut self) {
        let Some(mut items) = self.unsorted.take() else {
            return;
        };
        self.pair_tunnels();
        let line_ends = self
            .directions
            .keys()
            .filter(|tile| self.next_in_line(**tile).is_none());
        for end in line_ends.copied().collect::<Vec<_>>() {
            self.add_line(end, &mut items);
        }
        // Belts that are left over have no end, so they form circles.
        for tile in self.directions.keys().copied().collect::<Vec<_>>() {
            if !self.locations.contains_key(&tile) {
                self.add_line(tile, &mut items);
            }
        }
        for index in 0..self.lines.len() {
            self.lines[index].output = self.find_output(index);
        }
        let left_over = items.into_values().flatten().flatten();
        self.homeless.extend(left_over.map(|(_, item)| item));
    }

    /// Decides which tunnel tiles belong together. Tunnels that follow each other in
    /// the same direction alternate between entrance and exit.
    fn pair_tunnels(&mut self) {
        self.tunnel_ends.clear();
        let mut upstream_first: Vec<(i32, TilePos, Direction)> = self
            .tunnels
            .iter()
            .map(|&tile| {
                let direction = self.directions[&tile];
                let progress = match direction {
                    Direction::North => tile.y,
                    Direction::East => tile.x,
                    Direction::South => -tile.y,
                    Direction::West => -tile.x,
                };
                (progress, tile, direction)
            })
            .collect();
        upstream_first.sort_unstable();
        for (_, tile, direction) in upstream_first {
            if self.tunnel_ends.contains_key(&tile) {
                continue;
            }
            let mut ahead = tile;
            let exit = (0..TUNNEL_REACH).find_map(|_| {
                ahead = ahead.neighbor(direction);
                let fits = self.tunnels.contains(&ahead)
                    && self.directions.get(&ahead) == Some(&direction);
                fits.then_some(ahead)
            });
            self.tunnel_ends.insert(tile, TunnelEnd::Entrance(exit));
            if let Some(exit) = exit {
                self.tunnel_ends.insert(exit, TunnelEnd::Exit(tile));
            }
        }
    }

    /// Collects the line that ends with the given belt.
    fn add_line(&mut self, end: TilePos, items: &mut BTreeMap<TileKey, TileItems>) {
        let index = self.lines.len();
        let mut line = Line {
            segments: Vec::new(),
            lanes: Default::default(),
            output: Output::Blocked,
        };
        let mut next = Some(end);
        while let Some(tile) = next.filter(|tile| !self.locations.contains_key(tile)) {
            let feeder = self.main_feeder(tile);
            let direction = self.directions[&tile];
            self.locations.insert(tile, (index, line.segments.len()));
            let segment = Segment {
                tile,
                entry: feeder.map_or(direction, |feeder| self.directions[&feeder]),
                direction,
                is_hidden: false,
            };
            line.push(segment, items);
            if let Some(TunnelEnd::Exit(entrance)) = self.tunnel_ends.get(&tile) {
                let mut below = tile.neighbor(direction.opposite());
                while below != *entrance {
                    let segment = Segment {
                        tile: below,
                        entry: direction,
                        direction,
                        is_hidden: true,
                    };
                    line.push(segment, items);
                    below = below.neighbor(direction.opposite());
                }
            }
            next = feeder;
        }
        self.lines.push(line);
    }

    fn find_output(&self, index: usize) -> Output {
        let end = &self.lines[index].segments[0];
        if self.next_in_line(end.tile).is_some() {
            return Output::Loop;
        }
        if matches!(
            self.tunnel_ends.get(&end.tile),
            Some(TunnelEnd::Entrance(_))
        ) {
            return Output::Blocked;
        }
        let target = end.tile.neighbor(end.direction);
        if let Some(splitter) = self.splitters.get(&target) {
            return if splitter.direction == end.direction {
                Output::Splitter(target)
            } else {
                Output::Blocked
            };
        }
        if self.tunnels.contains(&target) {
            return Output::Blocked;
        }
        let Some(&(line, segment)) = self.locations.get(&target) else {
            return Output::Blocked;
        };
        let target_direction = self.directions[&target];
        // The lane on the far side of the target's direction arrives further back.
        let (front, back) = (UNITS_PER_TILE / 4, UNITS_PER_TILE * 3 / 4);
        let (lane, offsets) = if end.direction == target_direction.clockwise() {
            (Lane::Left, [front, back])
        } else if end.direction == target_direction.counterclockwise() {
            (Lane::Right, [back, front])
        } else {
            return Output::Blocked;
        };
        Output::Side {
            line,
            lane,
            positions: offsets.map(|offset| segment as i32 * UNITS_PER_TILE + offset),
        }
    }

    /// The belt that continues this one with both lanes unchanged.
    fn next_in_line(&self, tile: TilePos) -> Option<TilePos> {
        let next = match self.tunnel_ends.get(&tile) {
            Some(TunnelEnd::Entrance(exit)) => (*exit)?,
            _ => tile.neighbor(*self.directions.get(&tile)?),
        };
        (self.main_feeder(next) == Some(tile)).then_some(next)
    }

    /// The belt whose lanes this one continues: the one behind it, or a single one
    /// from the side, which makes this belt a curve.
    fn main_feeder(&self, tile: TilePos) -> Option<TilePos> {
        let direction = *self.directions.get(&tile)?;
        let feeder_moving = |movement: Direction| {
            let feeder = tile.neighbor(movement.opposite());
            let goes_down = matches!(self.tunnel_ends.get(&feeder), Some(TunnelEnd::Entrance(_)));
            (self.directions.get(&feeder) == Some(&movement) && !goes_down).then_some(feeder)
        };
        match self.tunnel_ends.get(&tile) {
            Some(TunnelEnd::Exit(entrance)) => return Some(*entrance),
            Some(TunnelEnd::Entrance(_)) => return feeder_moving(direction),
            None if self.is_fed_by_splitter(tile) => return None,
            None => {}
        }
        feeder_moving(direction).or_else(|| {
            let from_left = feeder_moving(direction.clockwise());
            let from_right = feeder_moving(direction.counterclockwise());
            from_left.xor(from_right)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::{East, North, South, West};

    const COAL: ItemId = ItemId(2);

    fn belts(tiles: &[(i32, i32, Direction)]) -> Belts {
        let mut belts = Belts::default();
        for &(x, y, direction) in tiles {
            belts.set(BuildingKind::Belt, TilePos::new(x, y), direction);
        }
        belts.rebuild_lines();
        belts
    }

    fn advance(belts: &mut Belts, ticks: u32) {
        for _ in 0..ticks {
            belts.advance();
        }
    }

    /// Places as many items as possible on a tile while the belts run.
    fn feed(belts: &mut Belts, tile: TilePos, item: ItemId, ticks: u32) -> usize {
        let mut placed = 0;
        for _ in 0..ticks {
            placed += usize::from(belts.place(tile, item));
            belts.advance();
        }
        placed
    }

    fn only_item(belts: &Belts) -> BeltItem {
        let items: Vec<_> = belts.items().collect();
        assert_eq!(items.len(), 1);
        items[0]
    }

    #[test]
    fn items_move_at_belt_speed_and_stop_at_the_end() {
        let mut belts = belts(&[(0, 0, East), (1, 0, East)]);
        assert!(belts.place(TilePos::new(0, 0), COAL));
        advance(&mut belts, 10);
        let item = only_item(&belts);
        assert_eq!(item.tile, TilePos::new(0, 0));
        assert_eq!(item.offset, UNITS_PER_TILE / 2 - 10 * BELT_SPEED);
        advance(&mut belts, 1_000);
        let item = only_item(&belts);
        assert_eq!((item.tile, item.offset), (TilePos::new(1, 0), 0));
    }

    #[test]
    fn blocked_items_queue_up_without_gaps() {
        let mut belts = belts(&[(0, 0, East), (1, 0, East), (2, 0, East)]);
        feed(&mut belts, TilePos::new(0, 0), COAL, 1_000);
        for lane in Lane::BOTH {
            let positions: Vec<_> = belts.lines[0].lanes[lane as usize]
                .iter()
                .map(|(position, _)| position)
                .collect();
            let expected: Vec<_> = (0..positions.len() as i32)
                .map(|index| index * ITEM_SPACING)
                .collect();
            assert_eq!(positions, expected);
            // Two full tiles plus the part up to the middle of the first tile.
            assert_eq!(positions.len(), 11);
        }
    }

    #[test]
    fn a_queue_moves_on_when_the_belt_is_extended() {
        let mut belts = belts(&[(0, 0, East), (1, 0, East)]);
        let placed = feed(&mut belts, TilePos::new(0, 0), COAL, 500);
        belts.set(BuildingKind::Belt, TilePos::new(2, 0), East);
        belts.set(BuildingKind::Belt, TilePos::new(3, 0), East);
        advance(&mut belts, 500);
        assert_eq!(belts.items().count(), placed);
        let on_last_tile = belts.items().filter(|item| item.tile.x == 3).count();
        assert_eq!(on_last_tile, 8);
    }

    #[test]
    fn curves_keep_items_on_their_lane() {
        for turn in [North, South] {
            let mut belts = belts(&[(0, 0, East), (1, 0, turn), (1, turn_step(turn), turn)]);
            assert_eq!(belts.lines.len(), 1);
            belts.place(TilePos::new(0, 0), COAL);
            advance(&mut belts, 1_000);
            let item = only_item(&belts);
            assert_eq!(item.tile, TilePos::new(1, turn_step(turn)));
            assert_eq!(item.lane, Lane::Left);
        }
    }

    fn turn_step(direction: Direction) -> i32 {
        TilePos::default().neighbor(direction).y
    }

    #[test]
    fn merging_from_the_side_fills_only_the_near_lane() {
        for (feeder_y, movement, near) in [(1, South, Lane::Left), (-1, North, Lane::Right)] {
            let mut belts = belts(&[
                (0, 0, East),
                (1, 0, East),
                (2, 0, East),
                (1, feeder_y, movement),
            ]);
            let placed = feed(&mut belts, TilePos::new(1, feeder_y), COAL, 1_000);
            let merged: Vec<_> = belts.items().filter(|item| item.tile.y == 0).collect();
            assert!(!merged.is_empty());
            assert!(merged.iter().all(|item| item.lane == near));
            assert_eq!(belts.items().count(), placed);
        }
    }

    #[test]
    fn opposing_belts_block_each_other() {
        let mut belts = belts(&[(0, 0, East), (1, 0, West)]);
        belts.place(TilePos::new(0, 0), COAL);
        advance(&mut belts, 1_000);
        assert_eq!(only_item(&belts).tile, TilePos::new(0, 0));
    }

    #[test]
    fn full_circles_keep_moving() {
        let circle = [(0, 0, East), (1, 0, North), (1, 1, West), (0, 1, South)];
        let mut belts = belts(&circle);
        assert_eq!(belts.lines[0].output, Output::Loop);
        for tick in 0..2_000 {
            let (x, y, _) = circle[tick % circle.len()];
            belts.place(TilePos::new(x, y), COAL);
            belts.advance();
        }
        let count = belts.items().count();
        assert!(count > 24, "{count}");
        let before: Vec<_> = belts.items().collect();
        advance(&mut belts, 1);
        assert_ne!(before, belts.items().collect::<Vec<_>>());
        // One full turn later everything is back in place.
        advance(
            &mut belts,
            4 * UNITS_PER_TILE as u32 / BELT_SPEED as u32 - 1,
        );
        let mut after: Vec<_> = belts.items().collect();
        let sort = |items: &mut Vec<BeltItem>| {
            items.sort_by_key(|item| (item.tile, item.lane, item.offset));
        };
        let mut before = before;
        sort(&mut before);
        sort(&mut after);
        assert_eq!(before, after);
    }

    #[test]
    fn a_belt_can_merge_into_its_own_line() {
        // The line runs around and hits its own side.
        let mut belts = belts(&[
            (-1, 0, East),
            (0, 0, East),
            (1, 0, North),
            (1, 1, West),
            (0, 1, South),
        ]);
        let placed = feed(&mut belts, TilePos::new(-1, 0), COAL, 3_000);
        assert!(placed > 10);
        assert_eq!(belts.items().count(), placed);
    }

    #[test]
    fn removing_a_belt_returns_its_items() {
        let mut belts = belts(&[(0, 0, East), (1, 0, East)]);
        let placed = feed(&mut belts, TilePos::new(0, 0), COAL, 500);
        let removed = belts.remove(TilePos::new(1, 0));
        assert_eq!(removed.len(), 8);
        belts.advance();
        assert_eq!(belts.items().count(), placed - removed.len());
    }

    /// A tunnel from x = 1 to x = 4 with a belt at each side.
    fn tunnel() -> Belts {
        let mut belts = belts(&[(0, 0, East), (5, 0, East)]);
        belts.set(BuildingKind::Tunnel, TilePos::new(1, 0), East);
        belts.set(BuildingKind::Tunnel, TilePos::new(4, 0), East);
        belts.rebuild_lines();
        belts
    }

    #[test]
    fn tunnels_carry_items_below_other_belts() {
        let mut belts = tunnel();
        for y in -1..=1 {
            belts.set(BuildingKind::Belt, TilePos::new(2, y), North);
        }
        let placed = feed(&mut belts, TilePos::new(0, 0), COAL, 200);
        let crossing: Vec<_> = belts.items().filter(|item| item.tile.x == 2).collect();
        assert!(!crossing.is_empty());
        assert!(crossing.iter().all(|item| item.is_hidden));
        advance(&mut belts, 2_000);
        assert_eq!(belts.items().count(), placed);
        let arrived = belts.items().filter(|item| item.tile.x == 5).count();
        assert_eq!(arrived, 8);
    }

    #[test]
    fn removing_a_tunnel_end_returns_the_hidden_items() {
        let mut belts = tunnel();
        let placed = feed(&mut belts, TilePos::new(0, 0), COAL, 1_000);
        let removed = belts.remove(TilePos::new(4, 0));
        belts.advance();
        let hidden = belts.take_homeless();
        // Two tiles between the ends with eight items each.
        assert_eq!(hidden.len(), 16);
        assert_eq!(belts.items().count() + removed.len() + hidden.len(), placed);
    }

    #[test]
    fn tunnels_reach_only_so_far_and_alternate() {
        let mut belts = Belts::default();
        for x in [0, TUNNEL_REACH, TUNNEL_REACH + 1, 2 * TUNNEL_REACH + 2] {
            belts.set(BuildingKind::Tunnel, TilePos::new(x, 0), East);
        }
        belts.rebuild_lines();
        let pairs: Vec<_> = belts.tunnels().map(|(a, b)| (a.x, b.x)).collect();
        assert_eq!(pairs, [(0, TUNNEL_REACH)]);
    }

    #[test]
    fn splitters_share_items_evenly() {
        let mut belts = belts(&[
            (0, 0, East),
            (1, 0, East),
            (3, 0, East),
            (4, 0, East),
            (2, 1, North),
            (2, 2, North),
            (2, -1, South),
            (2, -2, South),
        ]);
        belts.set(BuildingKind::Splitter, TilePos::new(2, 0), East);
        for _ in 0..12 {
            assert!(belts.place(TilePos::new(0, 0), COAL));
            advance(&mut belts, 20);
        }
        advance(&mut belts, 200);
        let count = |x, y| {
            let on_tile = |item: &BeltItem| item.tile == TilePos::new(x, y);
            belts.items().filter(on_tile).count()
        };
        assert_eq!([count(4, 0), count(2, 2), count(2, -2)], [4, 4, 4]);
    }

    #[test]
    fn splitters_use_the_outputs_that_are_free() {
        let mut belts = belts(&[(0, 0, East), (2, 0, East), (1, 1, North)]);
        belts.set(BuildingKind::Splitter, TilePos::new(1, 0), East);
        let placed = feed(&mut belts, TilePos::new(0, 0), COAL, 2_000);
        assert_eq!(belts.items().count(), placed);
        // Both outputs and the tile in front of the splitter are full in the end.
        let outputs = belts.items().filter(|item| item.tile != TilePos::new(0, 0));
        assert!(outputs.count() >= 14);
    }
}
