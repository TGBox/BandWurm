//! Progress of technologies and what they unlock.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{BuildingKind, Content, RecipeId, TechnologyId};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
struct Units {
    /// Includes the units that labs are still working on.
    started: u32,
    finished: u32,
}

/// Which technologies are finished and which one the labs work on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Research {
    current: Option<TechnologyId>,
    units: BTreeMap<TechnologyId, Units>,
    completed: BTreeSet<TechnologyId>,
}

impl Research {
    pub fn current(&self) -> Option<TechnologyId> {
        self.current
    }

    pub fn is_completed(&self, technology: TechnologyId) -> bool {
        self.completed.contains(&technology)
    }

    /// Number of finished technologies.
    pub fn completed_count(&self) -> usize {
        self.completed.len()
    }

    /// Finished units of work for a technology.
    pub fn finished_units(&self, technology: TechnologyId) -> u32 {
        self.units
            .get(&technology)
            .map_or(0, |units| units.finished)
    }

    /// Whether everything that the technology builds on is finished.
    pub fn is_available(&self, content: &Content, technology: TechnologyId) -> bool {
        let required = &content.technology(technology).requires;
        !self.is_completed(technology) && required.iter().all(|id| self.is_completed(*id))
    }

    pub fn is_recipe_unlocked(&self, content: &Content, recipe: RecipeId) -> bool {
        content
            .technologies()
            .all(|(id, technology)| !technology.recipes.contains(&recipe) || self.is_completed(id))
    }

    pub fn is_building_unlocked(&self, content: &Content, kind: BuildingKind) -> bool {
        content
            .technologies()
            .all(|(id, technology)| !technology.buildings.contains(&kind) || self.is_completed(id))
    }

    pub(crate) fn select(&mut self, content: &Content, technology: TechnologyId) {
        if self.is_available(content, technology) {
            self.current = Some(technology);
        }
    }

    /// The technology for which another unit of work is needed.
    pub(crate) fn open_work(&self, content: &Content) -> Option<TechnologyId> {
        let current = self.current?;
        let started = self.units.get(&current).map_or(0, |units| units.started);
        (started < content.technology(current).units).then_some(current)
    }

    pub(crate) fn start_unit(&mut self, technology: TechnologyId) {
        self.units.entry(technology).or_default().started += 1;
    }

    pub(crate) fn cancel_unit(&mut self, technology: TechnologyId) {
        if let Some(units) = self.units.get_mut(&technology) {
            units.started = units.started.saturating_sub(1);
        }
    }

    pub(crate) fn finish_unit(&mut self, content: &Content, technology: TechnologyId) {
        let units = self.units.entry(technology).or_default();
        units.finished += 1;
        if units.finished >= content.technology(technology).units {
            self.completed.insert(technology);
            if self.current == Some(technology) {
                self.current = None;
            }
        }
    }
}
