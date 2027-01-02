//! Measures how long the simulation needs per tick with many items on belts.
//!
//! Run with `cargo run --release -p bandwurm_sim --example belt_benchmark`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use bandwurm_sim::{BuildingKind, Command, Content, Direction, ItemStack, Simulation, TilePos};

const MEASURED_TICKS: u32 = 1_200;

fn main() {
    // 90 flowing rows merge from the side into a collector, 20 circles turn forever.
    let mut belts = Vec::new();
    for row in 0..90 {
        for x in 0..80 {
            belts.push((TilePos::new(x - 90, row - 90), Direction::East));
        }
    }
    for y in -90..90 {
        belts.push((TilePos::new(-10, y), Direction::North));
    }
    for circle in 0..20 {
        let y = circle * 2 - 90;
        for x in 0..40 {
            let (upper, lower) = match x {
                0 => (Direction::South, Direction::East),
                39 => (Direction::West, Direction::North),
                _ => (Direction::West, Direction::East),
            };
            belts.push((TilePos::new(x, y), lower));
            belts.push((TilePos::new(x, y + 1), upper));
        }
    }

    let content = Arc::new(Content::standard());
    let inventory = content
        .items()
        .map(|(item, _)| ItemStack {
            item,
            count: 1_000_000,
        })
        .collect();
    let (ore, _) = content.items().next().expect("there are items");
    let mut simulation = Simulation::with_inventory(1, content, inventory);
    let build: Vec<_> = belts
        .iter()
        .map(|&(origin, direction)| Command::Build {
            kind: BuildingKind::Belt,
            origin,
            direction,
        })
        .collect();
    let start = Instant::now();
    simulation.step(&build);
    println!("{} belts built in {:.1?}", belts.len(), start.elapsed());

    let fill: Vec<_> = belts
        .iter()
        .map(|&(tile, _)| Command::PlaceItem { tile, item: ore })
        .collect();
    for _ in 0..150 {
        simulation.step(&fill);
    }

    println!("{} items on belts", simulation.belts().items().count());
    let mut slowest = Duration::ZERO;
    let start = Instant::now();
    for _ in 0..MEASURED_TICKS {
        let tick = Instant::now();
        simulation.step(&[]);
        slowest = slowest.max(tick.elapsed());
    }
    let average = start.elapsed() / MEASURED_TICKS;
    println!("moving: {average:.1?} per tick on average, {slowest:.1?} at most");

    let start = Instant::now();
    simulation.step(&[Command::Rotate {
        tile: TilePos::new(-90, -90),
    }]);
    println!("tick with one changed belt: {:.1?}", start.elapsed());
}
