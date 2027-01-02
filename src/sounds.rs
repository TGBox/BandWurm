//! Short tones for what happens in the game, generated without sound files.

use std::time::Duration;

use bevy::audio::Volume;
use bevy::prelude::*;

use crate::game_menu::Notice;
use crate::simulation::ActiveSimulation;

const VOLUME: f32 = 0.12;

pub struct SoundPlugin;

impl Plugin for SoundPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Muted>()
            .add_systems(Update, (toggle_sound, play_changes).chain());
    }
}

#[derive(Resource, Default)]
struct Muted(bool);

/// The parts of the game that make a sound when they change.
#[derive(Clone, Copy, PartialEq)]
struct Heard {
    generation: u32,
    buildings: usize,
    revision: u64,
    technologies: usize,
    has_won: bool,
}

/// Chooses the tones for a change as frequency and length in milliseconds.
fn tones(before: Heard, now: Heard) -> &'static [(f32, u64)] {
    if before.generation != now.generation {
        &[]
    } else if now.has_won && !before.has_won {
        &[(523.0, 900), (659.0, 900), (784.0, 900)]
    } else if now.technologies > before.technologies {
        &[(523.0, 350), (784.0, 350)]
    } else if now.buildings > before.buildings {
        &[(330.0, 60)]
    } else if now.buildings < before.buildings {
        &[(165.0, 90)]
    } else if now.revision != before.revision {
        &[(440.0, 40)]
    } else {
        &[]
    }
}

fn toggle_sound(
    keys: Res<ButtonInput<KeyCode>>,
    mut muted: ResMut<Muted>,
    mut notice: ResMut<Notice>,
) {
    if keys.just_pressed(KeyCode::KeyM) {
        muted.0 = !muted.0;
        notice.show(if muted.0 { "Ton aus" } else { "Ton an" });
    }
}

fn play_changes(
    mut commands: Commands,
    active: Res<ActiveSimulation>,
    muted: Res<Muted>,
    mut pitches: ResMut<Assets<Pitch>>,
    mut heard: Local<Option<Heard>>,
) {
    let simulation = active.get();
    let now = Heard {
        generation: active.generation(),
        buildings: simulation.buildings().count(),
        revision: simulation.buildings().revision(),
        technologies: simulation.research().completed_count(),
        has_won: simulation.won_at().is_some(),
    };
    let before = heard.replace(now).unwrap_or(now);
    if muted.0 {
        return;
    }
    for &(frequency, milliseconds) in tones(before, now) {
        let pitch = Pitch::new(frequency, Duration::from_millis(milliseconds));
        commands.spawn((
            AudioPlayer(pitches.add(pitch)),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(VOLUME)),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: Heard = Heard {
        generation: 0,
        buildings: 3,
        revision: 9,
        technologies: 1,
        has_won: false,
    };

    #[test]
    fn only_changes_within_a_game_are_heard() {
        assert!(tones(QUIET, QUIET).is_empty());
        let built = Heard {
            buildings: 4,
            revision: 10,
            ..QUIET
        };
        assert_eq!(tones(QUIET, built).len(), 1);
        let loaded = Heard {
            generation: 1,
            ..built
        };
        assert!(tones(QUIET, loaded).is_empty());
        let won = Heard {
            has_won: true,
            ..built
        };
        assert_eq!(tones(QUIET, won).len(), 3);
    }
}
