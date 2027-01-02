use serde::{Deserialize, Serialize};

use super::{Generator, Lab, Status, FULL_SPEED};
use crate::{
    BuildingKind, Content, Inventory, ItemId, ItemStack, Recipe, RecipeId, Research, Statistics,
};

/// Number of items that fit into a chest.
pub const CHEST_CAPACITY: u32 = 400;
/// Crafters store ingredients for this many runs.
const STORED_RUNS: u32 = 2;
/// Crafters stop when their output holds the results of this many runs.
const MAX_FINISHED_RUNS: u32 = 5;
/// Pieces of fuel that fit into a machine.
const MAX_FUEL: u32 = 5;

/// A building that items can be put into.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Container {
    Chest(Inventory),
    Crafter(Crafter),
    Generator(Generator),
    Lab(Lab),
}

impl Container {
    pub(super) fn status(&self, content: &Content, research: &Research) -> Option<Status> {
        match self {
            Self::Chest(_) => None,
            Self::Crafter(crafter) => Some(crafter.status(content)),
            Self::Generator(generator) => Some(generator.status()),
            Self::Lab(lab) => Some(lab.status(content, research)),
        }
    }

    /// Whether the building has use and room for an item.
    pub(super) fn accepts(&self, content: &Content, research: &Research, item: ItemId) -> bool {
        match self {
            Self::Chest(items) => items.total() < CHEST_CAPACITY,
            Self::Crafter(crafter) => crafter.accepts(content, research, item),
            Self::Generator(generator) => generator.accepts(content, item),
            Self::Lab(lab) => lab.accepts(content, item),
        }
    }

    /// Puts an item in if it is accepted.
    pub(super) fn put(&mut self, content: &Content, research: &Research, item: ItemId) -> bool {
        let accepted = self.accepts(content, research, item);
        if accepted {
            match self {
                Self::Chest(items) => items.add(item, 1),
                Self::Crafter(crafter) => crafter.put(content, research, item),
                Self::Generator(generator) => generator.put(item),
                Self::Lab(lab) => lab.put(item),
            }
        }
        accepted
    }

    /// Takes one finished or stored item that fulfills a condition.
    pub(super) fn take(&mut self, wanted: impl Fn(ItemId) -> bool) -> Option<ItemId> {
        let items = self.output_mut()?;
        let item = items.iter().map(|stack| stack.item).find(|i| wanted(*i))?;
        items.take(item, 1).then_some(item)
    }

    pub(super) fn take_output(&mut self) -> Inventory {
        self.output_mut().map(std::mem::take).unwrap_or_default()
    }

    fn output_mut(&mut self) -> Option<&mut Inventory> {
        match self {
            Self::Chest(items) => Some(items),
            Self::Crafter(crafter) => Some(&mut crafter.outputs),
            Self::Generator(_) | Self::Lab(_) => None,
        }
    }

    /// Everything that is left when the building is removed.
    pub(super) fn into_items(self, content: &Content, research: &mut Research) -> Inventory {
        match self {
            Self::Chest(items) => items,
            Self::Crafter(mut crafter) => {
                let mut items = crafter.set_recipe(content, None);
                items.absorb(crafter.outputs);
                items.absorb(crafter.fuel);
                items
            }
            Self::Generator(generator) => generator.into_items(),
            Self::Lab(lab) => lab.into_items(content, research),
        }
    }
}

/// A machine that turns items into others.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Crafter {
    kind: BuildingKind,
    recipe: Option<RecipeId>,
    inputs: Inventory,
    outputs: Inventory,
    fuel: Inventory,
    /// Ticks for which the fuel that is already burning lasts.
    heat: u32,
    /// Work done on the current run. `None` between runs.
    progress: Option<u32>,
}

impl Crafter {
    pub(super) fn new(kind: BuildingKind) -> Self {
        Self {
            kind,
            recipe: None,
            inputs: Inventory::default(),
            outputs: Inventory::default(),
            fuel: Inventory::default(),
            heat: 0,
            progress: None,
        }
    }

    pub fn recipe(&self) -> Option<RecipeId> {
        self.recipe
    }

    pub fn inputs(&self) -> &Inventory {
        &self.inputs
    }

    pub fn outputs(&self) -> &Inventory {
        &self.outputs
    }

    pub fn fuel(&self) -> &Inventory {
        &self.fuel
    }

    /// Progress of the current run from 0.0 to 1.0, for drawing.
    pub fn progress(&self, content: &Content) -> f32 {
        let (Some(progress), Some(recipe)) = (self.progress, self.recipe) else {
            return 0.0;
        };
        progress as f32 / work_needed(content.recipe(recipe)) as f32
    }

    /// Whether the machine burns fuel.
    pub fn needs_fuel(&self) -> bool {
        self.kind == BuildingKind::Furnace
    }

    /// Whether the machine picks its recipe by the first ingredient it receives.
    fn chooses_recipe(&self) -> bool {
        self.kind == BuildingKind::Furnace
    }

    fn status(&self, content: &Content) -> Status {
        let Some(recipe) = self.recipe.map(|id| content.recipe(id)) else {
            return if self.chooses_recipe() {
                Status::MissingItems
            } else {
                Status::NoRecipe
            };
        };
        if self.progress.is_none() {
            if self.is_output_full(recipe) {
                return Status::OutputFull;
            }
            if !self.inputs.contains_all(&recipe.inputs) {
                return Status::MissingItems;
            }
        }
        if self.needs_fuel() && self.heat == 0 && self.fuel.is_empty() {
            return Status::NoFuel;
        }
        Status::Working
    }

    fn accepts(&self, content: &Content, research: &Research, item: ItemId) -> bool {
        if self.needs_fuel() && content.item(item).fuel_ticks > 0 {
            return self.fuel.total() < MAX_FUEL;
        }
        let recipe = self.recipe.map(|id| content.recipe(id));
        if let Some(needed) = recipe.and_then(|recipe| needed_count(recipe, item)) {
            return self.inputs.count(item) < needed * STORED_RUNS;
        }
        self.can_switch_recipe() && self.recipe_using(content, research, item).is_some()
    }

    fn put(&mut self, content: &Content, research: &Research, item: ItemId) {
        if self.needs_fuel() && content.item(item).fuel_ticks > 0 {
            self.fuel.add(item, 1);
            return;
        }
        let recipe = self.recipe.map(|id| content.recipe(id));
        if recipe
            .and_then(|recipe| needed_count(recipe, item))
            .is_none()
        {
            self.recipe = self.recipe_using(content, research, item);
        }
        self.inputs.add(item, 1);
    }

    fn can_switch_recipe(&self) -> bool {
        self.chooses_recipe() && self.inputs.is_empty() && self.progress.is_none()
    }

    fn recipe_using(
        &self,
        content: &Content,
        research: &Research,
        item: ItemId,
    ) -> Option<RecipeId> {
        content
            .recipes_for(self.kind)
            .find(|(id, recipe)| {
                needed_count(recipe, item).is_some() && research.is_recipe_unlocked(content, *id)
            })
            .map(|(id, _)| id)
    }

    /// Changes the recipe and returns unused ingredients, including those of an
    /// unfinished run.
    pub(super) fn set_recipe(&mut self, content: &Content, recipe: Option<RecipeId>) -> Inventory {
        if recipe == self.recipe || recipe.is_some_and(|id| content.recipe(id).machine != self.kind)
        {
            return Inventory::default();
        }
        let mut unused = std::mem::take(&mut self.inputs);
        if let (Some(_), Some(old)) = (self.progress.take(), self.recipe) {
            unused.absorb(content.recipe(old).inputs.iter().copied().collect());
        }
        self.recipe = recipe;
        unused
    }

    fn is_output_full(&self, recipe: &Recipe) -> bool {
        recipe
            .outputs
            .iter()
            .any(|stack| self.outputs.count(stack.item) >= stack.count * MAX_FINISHED_RUNS)
    }

    /// Works for one tick. Machines that burn fuel do not depend on electricity.
    pub(super) fn advance(&mut self, content: &Content, statistics: &mut Statistics, speed: u32) {
        let speed = if self.needs_fuel() { FULL_SPEED } else { speed };
        let Some(recipe) = self.recipe.map(|id| content.recipe(id)) else {
            return;
        };
        if self.progress.is_none() {
            let can_start =
                !self.is_output_full(recipe) && self.inputs.contains_all(&recipe.inputs);
            if !can_start || speed == 0 || !self.heat_up(content, statistics) {
                return;
            }
            self.inputs.take_all(&recipe.inputs);
            for stack in &recipe.inputs {
                statistics.record_consumption(*stack);
            }
            self.progress = Some(0);
        }
        if !self.heat_up(content, statistics) {
            return;
        }
        if self.needs_fuel() {
            self.heat -= 1;
        }
        let progress = self.progress.unwrap_or(0) + speed;
        if progress < work_needed(recipe) {
            self.progress = Some(progress);
            return;
        }
        self.progress = None;
        for stack in &recipe.outputs {
            self.outputs.add(stack.item, stack.count);
            statistics.record_production(*stack);
        }
    }

    /// Burns the next piece of fuel if necessary. Returns whether the machine can run.
    fn heat_up(&mut self, content: &Content, statistics: &mut Statistics) -> bool {
        if !self.needs_fuel() || self.heat > 0 {
            return true;
        }
        let Some(fuel) = self.fuel.iter().next() else {
            return false;
        };
        self.fuel.take(fuel.item, 1);
        statistics.record_consumption(ItemStack {
            item: fuel.item,
            count: 1,
        });
        self.heat = content.item(fuel.item).fuel_ticks;
        true
    }
}

fn work_needed(recipe: &Recipe) -> u32 {
    recipe.ticks * FULL_SPEED
}

fn needed_count(recipe: &Recipe, item: ItemId) -> Option<u32> {
    let stack = recipe.inputs.iter().find(|stack| stack.item == item)?;
    Some(stack.count)
}
