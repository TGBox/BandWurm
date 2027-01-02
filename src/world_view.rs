//! Draws the ground, the buildings and the player, and moves the camera.

use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_2;

use bandwurm_sim::{
    Building, BuildingId, BuildingKind, ChunkPos, Direction, ItemId, ItemShape, Ore, Simulation,
    Status, TilePos, CHUNK_SIZE, EXPLORED_RADIUS, PLAYER_HALF_SIZE,
};
use bevy::camera::ScalingMode;
use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;
use bevy::sprite_render::{TileData, TilemapChunk, TilemapChunkTileData};

use crate::placeholder_art::{self, GROUND_VARIANTS};
use crate::simulation::{tile_corner, units_to_pixels, ActiveSimulation, TILE_SIZE};

/// Largest visible area at zoom 1. Zoomed out fully it still fits the explored chunks.
const VIEW_SIZE: Vec2 = Vec2::new(1280.0, 720.0);
const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.25..=3.0;
const ZOOM_PER_LINE: f32 = 1.15;
const SCROLL_PIXELS_PER_LINE: f32 = 100.0;

const GROUND_LAYER: f32 = -10.0;
const PLAYER_LAYER: f32 = 10.0;

pub struct WorldViewPlugin;

impl Plugin for WorldViewPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, load_art)
            .add_systems(Startup, spawn_camera_and_player)
            .add_systems(
                Update,
                (
                    draw_ground,
                    redraw_mined_ground,
                    (draw_buildings, update_status_lights).chain(),
                    (draw_wires, draw_tunnels),
                    (move_player_and_camera, zoom_camera).chain(),
                ),
            );
    }
}

#[derive(Resource)]
pub struct Art {
    ground: Handle<Image>,
    plate: Handle<Image>,
    arrow: Handle<Image>,
    items: HashMap<ItemShape, Handle<Image>>,
}

impl Art {
    /// The icon of an item and the color to tint it with.
    pub fn item_icon(&self, simulation: &Simulation, item: ItemId) -> (Handle<Image>, Color) {
        let definition = simulation.content().item(item);
        let (red, green, blue) = definition.color;
        let image = self.items.get(&definition.shape).cloned();
        (image.unwrap_or_default(), Color::srgb_u8(red, green, blue))
    }
}

#[derive(Component)]
struct GroundChunk {
    position: ChunkPos,
    /// Used up ore tiles when the chunk was drawn.
    exhausted: u32,
}

/// A light that shows whether the building on a tile works.
#[derive(Component)]
struct StatusLight(TilePos);

#[derive(Component)]
struct PlayerSprite;

fn load_art(
    mut commands: Commands,
    active: Res<ActiveSimulation>,
    mut images: ResMut<Assets<Image>>,
) {
    let content = active.get().content();
    let ore_colors = Ore::ALL.map(|ore| {
        let (red, green, blue) = content.item(content.ore_item(ore)).color;
        Srgba::rgb_u8(red, green, blue)
    });
    commands.insert_resource(Art {
        ground: images.add(placeholder_art::ground_tileset(&ore_colors)),
        plate: images.add(placeholder_art::building_plate()),
        arrow: images.add(placeholder_art::arrow()),
        items: ItemShape::ALL
            .map(|shape| (shape, images.add(placeholder_art::item_icon(shape))))
            .into(),
    });
}

fn spawn_camera_and_player(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Projection::Orthographic(OrthographicProjection {
            scaling_mode: ScalingMode::AutoMax {
                max_width: VIEW_SIZE.x,
                max_height: VIEW_SIZE.y,
            },
            ..OrthographicProjection::default_2d()
        }),
    ));
    commands.spawn((
        PlayerSprite,
        Sprite::from_color(
            Color::srgb_u8(122, 162, 247),
            Vec2::splat(units_to_pixels(PLAYER_HALF_SIZE * 2)),
        ),
        Transform::from_xyz(0.0, 0.0, PLAYER_LAYER),
    ));
}

fn building_color(kind: BuildingKind) -> Color {
    match kind {
        BuildingKind::Belt => Color::srgb_u8(200, 170, 70),
        BuildingKind::Inserter => Color::srgb_u8(170, 200, 90),
        BuildingKind::Drill => Color::srgb_u8(115, 160, 110),
        BuildingKind::Furnace => Color::srgb_u8(190, 110, 90),
        BuildingKind::Assembler => Color::srgb_u8(110, 130, 190),
        BuildingKind::Chest => Color::srgb_u8(150, 115, 80),
        BuildingKind::Pole => Color::srgb_u8(165, 125, 85),
        BuildingKind::Generator => Color::srgb_u8(200, 95, 60),
        BuildingKind::Lab => Color::srgb_u8(150, 110, 200),
        BuildingKind::Splitter => Color::srgb_u8(225, 205, 120),
        BuildingKind::Tunnel => Color::srgb_u8(135, 110, 50),
    }
}

/// Spawns ground around the player and removes ground that is far away.
fn draw_ground(
    mut commands: Commands,
    active: Res<ActiveSimulation>,
    art: Res<Art>,
    chunks: Query<(Entity, &GroundChunk)>,
    mut drawn: Local<Option<(u32, ChunkPos)>>,
) {
    let simulation = active.get();
    let center = simulation.player().tile().chunk();
    let current = Some((active.generation(), center));
    if *drawn == current {
        return;
    }
    let is_new_game = drawn.is_some_and(|(generation, _)| generation != active.generation());
    *drawn = current;

    let wanted: HashSet<ChunkPos> = center.neighborhood(EXPLORED_RADIUS).collect();
    let mut present = HashSet::new();
    for (entity, chunk) in &chunks {
        if wanted.contains(&chunk.position) && !is_new_game {
            present.insert(chunk.position);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for &chunk in wanted.difference(&present) {
        let center = tile_corner(chunk.origin()) + CHUNK_SIZE as f32 * TILE_SIZE / 2.0;
        commands.spawn((
            GroundChunk {
                position: chunk,
                exhausted: simulation.map().exhausted_tiles(chunk),
            },
            TilemapChunk {
                chunk_size: UVec2::splat(CHUNK_SIZE as u32),
                tile_display_size: UVec2::splat(TILE_SIZE as u32),
                tileset: art.ground.clone(),
                ..default()
            },
            ground_tiles(simulation, chunk),
            Transform::from_translation(center.extend(GROUND_LAYER)),
        ));
    }
}

/// Updates chunks in which ore has been used up.
fn redraw_mined_ground(
    active: Res<ActiveSimulation>,
    mut chunks: Query<(&mut GroundChunk, &mut TilemapChunkTileData)>,
) {
    let simulation = active.get();
    for (mut chunk, mut tiles) in &mut chunks {
        let exhausted = simulation.map().exhausted_tiles(chunk.position);
        if chunk.exhausted != exhausted {
            chunk.exhausted = exhausted;
            *tiles = ground_tiles(simulation, chunk.position);
        }
    }
}

fn ground_tiles(simulation: &Simulation, chunk: ChunkPos) -> TilemapChunkTileData {
    let tiles = chunk.tiles().map(|tile| {
        let index = match simulation.map().deposit(tile) {
            Some(deposit) => GROUND_VARIANTS + deposit.ore as u16,
            None => {
                let noise = placeholder_art::noise(0, tile.x as usize, tile.y as usize);
                noise as u16 % GROUND_VARIANTS
            }
        };
        Some(TileData::from_tileset_index(index))
    });
    TilemapChunkTileData(tiles.collect())
}

/// Updates the sprites of buildings that were added, rotated or removed.
fn draw_buildings(
    mut commands: Commands,
    active: Res<ActiveSimulation>,
    art: Res<Art>,
    mut sprites: Local<HashMap<BuildingId, (Entity, Building)>>,
    mut drawn: Local<(u32, u64)>,
) {
    let buildings = active.get().buildings();
    let current = (active.generation(), buildings.revision());
    if *drawn == current {
        return;
    }
    *drawn = current;

    sprites.retain(|id, (entity, drawn)| {
        let is_current = buildings.get(*id) == Some(drawn);
        if !is_current {
            commands.entity(*entity).despawn();
        }
        is_current
    });
    for (id, building) in buildings.iter() {
        if sprites.contains_key(&id) {
            continue;
        }
        let position = tile_corner(building.origin) + building_extent(building.kind) / 2.0;
        let mut entity = commands.spawn(Transform::from_translation(position.extend(0.0)));
        insert_building_art(
            &mut entity,
            &art,
            building.kind,
            building.direction,
            building_color(building.kind),
        );
        if active.get().status(building.origin).is_some() {
            let corner = Vec2::splat(6.0) - building_extent(building.kind) / 2.0;
            entity.with_child((
                StatusLight(building.origin),
                Sprite::from_color(Color::WHITE, Vec2::splat(5.0)),
                Transform::from_translation(corner.extend(0.2)),
            ));
        }
        sprites.insert(id, (entity.id(), building.clone()));
    }
}

fn draw_wires(active: Res<ActiveSimulation>, mut gizmos: Gizmos) {
    let center = |tile| tile_corner(tile) + TILE_SIZE / 2.0;
    for &(from, to) in active.get().power().wires() {
        gizmos.line_2d(center(from), center(to), Color::srgb_u8(215, 150, 90));
    }
}

/// Connects the ends of every tunnel with a dashed line.
fn draw_tunnels(active: Res<ActiveSimulation>, mut gizmos: Gizmos) {
    for (entrance, exit) in active.get().belts().tunnels() {
        let start = tile_corner(entrance) + TILE_SIZE / 2.0;
        let end = tile_corner(exit) + TILE_SIZE / 2.0;
        let dashes = (start.distance(end) / 8.0) as usize;
        for dash in (1..dashes).step_by(2) {
            let point = |index: usize| start.lerp(end, index as f32 / dashes as f32);
            let color = Color::srgba(0.95, 0.85, 0.4, 0.6);
            gizmos.line_2d(point(dash), point(dash + 1), color);
        }
    }
}

/// Green while working, yellow while waiting, red if the player has to act.
fn update_status_lights(
    active: Res<ActiveSimulation>,
    mut lights: Query<(&StatusLight, &mut Sprite)>,
) {
    for (light, mut sprite) in &mut lights {
        let color = match active.get().status(light.0) {
            Some(Status::Working) => Color::srgb(0.3, 1.0, 0.4),
            Some(
                Status::Waiting
                | Status::MissingItems
                | Status::OutputFull
                | Status::NoResearch
                | Status::LowPower,
            ) => Color::srgb(1.0, 0.85, 0.3),
            _ => Color::srgb(1.0, 0.25, 0.2),
        };
        if sprite.color != color {
            sprite.color = color;
        }
    }
}

/// Width and height of a building in world pixels.
pub fn building_extent(kind: BuildingKind) -> Vec2 {
    Vec2::splat(kind.size() as f32 * TILE_SIZE)
}

/// Gives an entity the look of a building, with an arrow if it faces a direction.
pub fn insert_building_art(
    entity: &mut EntityCommands,
    art: &Art,
    kind: BuildingKind,
    direction: Direction,
    color: Color,
) {
    entity.insert(Sprite {
        image: art.plate.clone(),
        custom_size: Some(if kind == BuildingKind::Pole {
            Vec2::splat(TILE_SIZE * 0.4)
        } else {
            building_extent(kind)
        }),
        color,
        ..default()
    });
    let building = Building {
        kind,
        origin: TilePos::default(),
        direction,
    };
    if let Some(output) = building.output_tile() {
        // The arrow lies on the tile through which items leave the building.
        let exit = tile_corner(output.neighbor(direction.opposite())) + TILE_SIZE / 2.0;
        let position = exit - building_extent(kind) / 2.0;
        let quarter_turns = match direction {
            Direction::North => 0.0,
            Direction::East => 1.0,
            Direction::South => 2.0,
            Direction::West => 3.0,
        };
        entity.with_child((
            Sprite {
                image: art.arrow.clone(),
                custom_size: Some(Vec2::splat(TILE_SIZE)),
                color: Color::srgba(0.1, 0.1, 0.14, color.alpha()),
                ..default()
            },
            Transform::from_translation(position.extend(0.1))
                .with_rotation(Quat::from_rotation_z(-FRAC_PI_2 * quarter_turns)),
        ));
    }
}

fn move_player_and_camera(
    time: Res<Time<Fixed>>,
    active: Res<ActiveSimulation>,
    mut player: Single<&mut Transform, With<PlayerSprite>>,
    mut camera: Single<&mut Transform, (With<Camera2d>, Without<PlayerSprite>)>,
) {
    let position = active.smooth_player_position(time.overstep_fraction());
    player.translation = position.extend(player.translation.z);
    camera.translation = position.extend(camera.translation.z);
}

fn zoom_camera(
    scroll: Res<AccumulatedMouseScroll>,
    mut projection: Single<&mut Projection, With<Camera2d>>,
) {
    if scroll.delta.y == 0.0 {
        return;
    }
    let lines = match scroll.unit {
        MouseScrollUnit::Line => scroll.delta.y,
        MouseScrollUnit::Pixel => scroll.delta.y / SCROLL_PIXELS_PER_LINE,
    };
    if let Projection::Orthographic(view) = projection.as_mut() {
        view.scale =
            (view.scale * ZOOM_PER_LINE.powf(-lines)).clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoomed_out_view_stays_inside_explored_chunks() {
        let explored = (EXPLORED_RADIUS * CHUNK_SIZE) as f32 * TILE_SIZE;
        let farthest_view = VIEW_SIZE.max_element() * ZOOM_RANGE.end() / 2.0;
        assert!(farthest_view <= explored);
    }
}
