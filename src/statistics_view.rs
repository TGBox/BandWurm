//! Lists how much the factory makes and uses up.

use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use bandwurm_sim::{ItemId, Simulation};

use crate::simulation::ActiveSimulation;
use crate::ui::{icon, label, set_text, PANEL_COLOR};
use crate::world_view::Art;

pub struct StatisticsViewPlugin;

impl Plugin for StatisticsViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_panel)
            .add_systems(Update, (toggle_panel, update_rows));
    }
}

#[derive(Component)]
struct Panel;

/// A row, hidden until the item has been made or used.
#[derive(Component)]
struct ItemRow(ItemId);

#[derive(Component)]
struct RateText(ItemId);

fn spawn_panel(mut commands: Commands, active: Res<ActiveSimulation>, art: Res<Art>) {
    let simulation = active.get();
    commands
        .spawn((
            Panel,
            Hovered::default(),
            GlobalZIndex(5),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                top: Val::Px(80.0),
                left: Val::Percent(30.0),
                width: Val::Percent(40.0),
                min_width: Val::Px(420.0),
                padding: UiRect::all(Val::Px(16.0)),
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(4.0),
                ..default()
            },
            BackgroundColor(PANEL_COLOR),
        ))
        .with_children(|panel| {
            panel.spawn(label("Produktion in der letzten Minute (P)", 20.0));
            for (item, definition) in simulation.content().items() {
                panel
                    .spawn((
                        ItemRow(item),
                        Node {
                            column_gap: Val::Px(8.0),
                            align_items: AlignItems::Center,
                            ..default()
                        },
                    ))
                    .with_children(|row| {
                        row.spawn(icon(art.item_icon(simulation, item), 18.0));
                        row.spawn((
                            label(&definition.name, 14.0),
                            Node {
                                width: Val::Px(150.0),
                                ..default()
                            },
                        ));
                        row.spawn((RateText(item), label("", 14.0)));
                    });
            }
        });
}

fn toggle_panel(keys: Res<ButtonInput<KeyCode>>, mut panel: Single<&mut Node, With<Panel>>) {
    if keys.just_pressed(KeyCode::KeyP) {
        panel.display = match panel.display {
            Display::None => Display::Flex,
            _ => Display::None,
        };
    }
}

fn update_rows(
    active: Res<ActiveSimulation>,
    panel: Single<&Node, (With<Panel>, Without<ItemRow>)>,
    mut rows: Query<(&ItemRow, &mut Node)>,
    mut rates: Query<(&RateText, &mut Text)>,
) {
    if panel.display == Display::None {
        return;
    }
    let simulation = active.get();
    let statistics = simulation.statistics();
    for (row, mut node) in &mut rows {
        let is_known = statistics.produced(row.0) + statistics.consumed(row.0) > 0;
        let display = if is_known {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
    }
    for (rate, mut text) in &mut rates {
        set_text(&mut text, describe(simulation, rate.0));
    }
}

fn describe(simulation: &Simulation, item: ItemId) -> String {
    let statistics = simulation.statistics();
    let (produced, consumed) = statistics.last_minute(item);
    let total = statistics.produced(item);
    format!("{produced} hergestellt, {consumed} verbraucht, insgesamt {total}")
}
