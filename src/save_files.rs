//! Stores games on disk.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use bandwurm_sim::{Content, LoadError, Simulation};

/// The saves that exist side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveSlot {
    /// Written when the player asks for it.
    Manual,
    /// Written regularly and when the game ends.
    Automatic,
}

impl SaveSlot {
    fn path_in(self, folder: &Path) -> PathBuf {
        folder.join(match self {
            Self::Manual => "spielstand.ron",
            Self::Automatic => "automatisch.ron",
        })
    }
}

/// The folder for saves of this user.
pub fn save_folder() -> PathBuf {
    let variable = |name| std::env::var_os(name).map(PathBuf::from);
    variable("APPDATA")
        .or_else(|| variable("XDG_DATA_HOME"))
        .or_else(|| variable("HOME").map(|home| home.join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("BandWurm")
}

/// When a slot was last written, or `None` if it is empty.
pub fn last_written(folder: &Path, slot: SaveSlot) -> Option<SystemTime> {
    fs::metadata(slot.path_in(folder)).ok()?.modified().ok()
}

/// Writes a game. An interruption leaves the previous save intact.
pub fn write(folder: &Path, slot: SaveSlot, simulation: &Simulation) -> Result<(), String> {
    let text = simulation
        .save()
        .map_err(|error| format!("Der Spielstand lässt sich nicht erzeugen: {error}"))?;
    replace_file(folder, &slot.path_in(folder), &text)
        .map_err(|error| format!("Speichern fehlgeschlagen: {error}"))
}

fn replace_file(folder: &Path, path: &Path, text: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let new = path.with_extension("neu");
    let mut file = fs::File::create(&new)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    drop(file);
    if path.exists() {
        fs::rename(path, backup_path(path))?;
    }
    fs::rename(&new, path)
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("alt")
}

/// Reads a game. If the file is missing or damaged, the one before it is used.
pub fn read(folder: &Path, slot: SaveSlot, content: &Arc<Content>) -> Result<Simulation, String> {
    let path = slot.path_in(folder);
    let read_file = |path: &Path| {
        let text = fs::read_to_string(path)
            .map_err(|error| format!("Der Spielstand ist nicht lesbar: {error}"))?;
        Simulation::load(&text, content.clone()).map_err(explain)
    };
    read_file(&path).or_else(|message| read_file(&backup_path(&path)).map_err(|_| message))
}

fn explain(error: LoadError) -> String {
    match error {
        LoadError::NotASave => "Die Datei ist kein Spielstand von BandWurm.".into(),
        LoadError::UnsupportedVersion(version) => {
            format!("Der Spielstand hat das Format {version}, das diese Version nicht lesen kann.")
        }
        LoadError::Damaged => "Der Spielstand ist beschädigt.".into(),
        LoadError::DifferentContent => {
            "Der Spielstand passt nicht zu den aktuellen Gegenständen und Rezepten.".into()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder that is removed at the end of the test.
    struct TestFolder(PathBuf);

    impl TestFolder {
        fn new(name: &str) -> Self {
            let id = std::process::id();
            let folder = std::env::temp_dir().join(format!("bandwurm-test-{name}-{id}"));
            Self(folder)
        }
    }

    impl Drop for TestFolder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn game(ticks: u32) -> (Simulation, Arc<Content>) {
        let content = Arc::new(Content::standard());
        let mut simulation = Simulation::new(1, content.clone());
        for _ in 0..ticks {
            simulation.step(&[]);
        }
        (simulation, content)
    }

    #[test]
    fn written_games_can_be_read_again() {
        let folder = TestFolder::new("roundtrip");
        let (simulation, content) = game(5);
        assert_eq!(last_written(&folder.0, SaveSlot::Manual), None);
        write(&folder.0, SaveSlot::Manual, &simulation).expect("writable folder");
        assert!(last_written(&folder.0, SaveSlot::Manual).is_some());
        assert!(last_written(&folder.0, SaveSlot::Automatic).is_none());
        let read = read(&folder.0, SaveSlot::Manual, &content);
        assert_eq!(read, Ok(simulation));
    }

    #[test]
    fn a_damaged_save_falls_back_to_the_previous_one() {
        let folder = TestFolder::new("damaged");
        let (older, content) = game(1);
        let (newer, _) = game(2);
        write(&folder.0, SaveSlot::Manual, &older).expect("writable folder");
        write(&folder.0, SaveSlot::Manual, &newer).expect("writable folder");
        let path = SaveSlot::Manual.path_in(&folder.0);
        let text = fs::read_to_string(&path).expect("the save exists");
        fs::write(&path, &text[..text.len() / 2]).expect("writable file");
        assert_eq!(read(&folder.0, SaveSlot::Manual, &content), Ok(older));
    }

    #[test]
    fn missing_saves_are_reported() {
        let folder = TestFolder::new("missing");
        let (_, content) = game(0);
        let message = read(&folder.0, SaveSlot::Manual, &content).expect_err("no save");
        assert!(message.contains("nicht lesbar"));
    }
}
