//! Leads new players through the first steps and lists the controls.

use bandwurm_sim::{BuildingKind, Simulation, Status};
use bevy::prelude::*;

use crate::simulation::ActiveSimulation;
use crate::ui::{label, set_text, PANEL_COLOR};

const CONTROLS: &str = "\
WASD / Pfeiltasten: Laufen
Mausrad: Zoom
1-9, 0 oder Klick: Gebäude wählen
Linksklick: Bauen, ablegen, Gebäude öffnen
Rechtsklick: Abreißen, Erz abbauen
R: Drehen
F: Fertiges nehmen
Klick im Inventar: Gegenstand in die Hand nehmen
T: Forschung    P: Produktion
F5: Speichern    F9: Laden
M: Ton    F11: Vollbild
ESC: Auswahl aufheben, Menü
F1: Diese Hilfe schließen";

pub struct TutorialPlugin;

impl Plugin for TutorialPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_help)
            .add_systems(Update, (toggle_controls, show_step));
    }
}

/// Things to learn, in the order in which they are needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Power,
    Ore,
    Plates,
    Gears,
    ChooseResearch,
    FinishResearch,
    Win,
}

impl Step {
    const ALL: [Self; 7] = [
        Self::Power,
        Self::Ore,
        Self::Plates,
        Self::Gears,
        Self::ChooseResearch,
        Self::FinishResearch,
        Self::Win,
    ];

    fn instruction(self) -> &'static str {
        match self {
            Self::Power => {
                "Baue einen Generator (8). Klicke dann im Inventar auf Kohle und lege sie mit \
                 Linksklick hinein."
            }
            Self::Ore => {
                "Setze einen Bohrer (3) auf Eisenerz und verbinde ihn mit Strommasten (7) mit dem \
                 Generator. Der Pfeil zeigt, wo das Erz herauskommt. Stelle dort eine Kiste (6) \
                 oder ein Förderband (1) auf."
            }
            Self::Plates => {
                "Baue einen Ofen (4) und gib ihm Erz und Kohle. Von Hand geht es über das \
                 Inventar, automatisch mit Förderband (1) und Greifer (2)."
            }
            Self::Gears => {
                "Baue eine Montagemaschine (5) am Stromnetz, öffne sie mit Linksklick und wähle \
                 Zahnrad. Sie braucht Eisenplatten."
            }
            Self::ChooseResearch => "Öffne mit T die Forschung und wähle eine Technologie.",
            Self::FinishResearch => {
                "Stelle Forschungspaket I aus Zahnrädern und Kupferplatten her und bringe es in \
                 ein Labor (9) am Stromnetz."
            }
            Self::Win => {
                "Erforsche alles bis zum Bandwurm-Kern und stelle fünf davon her. Verbinde deine \
                 Maschinen mit Bändern, damit die Fabrik allein läuft."
            }
        }
    }

    fn is_done(self, simulation: &Simulation) -> bool {
        let has_made = |key| {
            let item = simulation.content().item_by_key(key);
            // Without the item there is nothing to wait for.
            item.is_none_or(|item| simulation.statistics().produced(item) > 0)
        };
        let research = simulation.research();
        match self {
            Self::Power => simulation.buildings().iter().any(|(_, building)| {
                building.kind == BuildingKind::Generator
                    && simulation.status(building.origin) == Some(Status::Working)
            }),
            Self::Ore => has_made("iron_ore"),
            Self::Plates => has_made("iron_plate"),
            Self::Gears => has_made("gear"),
            Self::ChooseResearch => {
                research.current().is_some() || Self::FinishResearch.is_done(simulation)
            }
            Self::FinishResearch => research.completed_count() > 0,
            Self::Win => simulation.won_at().is_some(),
        }
    }

    /// The first step after the last one that is done. Steps can be skipped.
    fn current(simulation: &Simulation) -> Option<Self> {
        let next = Self::ALL
            .iter()
            .rposition(|step| step.is_done(simulation))
            .map_or(0, |done| done + 1);
        Self::ALL.get(next).copied()
    }
}

#[derive(Component)]
struct StepText;

#[derive(Component)]
struct ControlsPanel;

/// Shows the seed of the current map.
#[derive(Component)]
struct SeedText;

fn spawn_help(mut commands: Commands) {
    commands.spawn((
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(20.0),
            top: Val::Px(16.0),
            width: Val::Px(390.0),
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(6.0),
            padding: UiRect::all(Val::Px(8.0)),
            ..default()
        },
        BackgroundColor(PANEL_COLOR),
        children![
            (StepText, Pickable::IGNORE, label("", 14.0)),
            (
                SeedText,
                Pickable::IGNORE,
                label("", 12.0),
                TextColor(Color::srgb_u8(192, 202, 245)),
            ),
        ],
    ));
    commands.spawn((
        ControlsPanel,
        Pickable::IGNORE,
        GlobalZIndex(6),
        Node {
            display: Display::None,
            position_type: PositionType::Absolute,
            left: Val::Percent(35.0),
            top: Val::Percent(20.0),
            padding: UiRect::all(Val::Px(20.0)),
            ..default()
        },
        BackgroundColor(PANEL_COLOR),
        children![(Pickable::IGNORE, label(CONTROLS, 16.0))],
    ));
}

fn toggle_controls(
    keys: Res<ButtonInput<KeyCode>>,
    mut panel: Single<&mut Node, With<ControlsPanel>>,
) {
    if keys.just_pressed(KeyCode::F1) {
        panel.display = match panel.display {
            Display::None => Display::Flex,
            _ => Display::None,
        };
    }
}

fn show_step(
    active: Res<ActiveSimulation>,
    mut step: Single<&mut Text, (With<StepText>, Without<SeedText>)>,
    mut seed: Single<&mut Text, With<SeedText>>,
) {
    let simulation = active.get();
    let instruction = Step::current(simulation).map_or("", Step::instruction);
    set_text(&mut step, instruction);
    let number = simulation.map().seed();
    set_text(&mut seed, format!("F1: Steuerung | Karte: {number}"));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bandwurm_sim::{Command, Content, Direction, TilePos};
    use std::sync::Arc;

    #[test]
    fn a_fueled_generator_completes_the_first_step() {
        let content = Arc::new(Content::standard());
        let coal = content.item_by_key("coal").expect("known item");
        let mut simulation = Simulation::new(1, content);
        assert_eq!(Step::current(&simulation), Some(Step::Power));
        let tile = TilePos::new(0, 0);
        simulation.step(&[
            Command::Build {
                kind: BuildingKind::Generator,
                origin: tile,
                direction: Direction::North,
            },
            Command::PlaceItem { tile, item: coal },
        ]);
        assert_eq!(Step::current(&simulation), Some(Step::Ore));
    }

    #[test]
    fn all_named_items_exist() {
        let content = Content::standard();
        for key in ["iron_ore", "iron_plate", "gear"] {
            assert!(content.item_by_key(key).is_some(), "{key}");
        }
    }
}
