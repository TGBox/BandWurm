//! Items, recipes, technologies and costs, read from a data file.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{BuildingKind, Inventory, ItemId, ItemStack, Ore};

const STANDARD_CONTENT: &str = include_str!("../../../assets/data/content.ron");

/// How an item is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize)]
pub enum ItemShape {
    Lump,
    Plate,
    Gear,
    Cable,
    Chip,
    Flask,
    Core,
}

impl ItemShape {
    pub const ALL: [Self; 7] = [
        Self::Lump,
        Self::Plate,
        Self::Gear,
        Self::Cable,
        Self::Chip,
        Self::Flask,
        Self::Core,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDefinition {
    /// Unique name for data files. Never shown to the player.
    pub key: String,
    /// Name shown to the player.
    pub name: String,
    pub shape: ItemShape,
    pub color: (u8, u8, u8),
    /// How long one item burns in a machine. Zero if it does not burn.
    #[serde(default)]
    pub fuel_ticks: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct RecipeId(pub(crate) u16);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Recipe {
    pub key: String,
    /// The building that can use the recipe.
    pub machine: BuildingKind,
    pub ticks: u32,
    pub inputs: Vec<ItemStack>,
    pub outputs: Vec<ItemStack>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct TechnologyId(pub(crate) u16);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Technology {
    pub key: String,
    /// Name shown to the player.
    pub name: String,
    /// Number of units of work until the technology is finished.
    pub units: u32,
    /// How long one lab needs for a unit.
    pub unit_ticks: u32,
    /// Science packs used up per unit.
    pub packs: Vec<ItemStack>,
    /// Technologies that have to be finished first.
    pub requires: Vec<TechnologyId>,
    /// What can be made and built only with this technology.
    pub recipes: Vec<RecipeId>,
    pub buildings: Vec<BuildingKind>,
}

/// Everything about the game that is defined by data instead of code.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Content {
    items: Vec<ItemDefinition>,
    recipes: Vec<Recipe>,
    technologies: Vec<Technology>,
    /// The game is won as soon as this has been made.
    goal: Option<ItemStack>,
    ores: BTreeMap<Ore, ItemId>,
    building_costs: BTreeMap<BuildingKind, Vec<ItemStack>>,
    start_items: Inventory,
}

/// Why a data file cannot be used.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ContentError {
    #[error("line {line}, column {column}: {message}")]
    Syntax {
        line: usize,
        column: usize,
        message: String,
    },
    #[error("{place} uses the unknown item \"{item}\"")]
    UnknownItem { place: String, item: String },
    #[error("the key \"{0}\" is used twice")]
    DuplicateKey(String),
    #[error("the recipe \"{0}\" needs inputs, outputs and a duration")]
    IncompleteRecipe(String),
    #[error("the recipe \"{0}\" belongs to a building that cannot use recipes")]
    WrongMachine(String),
    #[error("the technology \"{technology}\" mentions the unknown name \"{name}\"")]
    UnknownReference { technology: String, name: String },
    #[error("the technology \"{0}\" needs packs, units and a duration")]
    IncompleteTechnology(String),
    #[error("the technology \"{0}\" requires one that is not listed before it")]
    WrongOrder(String),
    #[error("there is no item for the ore {0:?}")]
    MissingOre(Ore),
    #[error("there are no costs for the building {0:?}")]
    MissingCosts(BuildingKind),
}

type Counts = BTreeMap<String, u32>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecipeData {
    key: String,
    machine: BuildingKind,
    ticks: u32,
    inputs: Counts,
    outputs: Counts,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TechnologyData {
    key: String,
    name: String,
    units: u32,
    unit_ticks: u32,
    packs: Counts,
    #[serde(default)]
    requires: Vec<String>,
    #[serde(default)]
    recipes: Vec<String>,
    #[serde(default)]
    buildings: Vec<BuildingKind>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct GoalData {
    item: String,
    count: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ContentData {
    items: Vec<ItemDefinition>,
    recipes: Vec<RecipeData>,
    technologies: Vec<TechnologyData>,
    goal: GoalData,
    ores: BTreeMap<Ore, String>,
    building_costs: BTreeMap<BuildingKind, Counts>,
    start_items: Counts,
}

impl Content {
    /// The content that the game ships with.
    ///
    /// # Panics
    ///
    /// Panics if the built-in file is invalid, which a test rules out.
    pub fn standard() -> Self {
        Self::parse(STANDARD_CONTENT).expect("the built-in content is valid")
    }

    /// Reads and checks a data file in RON format.
    pub fn parse(text: &str) -> Result<Self, ContentError> {
        let data: ContentData = ron::from_str(text).map_err(|error| ContentError::Syntax {
            line: error.span.start.line,
            column: error.span.start.col,
            message: error.code.to_string(),
        })?;
        check_unique(data.items.iter().map(|item| &item.key))?;
        check_unique(data.recipes.iter().map(|recipe| &recipe.key))?;
        check_unique(data.technologies.iter().map(|technology| &technology.key))?;

        let ids: BTreeMap<&str, ItemId> = data
            .items
            .iter()
            .zip(0..)
            .map(|(item, index)| (item.key.as_str(), ItemId(index)))
            .collect();
        let find = |place: &str, key: &str| {
            ids.get(key)
                .copied()
                .ok_or_else(|| ContentError::UnknownItem {
                    place: place.to_owned(),
                    item: key.to_owned(),
                })
        };
        let stacks = |place: &str, counts: &Counts| {
            counts
                .iter()
                .map(|(key, &count)| find(place, key).map(|item| ItemStack { item, count }))
                .collect::<Result<Vec<_>, _>>()
        };

        let mut recipes = Vec::new();
        for recipe in &data.recipes {
            let usable = |counts: &Counts| !counts.is_empty() && counts.values().all(|&n| n > 0);
            if !usable(&recipe.inputs) || !usable(&recipe.outputs) || recipe.ticks == 0 {
                return Err(ContentError::IncompleteRecipe(recipe.key.clone()));
            }
            if !recipe.machine.uses_recipes() {
                return Err(ContentError::WrongMachine(recipe.key.clone()));
            }
            recipes.push(Recipe {
                key: recipe.key.clone(),
                machine: recipe.machine,
                ticks: recipe.ticks,
                inputs: stacks(&recipe.key, &recipe.inputs)?,
                outputs: stacks(&recipe.key, &recipe.outputs)?,
            });
        }
        let mut technologies: Vec<Technology> = Vec::new();
        for technology in &data.technologies {
            let key = &technology.key;
            let packs = stacks(key, &technology.packs)?;
            if packs.is_empty() || technology.units == 0 || technology.unit_ticks == 0 {
                return Err(ContentError::IncompleteTechnology(key.clone()));
            }
            let unknown = |name: &String| ContentError::UnknownReference {
                technology: key.clone(),
                name: name.clone(),
            };
            let mut requires = Vec::new();
            for name in &technology.requires {
                if !data.technologies.iter().any(|other| other.key == *name) {
                    return Err(unknown(name));
                }
                // Looking only at earlier ones rules out circles.
                let index = (0..)
                    .zip(&technologies)
                    .find(|(_, earlier)| earlier.key == *name)
                    .map(|(index, _)| TechnologyId(index));
                requires.push(index.ok_or_else(|| ContentError::WrongOrder(key.clone()))?);
            }
            let mut unlocked = Vec::new();
            for name in &technology.recipes {
                let index = (0..)
                    .zip(&recipes)
                    .find(|(_, recipe)| recipe.key == *name)
                    .map(|(index, _)| RecipeId(index));
                unlocked.push(index.ok_or_else(|| unknown(name))?);
            }
            technologies.push(Technology {
                key: key.clone(),
                name: technology.name.clone(),
                units: technology.units,
                unit_ticks: technology.unit_ticks,
                packs,
                requires,
                recipes: unlocked,
                buildings: technology.buildings.clone(),
            });
        }
        let goal = ItemStack {
            item: find("goal", &data.goal.item)?,
            count: data.goal.count,
        };
        let mut ores = BTreeMap::new();
        for ore in Ore::ALL {
            let key = data.ores.get(&ore).ok_or(ContentError::MissingOre(ore))?;
            ores.insert(ore, find("ores", key)?);
        }
        let mut building_costs = BTreeMap::new();
        for kind in BuildingKind::ALL {
            let costs = data
                .building_costs
                .get(&kind)
                .ok_or(ContentError::MissingCosts(kind))?;
            building_costs.insert(kind, stacks("building_costs", costs)?);
        }
        let start_items = stacks("start_items", &data.start_items)?
            .into_iter()
            .collect();
        Ok(Self {
            items: data.items,
            recipes,
            technologies,
            goal: Some(goal),
            ores,
            building_costs,
            start_items,
        })
    }

    pub fn items(&self) -> impl Iterator<Item = (ItemId, &ItemDefinition)> {
        (0..).map(ItemId).zip(&self.items)
    }

    pub(crate) fn item_keys(&self) -> impl Iterator<Item = &str> {
        self.items.iter().map(|item| item.key.as_str())
    }

    pub(crate) fn recipe_keys(&self) -> impl Iterator<Item = &str> {
        self.recipes.iter().map(|recipe| recipe.key.as_str())
    }

    pub fn item(&self, id: ItemId) -> &ItemDefinition {
        &self.items[usize::from(id.0)]
    }

    pub fn item_by_key(&self, key: &str) -> Option<ItemId> {
        self.items()
            .find(|(_, item)| item.key == key)
            .map(|(id, _)| id)
    }

    /// All recipes of a building, in the order of the data file.
    pub fn recipes_for(&self, machine: BuildingKind) -> impl Iterator<Item = (RecipeId, &Recipe)> {
        (0..)
            .map(RecipeId)
            .zip(&self.recipes)
            .filter(move |(_, recipe)| recipe.machine == machine)
    }

    pub fn recipe(&self, id: RecipeId) -> &Recipe {
        &self.recipes[usize::from(id.0)]
    }

    pub fn technologies(&self) -> impl Iterator<Item = (TechnologyId, &Technology)> {
        (0..).map(TechnologyId).zip(&self.technologies)
    }

    pub fn technology(&self, id: TechnologyId) -> &Technology {
        &self.technologies[usize::from(id.0)]
    }

    pub(crate) fn technology_keys(&self) -> impl Iterator<Item = &str> {
        self.technologies
            .iter()
            .map(|technology| technology.key.as_str())
    }

    /// Whether labs can use the item.
    pub fn is_science_pack(&self, item: ItemId) -> bool {
        let mut packs = self.technologies.iter().flat_map(|t| &t.packs);
        packs.any(|stack| stack.item == item)
    }

    /// What has to be made to win the game.
    pub fn goal(&self) -> Option<ItemStack> {
        self.goal
    }

    pub fn ore_item(&self, ore: Ore) -> ItemId {
        self.ores[&ore]
    }

    pub fn building_cost(&self, kind: BuildingKind) -> &[ItemStack] {
        &self.building_costs[&kind]
    }

    /// What the player carries at the start of a game.
    pub fn start_items(&self) -> &Inventory {
        &self.start_items
    }
}

fn check_unique<'a>(keys: impl Iterator<Item = &'a String>) -> Result<(), ContentError> {
    let mut seen = std::collections::BTreeSet::new();
    for key in keys {
        if !seen.insert(key) {
            return Err(ContentError::DuplicateKey(key.clone()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error_after_replacing(old: &str, new: &str) -> ContentError {
        assert!(STANDARD_CONTENT.contains(old), "{old} not found");
        Content::parse(&STANDARD_CONTENT.replacen(old, new, 1)).expect_err("invalid content")
    }

    #[test]
    fn standard_content_is_valid() {
        let content = Content::parse(STANDARD_CONTENT).expect("valid content");
        let gear = content.item_by_key("gear").expect("gear exists");
        assert_eq!(content.item(gear).name, "Zahnrad");
    }

    #[test]
    fn mistakes_are_reported_with_their_place() {
        assert!(matches!(
            Content::parse("(\n  items: 5,\n)"),
            Err(ContentError::Syntax { line: 2, .. })
        ));
        assert_eq!(
            error_after_replacing("inputs: {\"iron_ore\": 1}", "inputs: {\"iron_or\": 1}"),
            ContentError::UnknownItem {
                place: "iron_plate".into(),
                item: "iron_or".into()
            }
        );
        assert_eq!(
            error_after_replacing("key: \"copper_ore\"", "key: \"iron_ore\""),
            ContentError::DuplicateKey("iron_ore".into())
        );
        assert_eq!(
            error_after_replacing("ticks: 120", "ticks: 0"),
            ContentError::IncompleteRecipe("iron_plate".into())
        );
        assert_eq!(
            error_after_replacing("machine: Furnace", "machine: Belt"),
            ContentError::WrongMachine("iron_plate".into())
        );
        assert_eq!(
            error_after_replacing("recipes: [\"motor\"]", "recipes: [\"moter\"]"),
            ContentError::UnknownReference {
                technology: "motor".into(),
                name: "moter".into()
            }
        );
        assert_eq!(
            error_after_replacing("requires: [\"steel\"]", "requires: [\"motor\"]"),
            ContentError::WrongOrder("science_2".into())
        );
        assert_eq!(
            error_after_replacing("Coal: \"coal\",", ""),
            ContentError::MissingOre(Ore::Coal)
        );
    }
}
