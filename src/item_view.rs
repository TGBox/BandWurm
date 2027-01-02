//! Draws the items on belts and in the hands of inserters.

use bandwurm_sim::{BeltItem, Direction, ItemId, Lane, Simulation, UNITS_PER_TILE};
use bevy::prelude::*;

use crate::simulation::{tile_corner, ActiveSimulation, TILE_SIZE};
use crate::world_view::Art;

const ITEM_LAYER: f32 = 1.0;
const ITEM_SIZE: f32 = TILE_SIZE * 0.34;
/// Distance of a lane from the center of the belt.
const LANE_DISTANCE: f32 = TILE_SIZE * 0.2;

pub struct ItemViewPlugin;

impl Plugin for ItemViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, draw_belt_items);
    }
}

/// A sprite that shows a different item whenever needed.
#[derive(Component)]
struct ItemSprite;

type CameraOnly = (With<Camera2d>, Without<ItemSprite>);

fn draw_belt_items(
    mut commands: Commands,
    active: Res<ActiveSimulation>,
    art: Res<Art>,
    camera: Single<(&Projection, &Transform), CameraOnly>,
    mut sprites: Query<(&mut Transform, &mut Sprite, &mut Visibility), With<ItemSprite>>,
) {
    let (projection, camera_transform) = *camera;
    let Projection::Orthographic(view) = projection else {
        return;
    };
    let center = camera_transform.translation.truncate();
    let visible_area =
        Rect::from_corners(view.area.min + center, view.area.max + center).inflate(TILE_SIZE);

    // Checking the tile first skips the curve calculation for most items.
    let simulation = active.get();
    let mut visible_items = simulation
        .belts()
        .items()
        .filter(|belt_item| {
            !belt_item.is_hidden && visible_area.contains(tile_corner(belt_item.tile))
        })
        .map(|belt_item| (position_on_belt(&belt_item), belt_item.item))
        .chain(held_items(simulation).filter(|(position, _)| visible_area.contains(*position)));
    for (mut transform, mut sprite, mut visibility) in &mut sprites {
        match visible_items.next() {
            Some((position, item)) => {
                transform.translation = position.extend(ITEM_LAYER);
                (sprite.image, sprite.color) = art.item_icon(simulation, item);
                visibility.set_if_neq(Visibility::Inherited);
            }
            None => {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
    let missing: Vec<_> = visible_items
        .map(|(position, item)| {
            let (image, color) = art.item_icon(simulation, item);
            (
                ItemSprite,
                Sprite {
                    image,
                    color,
                    custom_size: Some(Vec2::splat(ITEM_SIZE)),
                    ..default()
                },
                Transform::from_translation(position.extend(ITEM_LAYER)),
            )
        })
        .collect();
    commands.spawn_batch(missing);
}

/// Items carried by inserters with their positions in world pixels.
fn held_items(simulation: &Simulation) -> impl Iterator<Item = (Vec2, ItemId)> + '_ {
    simulation.buildings().iter().filter_map(|(id, building)| {
        let inserter = simulation.production().inserter(id)?;
        let item = inserter.held()?;
        let reach = (inserter.arm_position() * 2.0 - 1.0) * TILE_SIZE;
        let center = tile_corner(building.origin) + TILE_SIZE / 2.0;
        Some((center + direction_vector(building.direction) * reach, item))
    })
}

/// The unit vector that points in a direction.
pub fn direction_vector(direction: Direction) -> Vec2 {
    match direction {
        Direction::North => Vec2::Y,
        Direction::East => Vec2::X,
        Direction::South => Vec2::NEG_Y,
        Direction::West => Vec2::NEG_X,
    }
}

/// Where an item on a belt is drawn, in world pixels.
fn position_on_belt(belt_item: &BeltItem) -> Vec2 {
    let center = tile_corner(belt_item.tile) + TILE_SIZE / 2.0;
    let half = TILE_SIZE / 2.0;
    let progress = 1.0 - belt_item.offset as f32 / UNITS_PER_TILE as f32;
    let entry = direction_vector(belt_item.entry);
    let exit = direction_vector(belt_item.direction);
    let to_left = match belt_item.lane {
        Lane::Left => LANE_DISTANCE,
        Lane::Right => -LANE_DISTANCE,
    };
    if belt_item.entry == belt_item.direction {
        return center + exit * (progress - 0.5) * TILE_SIZE + exit.perp() * to_left;
    }
    // Curves run on a quarter circle around the inner corner of the tile.
    let corner = center + (exit - entry) * half;
    let turns_left = entry.perp() == exit;
    let radius = half - if turns_left { to_left } else { -to_left };
    let angle = progress * std::f32::consts::FRAC_PI_2;
    corner + (entry * angle.sin() - exit * angle.cos()) * radius
}

#[cfg(test)]
mod tests {
    use super::*;
    use bandwurm_sim::{Content, TilePos};

    fn position(tile: TilePos, entry: Direction, direction: Direction, offset: i32) -> Vec2 {
        let item = Content::standard().item_by_key("coal").expect("known item");
        position_on_belt(&BeltItem {
            item,
            tile,
            lane: Lane::Left,
            entry,
            direction,
            offset,
            is_hidden: false,
        })
    }

    #[test]
    fn items_cross_tile_borders_without_a_jump() {
        let curve = TilePos::new(3, 3);
        let directions = [
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
        ];
        for entry in directions {
            for exit in [entry, entry.clockwise(), entry.counterclockwise()] {
                let before = position(curve.neighbor(entry.opposite()), entry, entry, 0);
                let entering = position(curve, entry, exit, UNITS_PER_TILE);
                assert!(before.distance(entering) < 0.01, "{entry:?} to {exit:?}");
                let leaving = position(curve, entry, exit, 0);
                let after = position(curve.neighbor(exit), exit, exit, UNITS_PER_TILE);
                assert!(leaving.distance(after) < 0.01, "{entry:?} to {exit:?}");
            }
        }
    }
}
