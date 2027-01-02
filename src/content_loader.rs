//! Finds and reads the data file with items and recipes.

use std::path::PathBuf;

use bandwurm_sim::{BuildingKind, Content, ContentError, Ore};

const CONTENT_PATH: &str = "assets/data/content.ron";

/// Reads the content next to the program or in the working directory. Without such a
/// file the built-in content is used. Errors are messages for the player.
pub fn load_content() -> Result<Content, String> {
    let beside_program = std::env::current_exe()
        .ok()
        .and_then(|program| Some(program.parent()?.join(CONTENT_PATH)));
    let candidates = beside_program
        .into_iter()
        .chain([PathBuf::from(CONTENT_PATH)]);
    let Some(path) = candidates.into_iter().find(|path| path.is_file()) else {
        return Ok(Content::standard());
    };
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("{} ist nicht lesbar: {error}", path.display()))?;
    Content::parse(&text)
        .map_err(|error| format!("Fehler in {}:\n{}", path.display(), explain(&error)))
}

fn explain(error: &ContentError) -> String {
    match error {
        ContentError::Syntax {
            line,
            column,
            message,
        } => format!("Zeile {line}, Spalte {column}: {message}"),
        ContentError::UnknownItem { place, item } => {
            format!("„{place}“ verwendet den unbekannten Gegenstand „{item}“.")
        }
        ContentError::DuplicateKey(key) => format!("Der Schlüssel „{key}“ kommt doppelt vor."),
        ContentError::IncompleteRecipe(key) => {
            format!("Dem Rezept „{key}“ fehlen Zutaten, Ergebnisse oder die Dauer.")
        }
        ContentError::WrongMachine(key) => {
            format!("Das Rezept „{key}“ gehört zu einem Gebäude ohne Rezepte.")
        }
        ContentError::UnknownReference { technology, name } => {
            format!("Die Technologie „{technology}“ nennt den unbekannten Namen „{name}“.")
        }
        ContentError::IncompleteTechnology(key) => {
            format!("Der Technologie „{key}“ fehlen Pakete, Einheiten oder die Dauer.")
        }
        ContentError::WrongOrder(key) => {
            format!("Die Technologie „{key}“ muss nach ihren Voraussetzungen stehen.")
        }
        ContentError::MissingOre(ore) => {
            let name = match ore {
                Ore::Iron => "Eisen",
                Ore::Copper => "Kupfer",
                Ore::Coal => "Kohle",
            };
            format!("Für das Vorkommen „{name}“ ist kein Gegenstand angegeben.")
        }
        ContentError::MissingCosts(kind) => {
            format!(
                "Für das Gebäude „{}“ fehlen die Baukosten.",
                building_name(*kind)
            )
        }
    }
}

pub fn building_name(kind: BuildingKind) -> &'static str {
    match kind {
        BuildingKind::Belt => "Förderband",
        BuildingKind::Inserter => "Greifer",
        BuildingKind::Drill => "Bohrer",
        BuildingKind::Furnace => "Ofen",
        BuildingKind::Assembler => "Montagemaschine",
        BuildingKind::Chest => "Kiste",
        BuildingKind::Pole => "Strommast",
        BuildingKind::Generator => "Generator",
        BuildingKind::Lab => "Labor",
        BuildingKind::Splitter => "Verteiler",
        BuildingKind::Tunnel => "Tunnelband",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistakes_are_explained_in_german() {
        let error = Content::parse("(\n  items: 5,\n)").expect_err("invalid content");
        assert!(explain(&error).starts_with("Zeile 2, Spalte"));
    }
}
