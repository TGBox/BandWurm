//! Shared building blocks for the user interface.

use bandwurm_sim::{RecipeId, TechnologyId};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::build_menu::Tool;
use crate::game_menu::MenuAction;

pub const PANEL_COLOR: Color = Color::srgba(0.14, 0.16, 0.23, 0.9);
const ACTIVE_COLOR: Color = Color::srgb(0.24, 0.35, 0.63);
const HOVER_COLOR: Color = Color::srgba(0.22, 0.26, 0.38, 0.95);

pub struct UiPlugin;

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ButtonPressed>()
            .init_resource::<PointerOverUi>()
            .add_systems(
                Update,
                (track_pointer, report_pressed_buttons, color_buttons).chain(),
            );
    }
}

/// Whether the mouse is above a button or panel instead of the world.
#[derive(Resource, Default)]
pub struct PointerOverUi(pub bool);

/// What a button does.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonAction {
    SelectTool(Tool),
    SetRecipe(RecipeId),
    Research(TechnologyId),
    CollectFromOpenBuilding,
    CloseBuilding,
    Menu(MenuAction),
}

/// Sent once whenever the player presses a button.
#[derive(Message)]
pub struct ButtonPressed(pub ButtonAction);

/// Marks a button as switched on.
#[derive(Component, Default)]
pub struct Active(pub bool);

/// Components of a button. The label is added as a child.
pub fn button(action: ButtonAction) -> impl Bundle {
    (
        action,
        Active::default(),
        Hovered::default(),
        Node {
            padding: UiRect::axes(Val::Px(10.0), Val::Px(6.0)),
            column_gap: Val::Px(8.0),
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(PANEL_COLOR),
    )
}

pub fn label(text: impl Into<String>, size: f32) -> impl Bundle {
    (
        Text::new(text),
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
    )
}

/// A square picture with a tint.
pub fn icon((image, color): (Handle<Image>, Color), size: f32) -> impl Bundle {
    (
        ImageNode {
            image,
            color,
            ..default()
        },
        Node {
            width: Val::Px(size),
            height: Val::Px(size),
            ..default()
        },
    )
}

/// Replaces a text only if it differs, which avoids a new layout.
pub fn set_text(text: &mut Mut<Text>, new: impl AsRef<str>) {
    if text.0 != new.as_ref() {
        text.0 = new.as_ref().to_owned();
    }
}

fn track_pointer(hovered: Query<&Hovered>, mut over_ui: ResMut<PointerOverUi>) {
    over_ui.0 = hovered.iter().any(Hovered::get);
}

fn report_pressed_buttons(
    mouse: Res<ButtonInput<MouseButton>>,
    buttons: Query<(&ButtonAction, &Hovered)>,
    mut pressed: MessageWriter<ButtonPressed>,
) {
    if mouse.just_pressed(MouseButton::Left) {
        for (action, hovered) in &buttons {
            if hovered.get() {
                pressed.write(ButtonPressed(*action));
            }
        }
    }
}

type ChangedButton = Or<(Changed<Active>, Changed<Hovered>)>;

fn color_buttons(mut buttons: Query<(&Active, &Hovered, &mut BackgroundColor), ChangedButton>) {
    for (active, hovered, mut background) in &mut buttons {
        background.0 = if active.0 {
            ACTIVE_COLOR
        } else if hovered.get() {
            HOVER_COLOR
        } else {
            PANEL_COLOR
        };
    }
}
