//! Simple textures drawn in code until real sprites exist.

use bandwurm_sim::ItemShape;
use bevy::asset::RenderAssetUsages;
use bevy::image::ImageSampler;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// Edge length of all textures in texels.
const SIZE: usize = 16;
const TRANSPARENT: [u8; 4] = [0; 4];
const WHITE: [u8; 4] = [255; 4];

/// Number of ground variants at the start of the ground tileset.
pub const GROUND_VARIANTS: u16 = 4;

/// A tileset with the ground variants, followed by one layer per ore color.
pub fn ground_tileset(ore_colors: &[Srgba]) -> Image {
    let ground = |layer: usize, x: usize, y: usize| {
        let shade = (noise(layer, x, y) % 9) as u8;
        [44 + shade, 52 + shade, 40 + shade, 255]
    };
    let mut layers: Vec<Texture> = (0..usize::from(GROUND_VARIANTS))
        .map(|layer| texture(|x, y| ground(layer, x, y)))
        .collect();
    for (index, color) in ore_colors.iter().enumerate() {
        let layer = layers.len();
        // Ore lumps cover blocks of 2 by 2 texels.
        layers.push(texture(|x, y| {
            if noise(index + 20, x / 2, y / 2) % 5 < 2 {
                let light = 0.8 + (noise(index + 40, x, y) % 5) as f32 * 0.1;
                (*color * light).with_alpha(1.0).to_u8_array()
            } else {
                ground(layer, x, y)
            }
        }));
    }
    image(&layers)
}

/// A white plate with a darker border, meant to be tinted.
pub fn building_plate() -> Image {
    image(&[texture(|x, y| {
        let border = x == 0 || y == 0 || x == SIZE - 1 || y == SIZE - 1;
        if border {
            [110, 110, 110, 255]
        } else {
            WHITE
        }
    })])
}

/// A white arrow that points up, meant to be tinted.
pub fn arrow() -> Image {
    image(&[texture(|x, y| {
        let distance_from_axis = if x < SIZE / 2 {
            SIZE / 2 - 1 - x
        } else {
            x - SIZE / 2
        };
        let inside = (3..12).contains(&y) && distance_from_axis <= (y - 3) / 2;
        if inside {
            WHITE
        } else {
            TRANSPARENT
        }
    })])
}

/// The icon of an item in shades of white, meant to be tinted.
pub fn item_icon(shape: ItemShape) -> Image {
    image(&[texture(|x, y| {
        // Distances from the center in half texels.
        let dx = (2 * x as i32 - 15).abs();
        let dy = (2 * y as i32 - 15).abs();
        let distance_squared = dx * dx + dy * dy;
        let (inside, bright) = match shape {
            ItemShape::Lump => (
                distance_squared < 190,
                !noise(7, x / 2, y / 2).is_multiple_of(3),
            ),
            ItemShape::Plate => (dx < 14 && dy < 11, dx < 11 && dy < 8),
            ItemShape::Gear => {
                let tooth = (dx < 4 || dy < 4) && distance_squared < 230;
                let ring = (20..130).contains(&distance_squared);
                (
                    tooth && distance_squared > 20 || ring,
                    distance_squared > 60,
                )
            }
            ItemShape::Cable => (
                (x + 2 * y) % 6 < 4 && dx < 13 && dy < 13,
                (x + 2 * y) % 6 < 2,
            ),
            ItemShape::Flask => {
                let neck = dx < 4 && y < 6;
                let body = y >= 5 && dx < 2 * (y as i32 - 3) && y < 15;
                (neck || body, y > 8)
            }
            ItemShape::Core => (distance_squared < 200, distance_squared < 50),
            ItemShape::Chip => (
                dx < 10 && dy < 10 || (dx < 15 && y % 3 == 1),
                dx < 6 && dy < 6,
            ),
        };
        match (inside, bright) {
            (false, _) => TRANSPARENT,
            (true, true) => WHITE,
            (true, false) => [165, 165, 165, 255],
        }
    })])
}

type Texture = Vec<u8>;

/// Draws one texture. The first row is the top.
fn texture(color_at: impl Fn(usize, usize) -> [u8; 4]) -> Texture {
    (0..SIZE)
        .flat_map(|y| (0..SIZE).map(move |x| (x, y)))
        .flat_map(|(x, y)| color_at(x, y))
        .collect()
}

fn image(layers: &[Texture]) -> Image {
    let mut image = Image::new(
        Extent3d {
            width: SIZE as u32,
            height: SIZE as u32,
            depth_or_array_layers: layers.len() as u32,
        },
        TextureDimension::D2,
        layers.concat(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::nearest();
    image
}

/// Cheap noise for visuals only.
pub fn noise(seed: usize, x: usize, y: usize) -> usize {
    let mut value = (seed as u32).wrapping_mul(0x9e37_79b1)
        ^ (x as u32).wrapping_mul(0x85eb_ca77)
        ^ (y as u32).wrapping_mul(0xc2b2_ae3d);
    value = (value ^ (value >> 15)).wrapping_mul(0x2c1b_3c6d);
    value = (value ^ (value >> 12)).wrapping_mul(0x297a_2d39);
    (value ^ (value >> 15)) as usize
}
