//! Turns a running game into text and back.
//!
//! The first line holds a marker, the format version and a checksum. The rest is the
//! game state in RON format.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::{Content, Simulation};

const MARKER: &str = "BandWurm-Spielstand";
/// Increases whenever older saves can no longer be read.
const VERSION: u32 = 4;

/// Why a save cannot be loaded.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum LoadError {
    #[error("this is not a saved game")]
    NotASave,
    #[error("the save has format version {0}, which is not supported")]
    UnsupportedVersion(u32),
    #[error("the save is damaged")]
    Damaged,
    #[error("the save belongs to different items, recipes or technologies")]
    DifferentContent,
}

/// Names that the numeric ids in the save stand for.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Keys {
    items: Vec<String>,
    recipes: Vec<String>,
    technologies: Vec<String>,
}

impl Keys {
    fn of(content: &Content) -> Self {
        Self {
            items: content.item_keys().map(str::to_owned).collect(),
            recipes: content.recipe_keys().map(str::to_owned).collect(),
            technologies: content.technology_keys().map(str::to_owned).collect(),
        }
    }

    /// New entries may follow the known ones, but nothing may have moved.
    fn still_valid_in(&self, current: &Self) -> bool {
        current.items.starts_with(&self.items)
            && current.recipes.starts_with(&self.recipes)
            && current.technologies.starts_with(&self.technologies)
    }
}

#[derive(Serialize)]
struct SaveRef<'a> {
    keys: Keys,
    simulation: &'a Simulation,
}

#[derive(Deserialize)]
struct Save {
    keys: Keys,
    simulation: Simulation,
}

impl Simulation {
    /// Writes the complete state as text.
    pub fn save(&self) -> Result<String, ron::Error> {
        let body = ron::to_string(&SaveRef {
            keys: Keys::of(&self.content),
            simulation: self,
        })?;
        let checksum = checksum(&body);
        Ok(format!("{MARKER} {VERSION} {checksum:016x}\n{body}"))
    }

    /// Restores a state that was written by [`Simulation::save`].
    pub fn load(text: &str, content: Arc<Content>) -> Result<Self, LoadError> {
        let (header, body) = text.split_once('\n').ok_or(LoadError::NotASave)?;
        let mut header = header.trim_end().split(' ');
        if header.next() != Some(MARKER) {
            return Err(LoadError::NotASave);
        }
        let version = header
            .next()
            .and_then(|version| version.parse().ok())
            .ok_or(LoadError::NotASave)?;
        if version != VERSION {
            return Err(LoadError::UnsupportedVersion(version));
        }
        let expected = header
            .next()
            .and_then(|checksum| u64::from_str_radix(checksum, 16).ok());
        if expected != Some(checksum(body)) {
            return Err(LoadError::Damaged);
        }
        let save: Save = ron::from_str(body).map_err(|_| LoadError::Damaged)?;
        if !save.keys.still_valid_in(&Keys::of(&content)) {
            return Err(LoadError::DifferentContent);
        }
        let mut simulation = save.simulation;
        simulation.content = content;
        simulation.buildings.restore_index();
        simulation.belts.restore_index();
        Ok(simulation)
    }
}

/// FNV-1a. Detects damaged files, not deliberate changes.
fn checksum(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}
