//! Lists the items that the player carries. A click takes an item in hand.

use bandwurm_sim::Item;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::build_menu::Tool;
use crate::item_view::{item_color, item_name};
use crate::simulation::ActiveSimulation;
use crate::ui::{button, label, set_text, ButtonAction, PANEL_COLOR};

pub struct InventoryViewPlugin;

impl Plugin for InventoryViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_inventory)
            .add_systems(Update, update_counts);
    }
}

#[derive(Component)]
struct CountText(Item);

fn spawn_inventory(mut commands: Commands) {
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
            for item in Item::ALL {
                panel
                    .spawn(button(ButtonAction::SelectTool(Tool::Item(item))))
                    .with_children(|row| {
                        row.spawn((
                            Node {
                                width: Val::Px(14.0),
                                height: Val::Px(14.0),
                                ..default()
                            },
                            BackgroundColor(item_color(item)),
                        ));
                        row.spawn(label(item_name(item), 14.0));
                        row.spawn((CountText(item), label("", 14.0)));
                    });
            }
        });
}

fn update_counts(active: Res<ActiveSimulation>, mut counts: Query<(&CountText, &mut Text)>) {
    for (count, mut text) in &mut counts {
        set_text(
            &mut text,
            active.get().inventory().count(count.0).to_string(),
        );
    }
}
