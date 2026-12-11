//! Textures drawn in code at startup (no image files).
//!
//! Each texture is a mostly-light greyscale pattern. A material multiplies it by
//! its `base_color`, so one texture can be tinted many ways, and `uv_transform`
//! repeats it across large surfaces.

use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

#[derive(Resource, Clone)]
pub struct Textures {
    /// Concrete floor tiles with speckles and seams (one texture = 2 x 2 tiles).
    pub floor: Handle<Image>,
    /// Painted wall with faint vertical panel seams.
    pub wall: Handle<Image>,
    /// Cardboard: fibres, stains and worn edges.
    pub cardboard: Handle<Image>,
    /// Wood grain (four boards' worth of tone variation).
    pub wood: Handle<Image>,
    /// Diamond-plate metal.
    pub plate: Handle<Image>,
    /// Brushed metal.
    pub brushed: Handle<Image>,
    /// Plain fine noise, for anything that just needs to look less flat.
    pub grain: Handle<Image>,
    /// The outdoor ground: grass, dirt paths and sand, painted in one piece.
    pub ground: Handle<Image>,
}

pub struct TexturesPlugin;

impl Plugin for TexturesPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PreStartup, make_textures);
    }
}

fn make_textures(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let ground = images.add(crate::outdoor::ground_image());
    let mut add = |size: u32, f: &dyn Fn(f32, f32) -> f32| images.add(paint(size, f));
    let textures = Textures {
        floor: add(512, &floor),
        wall: add(256, &wall),
        cardboard: add(256, &cardboard),
        wood: add(256, &wood),
        plate: add(256, &plate),
        brushed: add(256, &brushed),
        grain: add(256, &|u, v| 0.93 + 0.07 * fbm(u * 24.0, v * 24.0, 3, 24)),
        ground,
    };
    commands.insert_resource(textures);
}

/// Render a greyscale texture by evaluating `f(u, v)` (u, v in 0..1) per pixel.
fn paint(size: u32, f: &dyn Fn(f32, f32) -> f32) -> Image {
    let mut data = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let v = f(x as f32 / size as f32, y as f32 / size as f32).clamp(0.0, 1.0);
            let c = (v * 255.0) as u8;
            data.extend_from_slice(&[c, c, c, 255]);
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    image
}

// ---------- noise ----------

pub fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393) ^ (y as u32).wrapping_mul(668_265_263);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    (h ^ (h >> 16)) as f32 / u32::MAX as f32
}

/// Smooth value noise that tiles every `period` cells.
pub fn noise(x: f32, y: f32, period: i32) -> f32 {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - xi as f32, y - yi as f32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let w = |a: i32| a.rem_euclid(period);
    let h = |a: i32, b: i32| hash(w(a), w(b));
    let top = h(xi, yi) + (h(xi + 1, yi) - h(xi, yi)) * s(fx);
    let bot = h(xi, yi + 1) + (h(xi + 1, yi + 1) - h(xi, yi + 1)) * s(fx);
    top + (bot - top) * s(fy)
}

/// A few octaves of noise; still tiles because each octave doubles the period.
pub fn fbm(x: f32, y: f32, octaves: u32, period: i32) -> f32 {
    let (mut sum, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
    for i in 0..octaves {
        sum += amp * noise(x * freq, y * freq, period << i);
        norm += amp;
        amp *= 0.5;
        freq *= 2.0;
    }
    sum / norm
}

/// Distance (in uv units) from the nearest grid line, for `n` cells per side.
fn seam(t: f32, n: f32) -> f32 {
    let c = (t * n).fract();
    c.min(1.0 - c) / n
}

// ---------- patterns ----------

fn floor(u: f32, v: f32) -> f32 {
    let blotch = fbm(u * 6.0, v * 6.0, 4, 6);
    let speck = hash((u * 512.0) as i32, (v * 512.0) as i32);
    let mut c = 0.86 + 0.1 * blotch;
    if speck > 0.97 {
        c -= 0.12;
    } else if speck < 0.02 {
        c += 0.06;
    }
    // 2 x 2 tiles per texture, with soft dark seams
    let d = seam(u, 2.0).min(seam(v, 2.0));
    if d < 0.004 {
        c *= 0.78;
    } else if d < 0.008 {
        c *= 0.92;
    }
    c
}

fn wall(u: f32, v: f32) -> f32 {
    let mut c = 0.93 + 0.06 * fbm(u * 8.0, v * 8.0, 3, 8);
    // vertical panel seams
    let d = seam(u, 2.0);
    if d < 0.003 {
        c *= 0.85;
    }
    c
}

fn cardboard(u: f32, v: f32) -> f32 {
    // paper fibres, a few soft stains, and slightly darker worn edges
    let fibre = fbm(u * 6.0, v * 40.0, 3, 6) * 0.08;
    let stain = fbm(u * 3.0 + 7.0, v * 3.0, 3, 3) * 0.1;
    let edge = seam(u, 1.0).min(seam(v, 1.0));
    let wear = if edge < 0.03 { 0.06 * (1.0 - edge / 0.03) } else { 0.0 };
    0.86 + fibre + stain - wear
}

fn wood(u: f32, v: f32) -> f32 {
    // 4 planks along v, grain running along u
    let plank = (v * 4.0).floor();
    let offset = hash(plank as i32, 3) * 10.0;
    let grain = fbm(u * 2.0 + offset, v * 48.0, 3, 2);
    let rings = ((grain * 14.0).fract() - 0.5).abs() * 0.18;
    let tone = 0.82 + 0.1 * hash(plank as i32, 9);
    tone + rings - 0.05
}

fn plate(u: f32, v: f32) -> f32 {
    // staggered raised diamonds (lighter) on brushed metal
    let n = 8.0;
    let (x, y) = (u * n, v * n);
    let row = y.floor();
    let x = x + if row as i32 % 2 == 0 { 0.0 } else { 0.5 };
    let (cx, cy) = (x.fract() - 0.5, y.fract() - 0.5);
    // a thin diagonal lozenge, alternating direction per row
    let (a, b) = if row as i32 % 2 == 0 { (cx + cy, cx - cy) } else { (cx - cy, cx + cy) };
    let diamond = a.abs() < 0.32 && b.abs() < 0.07;
    let base = brushed(u, v);
    if diamond { base + 0.12 } else { base }
}

fn brushed(u: f32, v: f32) -> f32 {
    0.86 + 0.08 * fbm(u * 2.0, v * 96.0, 2, 2)
}
