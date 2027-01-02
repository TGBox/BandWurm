//! The menu for saving, loading and leaving. The game stands still while it is open.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use bandwurm_sim::{Simulation, TICKS_PER_SECOND};
use bevy::app::{AppExit, OnAppExitSystems};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

use crate::build_menu::BuildMode;
use crate::save_files::{self, SaveSlot};
use crate::simulation::{new_seed, ActiveSimulation, Paused};
use crate::ui::{button, label, set_text, ButtonAction, ButtonPressed, PANEL_COLOR};

/// Game time between automatic saves.
const AUTOSAVE_TICKS: u64 = 5 * 60 * TICKS_PER_SECOND as u64;
const NOTICE_SECONDS: f32 = 4.0;

pub struct GameMenuPlugin;

impl Plugin for GameMenuPlugin {
    fn build(&self, app: &mut App) {
        let folder = save_files::save_folder();
        let has_save = [SaveSlot::Manual, SaveSlot::Automatic]
            .iter()
            .any(|slot| save_files::last_written(&folder, *slot).is_some());
        app.insert_resource(SaveFolder(folder))
            // Whoever asks for a certain map wants to play it right away.
            .insert_resource(Paused(has_save && std::env::args().len() == 1))
            .init_resource::<Notice>()
            .add_message::<MenuAction>()
            .add_systems(Startup, spawn_notice)
            .add_systems(
                Update,
                (
                    read_input,
                    save_automatically,
                    perform_action,
                    show_menu,
                    show_notice,
                )
                    .chain(),
            )
            // Closing the window ends the game only during `Last`.
            .add_systems(Last, save_on_exit.in_set(OnAppExitSystems));
    }
}

#[derive(Resource)]
struct SaveFolder(PathBuf);

/// A short message that disappears after a while.
#[derive(Resource, Default)]
pub struct Notice {
    text: String,
    seconds_left: f32,
}

impl Notice {
    pub fn show(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.seconds_left = NOTICE_SECONDS;
    }
}

#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuAction {
    Continue,
    Save,
    Load(SaveSlot),
    NewGame,
    Quit,
}

#[derive(Component)]
struct MenuScreen;

#[derive(Component)]
struct NoticeText;

fn read_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut buttons: MessageReader<ButtonPressed>,
    mut actions: MessageWriter<MenuAction>,
    mut mode: ResMut<BuildMode>,
    mut paused: ResMut<Paused>,
) {
    // ESC first puts the selected tool away.
    if keys.just_pressed(KeyCode::Escape) && (paused.0 || !mode.cancel()) {
        paused.0 = !paused.0;
    }
    if keys.just_pressed(KeyCode::F5) {
        actions.write(MenuAction::Save);
    }
    if keys.just_pressed(KeyCode::F9) {
        actions.write(MenuAction::Load(SaveSlot::Manual));
    }
    for ButtonPressed(action) in buttons.read() {
        if let ButtonAction::Menu(action) = *action {
            actions.write(action);
        }
    }
}

fn perform_action(
    mut actions: MessageReader<MenuAction>,
    folder: Res<SaveFolder>,
    mut active: ResMut<ActiveSimulation>,
    mut paused: ResMut<Paused>,
    mut notice: ResMut<Notice>,
    mut exit: MessageWriter<AppExit>,
) {
    for action in actions.read() {
        match *action {
            MenuAction::Continue => paused.0 = false,
            MenuAction::Save => {
                match save_files::write(&folder.0, SaveSlot::Manual, active.get()) {
                    Ok(()) => notice.show("Spiel gespeichert"),
                    Err(message) => notice.show(message),
                }
            }
            MenuAction::Load(slot) => {
                match save_files::read(&folder.0, slot, &active.get().shared_content()) {
                    Ok(simulation) => {
                        active.replace(simulation);
                        paused.0 = false;
                        notice.show("Spiel geladen");
                    }
                    Err(message) => notice.show(message),
                }
            }
            MenuAction::NewGame => {
                let content = active.get().shared_content();
                active.replace(Simulation::new(new_seed(), content));
                paused.0 = false;
            }
            MenuAction::Quit => {
                exit.write(AppExit::Success);
            }
        }
    }
}

fn save_automatically(
    active: Res<ActiveSimulation>,
    folder: Res<SaveFolder>,
    mut notice: ResMut<Notice>,
    mut saved_at: Local<u64>,
) {
    let tick = active.get().tick();
    if tick < *saved_at {
        *saved_at = tick;
    }
    if tick - *saved_at >= AUTOSAVE_TICKS {
        *saved_at = tick;
        match save_files::write(&folder.0, SaveSlot::Automatic, active.get()) {
            Ok(()) => notice.show("Automatisch gespeichert"),
            Err(message) => notice.show(message),
        }
    }
}

/// Keeps the progress when the window is closed.
fn save_on_exit(
    mut exits: MessageReader<AppExit>,
    active: Res<ActiveSimulation>,
    folder: Res<SaveFolder>,
) {
    // A game that was never played must not replace an older save.
    if exits.read().next().is_some() && active.get().tick() > 0 {
        if let Err(message) = save_files::write(&folder.0, SaveSlot::Automatic, active.get()) {
            error!("{message}");
        }
    }
}

fn show_menu(
    mut commands: Commands,
    paused: Res<Paused>,
    active: Res<ActiveSimulation>,
    folder: Res<SaveFolder>,
    screens: Query<Entity, With<MenuScreen>>,
) {
    if paused.0 != screens.is_empty() {
        return;
    }
    if !paused.0 {
        for screen in &screens {
            commands.entity(screen).despawn();
        }
        return;
    }
    let mut entries = vec![];
    let is_running = active.get().tick() > 0;
    if is_running {
        entries.push((MenuAction::Continue, "Weiterspielen (ESC)".to_owned()));
        entries.push((MenuAction::Save, "Speichern (F5)".to_owned()));
    }
    for (slot, name) in [
        (SaveSlot::Manual, "Spielstand laden (F9)"),
        (SaveSlot::Automatic, "Automatischen Spielstand laden"),
    ] {
        if let Some(time) = save_files::last_written(&folder.0, slot) {
            entries.push((
                MenuAction::Load(slot),
                format!("{name}, {}", age_text(time)),
            ));
        }
    }
    entries.push((MenuAction::NewGame, "Neues Spiel".to_owned()));
    entries.push((MenuAction::Quit, "Beenden".to_owned()));

    commands
        .spawn((
            MenuScreen,
            Hovered::default(),
            GlobalZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.6)),
        ))
        .with_children(|screen| {
            screen
                .spawn((
                    Node {
                        flex_direction: FlexDirection::Column,
                        padding: UiRect::all(Val::Px(24.0)),
                        row_gap: Val::Px(10.0),
                        min_width: Val::Px(360.0),
                        ..default()
                    },
                    BackgroundColor(PANEL_COLOR),
                ))
                .with_children(|panel| {
                    panel.spawn(label("BandWurm", 32.0));
                    for (action, text) in entries {
                        panel
                            .spawn(button(ButtonAction::Menu(action)))
                            .with_child(label(text, 18.0));
                    }
                });
        });
}

/// For example "vor 5 Minuten".
fn age_text(time: SystemTime) -> String {
    let age = SystemTime::now()
        .duration_since(time)
        .unwrap_or(Duration::ZERO);
    let minutes = age.as_secs() / 60;
    let (count, one, many) = match minutes {
        0 => return "gerade eben".into(),
        1..60 => (minutes, "Minute", "Minuten"),
        60..1_440 => (minutes / 60, "Stunde", "Stunden"),
        _ => (minutes / 1_440, "Tag", "Tagen"),
    };
    format!("vor {count} {}", if count == 1 { one } else { many })
}

fn spawn_notice(mut commands: Commands) {
    commands.spawn((
        Pickable::IGNORE,
        GlobalZIndex(20),
        Node {
            position_type: PositionType::Absolute,
            top: Val::Px(16.0),
            width: Val::Percent(100.0),
            justify_content: JustifyContent::Center,
            ..default()
        },
        children![(NoticeText, Pickable::IGNORE, label("", 18.0))],
    ));
}

fn show_notice(
    time: Res<Time<Real>>,
    mut notice: ResMut<Notice>,
    mut text: Single<&mut Text, With<NoticeText>>,
) {
    notice.seconds_left = (notice.seconds_left - time.delta_secs()).max(0.0);
    let visible = if notice.seconds_left > 0.0 {
        notice.text.as_str()
    } else {
        ""
    };
    set_text(&mut text, visible);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages_are_written_in_words() {
        let ago = |seconds| age_text(SystemTime::now() - Duration::from_secs(seconds));
        assert_eq!(ago(5), "gerade eben");
        assert_eq!(ago(65), "vor 1 Minute");
        assert_eq!(ago(2 * 3_600 + 5), "vor 2 Stunden");
        assert_eq!(ago(3 * 86_400 + 5), "vor 3 Tagen");
    }
}
