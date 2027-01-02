//! Shows the goal and the current research, and lets the player choose technologies.

use bandwurm_sim::{Command, Simulation, TechnologyId, TICKS_PER_SECOND};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::content_loader::building_name;
use crate::game_menu::Notice;
use crate::simulation::{ActiveSimulation, CommandQueue};
use crate::ui::{button, label, set_text, Active, ButtonAction, ButtonPressed, PANEL_COLOR};

pub struct ResearchViewPlugin;

impl Plugin for ResearchViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ResearchOpen>()
            .add_systems(Startup, spawn_goal_text)
            .add_systems(
                Update,
                (read_input, rebuild_panel, show_goal, announce_results).chain(),
            );
    }
}

/// Whether the list of technologies is visible.
#[derive(Resource, Default)]
pub struct ResearchOpen(pub bool);

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct GoalText;

fn spawn_goal_text(mut commands: Commands) {
    commands.spawn((
        Pickable::IGNORE,
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(44.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(GoalText, Pickable::IGNORE, label("", 14.0))],
    ));
}

fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut buttons: MessageReader<ButtonPressed>,
    mut open: ResMut<ResearchOpen>,
    mut queue: ResMut<CommandQueue>,
) {
    if keys.just_pressed(KeyCode::KeyT) {
        open.0 = !open.0;
    }
    for ButtonPressed(action) in buttons.read() {
        if let ButtonAction::Research(technology) = *action {
            queue.push(Command::Research { technology });
        }
    }
}

/// Everything that changes the look of the panel.
type PanelState = Option<(u32, usize, Option<TechnologyId>, u32)>;

fn rebuild_panel(
    mut commands: Commands,
    open: Res<ResearchOpen>,
    active: Res<ActiveSimulation>,
    panels: Query<Entity, With<Panel>>,
    mut shown: Local<PanelState>,
) {
    let simulation = active.get();
    let research = simulation.research();
    let state = open.0.then(|| {
        let units = research.current().map(|id| research.finished_units(id));
        (
            active.generation(),
            research.completed_count(),
            research.current(),
            units.unwrap_or(0),
        )
    });
    if *shown == state {
        return;
    }
    *shown = state;
    for panel in &panels {
        commands.entity(panel).despawn();
    }
    if state.is_some() {
        spawn_panel(&mut commands, simulation);
    }
}

fn spawn_panel(commands: &mut Commands, simulation: &Simulation) {
    commands
        .spawn((
            Panel,
            Hovered::default(),
            GlobalZIndex(5),
            Node {
                position_type: PositionType::Absolute,
                top: Val::Px(80.0),
                left: Val::Percent(30.0),
                width: Val::Percent(40.0),
                min_width: Val::Px(380.0),
                padding: UiRect::all(Val::Px(16.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(PANEL_COLOR),
        ))
        .with_children(|panel| {
            panel.spawn(label("Forschung (T)", 20.0));
            for (id, _) in simulation.content().technologies() {
                let text = describe(simulation, id);
                let research = simulation.research();
                if research.is_available(simulation.content(), id) {
                    let mut entry = panel.spawn(button(ButtonAction::Research(id)));
                    entry.with_child(label(text, 14.0));
                    if research.current() == Some(id) {
                        entry.insert(Active(true));
                    }
                } else {
                    panel
                        .spawn(Node {
                            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
                            ..default()
                        })
                        .with_child((label(text, 14.0), TextColor(Color::srgb(0.6, 0.62, 0.7))));
                }
            }
        });
}

/// Name, state, price and effect of a technology.
fn describe(simulation: &Simulation, id: TechnologyId) -> String {
    let content = simulation.content();
    let research = simulation.research();
    let technology = content.technology(id);
    let state = if research.is_completed(id) {
        "erforscht".to_owned()
    } else if research.is_available(content, id) {
        format!("{} von {}", research.finished_units(id), technology.units)
    } else {
        let missing: Vec<_> = technology
            .requires
            .iter()
            .filter(|required| !research.is_completed(**required))
            .map(|required| content.technology(*required).name.as_str())
            .collect();
        format!("braucht {}", missing.join(", "))
    };
    let packs: Vec<_> = technology
        .packs
        .iter()
        .map(|pack| {
            let total = pack.count * technology.units;
            format!("{total} {}", content.item(pack.item).name)
        })
        .collect();
    let recipes = technology.recipes.iter().flat_map(|recipe| {
        let outputs = content.recipe(*recipe).outputs.iter();
        outputs.map(|output| content.item(output.item).name.as_str())
    });
    let buildings = technology.buildings.iter().map(|kind| building_name(*kind));
    let unlocked: Vec<_> = recipes.chain(buildings).collect();
    format!(
        "{} ({state})\nKosten: {}\nErmöglicht: {}",
        technology.name,
        packs.join(", "),
        unlocked.join(", ")
    )
}

fn show_goal(active: Res<ActiveSimulation>, mut text: Single<&mut Text, With<GoalText>>) {
    let simulation = active.get();
    let content = simulation.content();
    let research = simulation.research();
    let goal = content.goal().map_or_else(String::new, |goal| {
        let name = &content.item(goal.item).name;
        match simulation.won_at() {
            Some(tick) => format!("Ziel erreicht nach {}", play_time(tick)),
            None => {
                let made = simulation.statistics().produced(goal.item);
                format!("Ziel: {name} {made} von {}", goal.count)
            }
        }
    });
    let current = match research.current() {
        Some(id) => {
            let technology = content.technology(id);
            let finished = research.finished_units(id);
            format!("{} {finished} von {}", technology.name, technology.units)
        }
        None => "nichts ausgewählt (T)".to_owned(),
    };
    set_text(&mut text, format!("{goal} | Forschung: {current}"));
}

/// For example "1 Std. 5 Min.".
pub fn play_time(ticks: u64) -> String {
    let minutes = ticks / u64::from(TICKS_PER_SECOND) / 60;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} Min."),
        (hours, minutes) => format!("{hours} Std. {minutes} Min."),
    }
}

/// Tells the player about finished technologies and the end of the game.
fn announce_results(
    active: Res<ActiveSimulation>,
    mut notice: ResMut<Notice>,
    mut known: Local<Option<(u32, usize, bool)>>,
) {
    let simulation = active.get();
    let has_won = simulation.won_at().is_some();
    let completed = simulation.research().completed_count();
    let current = (active.generation(), completed, has_won);
    if let Some((generation, known_completed, known_won)) = *known {
        if generation == current.0 {
            if has_won && !known_won {
                notice.show("Geschafft! Du hast das Ziel erreicht und kannst weiterbauen.");
            } else if completed > known_completed {
                notice.show("Forschung abgeschlossen");
            }
        }
    }
    *known = Some(current);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_time_is_readable() {
        assert_eq!(play_time(59 * 60), "0 Min.");
        assert_eq!(play_time(65 * 60 * 60), "1 Std. 5 Min.");
    }
}
