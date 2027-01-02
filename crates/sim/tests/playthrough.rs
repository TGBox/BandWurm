//! Plays a whole game with the standard content, from the start items to the goal.
//!
//! The player carries items between machines instead of building belts. This shows
//! that the start items suffice and that nothing needed is locked forever.

use std::collections::BTreeMap;
use std::sync::Arc;

use bandwurm_sim::{
    BuildingKind, Command, Container, Content, Crafter, Direction, Inventory, ItemId, RecipeId,
    Simulation, Status, TilePos,
};

const SEED: u64 = 1;
const TICKS_BETWEEN_ROUNDS: u32 = 30;
/// Two hours of game time.
const MAX_TICKS: u64 = 2 * 60 * 60 * 60;

const GENERATOR: TilePos = TilePos::new(-2, 0);
const LAB: TilePos = TilePos::new(-3, 2);
const ASSEMBLERS: [TilePos; 3] = [
    TilePos::new(1, 1),
    TilePos::new(1, -3),
    TilePos::new(-3, -3),
];
const FURNACES: [TilePos; 8] = [
    TilePos::new(-10, -9),
    TilePos::new(-8, -9),
    TilePos::new(-6, -9),
    TilePos::new(-4, -9),
    TilePos::new(-10, -6),
    TilePos::new(-8, -6),
    TilePos::new(-6, -6),
    TilePos::new(-4, -6),
];
/// Drills face east and fill the chest next to them.
const DRILLS: [TilePos; 4] = [
    TilePos::new(-3, -17),
    TilePos::new(1, -17),
    TilePos::new(13, 6),
    TilePos::new(-16, 6),
];
const POLES: [TilePos; 7] = [
    TilePos::new(0, 0),
    TilePos::new(0, -7),
    TilePos::new(0, -14),
    TilePos::new(7, 0),
    TilePos::new(13, 3),
    TilePos::new(-7, 0),
    TilePos::new(-13, 3),
];

fn chest_of(drill: TilePos) -> TilePos {
    drill.offset(2, 1)
}

fn build_base(simulation: &mut Simulation) {
    let mut sites = vec![
        (BuildingKind::Generator, GENERATOR),
        (BuildingKind::Lab, LAB),
    ];
    sites.extend(ASSEMBLERS.map(|tile| (BuildingKind::Assembler, tile)));
    sites.extend(FURNACES.map(|tile| (BuildingKind::Furnace, tile)));
    sites.extend(POLES.map(|tile| (BuildingKind::Pole, tile)));
    sites.extend(DRILLS.map(|tile| (BuildingKind::Drill, tile)));
    sites.extend(DRILLS.map(|tile| (BuildingKind::Chest, chest_of(tile))));
    for (kind, origin) in sites {
        assert_eq!(simulation.check_placement(kind, origin), Ok(()), "{kind:?}");
        simulation.step(&[Command::Build {
            kind,
            origin,
            direction: Direction::East,
        }]);
    }
}

/// Works out which recipes have to run to get certain items.
struct Plan<'a> {
    content: &'a Content,
    /// Items that are not yet set aside for something.
    free: Inventory,
    /// Recipes to run. Ingredients come before the things made from them.
    wanted: Vec<RecipeId>,
}

impl Plan<'_> {
    fn require(&mut self, item: ItemId, count: u32) {
        let available = self.free.count(item);
        let used = available.min(count);
        self.free = self
            .free
            .iter()
            .map(|mut stack| {
                if stack.item == item {
                    stack.count -= used;
                }
                stack
            })
            .collect();
        let missing = count - used;
        let maker = [BuildingKind::Furnace, BuildingKind::Assembler]
            .into_iter()
            .flat_map(|machine| self.content.recipes_for(machine))
            .find(|(_, recipe)| recipe.outputs.iter().any(|output| output.item == item));
        let Some((id, recipe)) = maker.filter(|_| missing > 0) else {
            return;
        };
        let runs = missing.div_ceil(recipe.outputs[0].count);
        for input in &recipe.inputs {
            self.require(input.item, input.count * runs);
        }
        if !self.wanted.contains(&id) {
            self.wanted.push(id);
        }
    }
}

fn crafter_at(simulation: &Simulation, tile: TilePos) -> Option<&Crafter> {
    let (id, _) = simulation.buildings().with_id_at(tile)?;
    match simulation.production().container(id)? {
        Container::Crafter(crafter) => Some(crafter),
        _ => None,
    }
}

/// Collects everything, then hands out fuel, packs and ingredients.
fn play_round(simulation: &mut Simulation, content: &Content) {
    let coal = content.item_by_key("coal").expect("known item");
    let chests = DRILLS.map(chest_of);
    let machines = ASSEMBLERS.iter().chain(&FURNACES).chain(&chests);
    let collect: Vec<_> = machines.map(|&tile| Command::Collect { tile }).collect();
    simulation.step(&collect);

    let mut commands = Vec::new();
    for tile in FURNACES.into_iter().chain([GENERATOR]) {
        commands.extend([Command::PlaceItem { tile, item: coal }; 2]);
    }

    let research = simulation.research();
    let next = content
        .technologies()
        .find(|(id, _)| research.is_available(content, *id));
    let mut plan = Plan {
        content,
        free: simulation.inventory().clone(),
        wanted: Vec::new(),
    };
    if let Some((id, technology)) = next {
        commands.push(Command::Research { technology: id });
        let open_units = technology.units - research.finished_units(id);
        for pack in &technology.packs {
            plan.require(pack.item, pack.count * open_units);
            let pack = Command::PlaceItem {
                tile: LAB,
                item: pack.item,
            };
            commands.extend([pack; 2]);
        }
    } else if let Some(goal) = content.goal() {
        // Those already made are in the inventory.
        plan.require(goal.item, goal.count);
    }

    // Hand out ingredients for the most advanced recipes first.
    let mut stock: BTreeMap<ItemId, u32> = simulation
        .inventory()
        .iter()
        .map(|stack| (stack.item, stack.count))
        .collect();
    for (number, &tile) in ASSEMBLERS.iter().chain(&FURNACES).enumerate() {
        let Some(crafter) = crafter_at(simulation, tile) else {
            continue;
        };
        // Changing the recipe would throw away the progress of a running machine.
        if simulation.status(tile) == Some(Status::Working) {
            continue;
        }
        let kind = if ASSEMBLERS.contains(&tile) {
            BuildingKind::Assembler
        } else {
            BuildingKind::Furnace
        };
        let possible: Vec<_> = plan
            .wanted
            .iter()
            .rev()
            .map(|id| (*id, content.recipe(*id)))
            .filter(|(id, recipe)| {
                let is_free = crafter.inputs().is_empty() || crafter.recipe() == Some(*id);
                let has_all = recipe
                    .inputs
                    .iter()
                    .all(|input| stock.get(&input.item) >= Some(&input.count));
                recipe.machine == kind && is_free && has_all
            })
            .collect();
        if possible.is_empty() {
            continue;
        }
        let (id, recipe) = possible[number % possible.len()];
        if kind == BuildingKind::Assembler {
            commands.push(Command::SetRecipe {
                tile,
                recipe: Some(id),
            });
        }
        for input in &recipe.inputs {
            let item = input.item;
            let put = Command::PlaceItem { tile, item };
            commands.extend(vec![put; input.count as usize]);
            stock.entry(item).and_modify(|count| *count -= input.count);
        }
    }
    simulation.step(&commands);
}

#[test]
fn the_goal_can_be_reached_from_the_start_items() {
    let content = Arc::new(Content::standard());
    let mut simulation = Simulation::new(SEED, content.clone());
    build_base(&mut simulation);
    while simulation.won_at().is_none() {
        assert!(
            simulation.tick() < MAX_TICKS,
            "stuck after {} technologies with {:?}",
            simulation.research().completed_count(),
            named(&content, simulation.inventory())
        );
        play_round(&mut simulation, &content);
        for _ in 0..TICKS_BETWEEN_ROUNDS {
            simulation.step(&[]);
        }
    }
    let goal = content.goal().expect("there is a goal");
    assert!(simulation.statistics().produced(goal.item) >= goal.count);
    println!("won after {} minutes", simulation.tick() / 3_600);
}

fn named<'a>(content: &'a Content, items: &Inventory) -> BTreeMap<&'a str, u32> {
    items
        .iter()
        .map(|stack| (content.item(stack.item).key.as_str(), stack.count))
        .collect()
}
