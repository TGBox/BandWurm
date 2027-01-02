//! Shows what a building holds and does, and lets the player choose its recipe.

use bandwurm_sim::{
    BuildingId, BuildingKind, Command, Container, Inventory, RecipeId, Simulation, Status, TilePos,
};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::content_loader::building_name;
use crate::simulation::{ActiveSimulation, CommandQueue};
use crate::ui::{button, icon, label, set_text, Active, ButtonAction, ButtonPressed, PANEL_COLOR};
use crate::world_view::Art;

pub struct BuildingPanelPlugin;

impl Plugin for BuildingPanelPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OpenBuilding>().add_systems(
            Update,
            (handle_buttons, rebuild_panel, update_details, mark_recipe).chain(),
        );
    }
}

/// The building whose panel is open, identified by one of its tiles.
#[derive(Resource, Default)]
pub struct OpenBuilding(pub Option<TilePos>);

#[derive(Component)]
struct Panel;

#[derive(Component)]
struct DetailText;

/// Explains in a few words what a building is doing.
pub fn status_text(status: Status) -> &'static str {
    match status {
        Status::Working => "Arbeitet",
        Status::Waiting => "Wartet auf Gegenstände",
        Status::NoRecipe => "Kein Rezept gewählt",
        Status::MissingItems => "Zutaten fehlen",
        Status::NoFuel => "Brennstoff fehlt",
        Status::OutputFull => "Ausgang ist voll",
        Status::OreExhausted => "Erz ist aufgebraucht",
        Status::NoResearch => "Keine Forschung gewählt (T)",
        Status::NoPower => "Kein Strom",
        Status::LowPower => "Arbeitet langsam, zu wenig Strom",
    }
}

fn handle_buttons(
    mut buttons: MessageReader<ButtonPressed>,
    mut open: ResMut<OpenBuilding>,
    mut queue: ResMut<CommandQueue>,
) {
    for ButtonPressed(action) in buttons.read() {
        let Some(tile) = open.0 else {
            continue;
        };
        match *action {
            ButtonAction::SetRecipe(recipe) => queue.push(Command::SetRecipe {
                tile,
                recipe: Some(recipe),
            }),
            ButtonAction::CollectFromOpenBuilding => queue.push(Command::Collect { tile }),
            ButtonAction::CloseBuilding => open.0 = None,
            _ => {}
        }
    }
}

/// Creates a new panel whenever another building is opened, and closes it when the
/// building is gone.
fn rebuild_panel(
    mut commands: Commands,
    active: Res<ActiveSimulation>,
    art: Res<Art>,
    mut open: ResMut<OpenBuilding>,
    panels: Query<Entity, With<Panel>>,
    mut shown: Local<(u32, usize, Option<BuildingId>)>,
) {
    let simulation = active.get();
    if shown.0 != active.generation() {
        open.0 = None;
    }
    let building = open
        .0
        .and_then(|tile| simulation.buildings().with_id_at(tile));
    if building.is_none() && open.0.is_some() {
        open.0 = None;
    }
    // Finished research can add recipes.
    let current = (
        active.generation(),
        simulation.research().completed_count(),
        building.map(|(id, _)| id),
    );
    if *shown == current {
        return;
    }
    *shown = current;
    for panel in &panels {
        commands.entity(panel).despawn();
    }
    if let Some((_, building)) = building {
        spawn_panel(&mut commands, simulation, &art, building.kind);
    }
}

fn spawn_panel(commands: &mut Commands, simulation: &Simulation, art: &Art, kind: BuildingKind) {
    let content = simulation.content();
    commands
        .spawn((
            Panel,
            Hovered::default(),
            Node {
                position_type: PositionType::Absolute,
                left: Val::Px(16.0),
                top: Val::Px(150.0),
                width: Val::Px(300.0),
                padding: UiRect::all(Val::Px(12.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(8.0),
                ..default()
            },
            BackgroundColor(PANEL_COLOR),
        ))
        .with_children(|panel| {
            panel.spawn(label(building_name(kind), 20.0));
            panel.spawn((DetailText, label("", 14.0)));
            if kind == BuildingKind::Assembler {
                panel.spawn(label("Rezept", 16.0));
                let unlocked = content
                    .recipes_for(kind)
                    .filter(|(id, _)| simulation.research().is_recipe_unlocked(content, *id));
                for (id, recipe) in unlocked {
                    panel
                        .spawn(button(ButtonAction::SetRecipe(id)))
                        .with_children(|row| {
                            for output in &recipe.outputs {
                                row.spawn(icon(art.item_icon(simulation, output.item), 18.0));
                            }
                            row.spawn(label(recipe_text(simulation, id), 14.0));
                        });
                }
            }
            if matches!(
                kind,
                BuildingKind::Chest | BuildingKind::Furnace | BuildingKind::Assembler
            ) {
                panel
                    .spawn(button(ButtonAction::CollectFromOpenBuilding))
                    .with_child(label("Fertiges nehmen (F)", 14.0));
            }
            panel
                .spawn(button(ButtonAction::CloseBuilding))
                .with_child(label("Schließen", 14.0));
        });
}

/// For example "Zahnrad: 2 Eisenplatte".
fn recipe_text(simulation: &Simulation, id: RecipeId) -> String {
    let content = simulation.content();
    let recipe = content.recipe(id);
    let names = recipe.outputs.iter().map(|stack| {
        let name = &content.item(stack.item).name;
        if stack.count == 1 {
            name.clone()
        } else {
            format!("{} {name}", stack.count)
        }
    });
    let names: Vec<_> = names.collect();
    let inputs = list_items(simulation, &recipe.inputs.iter().copied().collect());
    format!("{}: {inputs}", names.join(", "))
}

fn list_items(simulation: &Simulation, items: &Inventory) -> String {
    let content = simulation.content();
    let parts: Vec<_> = items
        .iter()
        .map(|stack| format!("{} {}", stack.count, content.item(stack.item).name))
        .collect();
    if parts.is_empty() {
        "–".into()
    } else {
        parts.join(", ")
    }
}

fn update_details(
    active: Res<ActiveSimulation>,
    open: Res<OpenBuilding>,
    mut details: Query<&mut Text, With<DetailText>>,
) {
    let Some(tile) = open.0 else {
        return;
    };
    for mut text in &mut details {
        set_text(&mut text, details_of(active.get(), tile));
    }
}

fn details_of(simulation: &Simulation, tile: TilePos) -> String {
    let mut lines = Vec::new();
    if let Some(status) = simulation.status(tile) {
        lines.push(status_text(status).to_owned());
    }
    let id = simulation.buildings().with_id_at(tile).map(|(id, _)| id);
    if let Some(network) = id.and_then(|id| simulation.power().network(id)) {
        lines.push(format!(
            "Stromnetz: {} kW benötigt, {} kW verfügbar",
            network.demand, network.available
        ));
    }
    match id.and_then(|id| simulation.production().container(id)) {
        Some(Container::Chest(items)) => {
            lines.push(format!("Inhalt: {}", list_items(simulation, items)));
        }
        Some(Container::Crafter(crafter)) => {
            let progress = crafter.progress(simulation.content()) * 100.0;
            lines.push(format!("Fortschritt: {progress:.0} %"));
            lines.push(format!(
                "Zutaten: {}",
                list_items(simulation, crafter.inputs())
            ));
            if crafter.needs_fuel() {
                lines.push(format!(
                    "Brennstoff: {}",
                    list_items(simulation, crafter.fuel())
                ));
            }
            lines.push(format!(
                "Fertig: {}",
                list_items(simulation, crafter.outputs())
            ));
        }
        Some(Container::Generator(generator)) => {
            lines.push(format!(
                "Brennstoff: {}",
                list_items(simulation, generator.fuel())
            ));
        }
        Some(Container::Lab(lab)) => {
            lines.push(format!("Pakete: {}", list_items(simulation, lab.packs())));
        }
        None => {}
    }
    lines.join("\n")
}

/// Highlights the button of the chosen recipe.
fn mark_recipe(
    active: Res<ActiveSimulation>,
    open: Res<OpenBuilding>,
    mut buttons: Query<(&ButtonAction, &mut Active)>,
) {
    let simulation = active.get();
    let container = open.0.and_then(|tile| {
        let (id, _) = simulation.buildings().with_id_at(tile)?;
        simulation.production().container(id)
    });
    let Some(Container::Crafter(crafter)) = container else {
        return;
    };
    for (action, mut active) in &mut buttons {
        if let ButtonAction::SetRecipe(recipe) = *action {
            let chosen = crafter.recipe() == Some(recipe);
            if active.0 != chosen {
                active.0 = chosen;
            }
        }
    }
}
