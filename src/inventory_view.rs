//! Lists the items that the player carries. A click takes an item in hand.

use bandwurm_sim::ItemId;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::build_menu::Tool;
use crate::simulation::ActiveSimulation;
use crate::ui::{button, icon, label, set_text, ButtonAction, PANEL_COLOR};
use crate::world_view::Art;

pub struct InventoryViewPlugin;

impl Plugin for InventoryViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_inventory)
            .add_systems(Update, update_counts);
    }
}

/// A row of the list, hidden while the player has none of the item.
#[derive(Component)]
struct ItemRow(ItemId);

#[derive(Component)]
struct CountText(ItemId);

fn spawn_inventory(mut commands: Commands, active: Res<ActiveSimulation>, art: Res<Art>) {
    let simulation = active.get();
    commands
        .spawn((
            Hovered::default(),
            Node {
                position_type: PositionType::Absolute,
                right: Val::Px(16.0),
                top: Val::Px(16.0),
                padding: UiRect::all(Val::Px(8.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(2.0),
                ..default()
            },
            BackgroundColor(PANEL_COLOR),
        ))
        .with_children(|panel| {
            panel.spawn(label("Inventar", 16.0));
            for (item, definition) in simulation.content().items() {
                panel
                    .spawn((
                        ItemRow(item),
                        button(ButtonAction::SelectTool(Tool::Item(item))),
                    ))
                    .with_children(|row| {
                        row.spawn(icon(art.item_icon(simulation, item), 18.0));
                        row.spawn(label(&definition.name, 14.0));
                        row.spawn((CountText(item), label("", 14.0)));
                    });
            }
        });
}

fn update_counts(
    active: Res<ActiveSimulation>,
    mut rows: Query<(&ItemRow, &mut Node)>,
    mut counts: Query<(&CountText, &mut Text)>,
) {
    let inventory = active.get().inventory();
    for (row, mut node) in &mut rows {
        let display = if inventory.count(row.0) > 0 {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (count, mut text) in &mut counts {
        set_text(&mut text, inventory.count(count.0).to_string());
    }
}
