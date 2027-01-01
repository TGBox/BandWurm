//! Draws the items that travel on belts.

use bandwurm_sim::{BeltItem, Direction, Item, Lane, UNITS_PER_TILE};
use bevy::prelude::*;

use crate::simulation::{tile_corner, ActiveSimulation, TILE_SIZE};

const ITEM_LAYER: f32 = 1.0;
const ITEM_SIZE: f32 = TILE_SIZE * 0.25;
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

pub fn item_name(item: Item) -> &'static str {
    match item {
        Item::IronOre => "Eisenerz",
        Item::CopperOre => "Kupfererz",
        Item::Coal => "Kohle",
    }
}

pub fn item_color(item: Item) -> Color {
    match item {
        Item::IronOre => Color::srgb_u8(140, 170, 200),
        Item::CopperOre => Color::srgb_u8(220, 130, 80),
        Item::Coal => Color::srgb_u8(40, 40, 46),
    }
}

type CameraOnly = (With<Camera2d>, Without<ItemSprite>);

fn draw_belt_items(
    mut commands: Commands,
    active: Res<ActiveSimulation>,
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
    let mut visible_items = active
        .get()
        .belts()
        .items()
        .filter(|belt_item| visible_area.contains(tile_corner(belt_item.tile)))
        .map(|belt_item| (position_on_belt(&belt_item), belt_item.item));
    for (mut transform, mut sprite, mut visibility) in &mut sprites {
        match visible_items.next() {
            Some((position, item)) => {
                transform.translation = position.extend(ITEM_LAYER);
                sprite.color = item_color(item);
                visibility.set_if_neq(Visibility::Inherited);
            }
            None => {
                visibility.set_if_neq(Visibility::Hidden);
            }
        }
    }
    let missing: Vec<_> = visible_items
        .map(|(position, item)| {
            (
                ItemSprite,
                Sprite::from_color(item_color(item), Vec2::splat(ITEM_SIZE)),
                Transform::from_translation(position.extend(ITEM_LAYER)),
            )
        })
        .collect();
    commands.spawn_batch(missing);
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
    use bandwurm_sim::TilePos;

    fn position(tile: TilePos, entry: Direction, direction: Direction, offset: i32) -> Vec2 {
        position_on_belt(&BeltItem {
            item: Item::Coal,
            tile,
            lane: Lane::Left,
            entry,
            direction,
            offset,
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
