//! Small helpers for building a scene out of primitive meshes.

use crate::textures::Textures;
use bevy::math::Affine2;
use bevy::prelude::*;
use std::f32::consts::{FRAC_PI_2, PI};

/// Axis-aligned obstacle footprint on the floor (XZ plane): (min, max).
#[derive(Resource, Default, Clone)]
pub struct Obstacles(pub Vec<(Vec2, Vec2)>);

/// Walkable surfaces above the floor (y = 0).
#[derive(Clone, Copy)]
pub enum Surface {
    /// A flat top at height `h`.
    Flat { min: Vec2, max: Vec2, h: f32 },
    /// A ramp rising linearly along +X from `h0` at `min.x` to `h1` at `max.x`.
    RampX { min: Vec2, max: Vec2, h0: f32, h1: f32 },
}

impl Surface {
    fn height_at(&self, p: Vec2) -> Option<f32> {
        let (min, max) = match *self {
            Surface::Flat { min, max, .. } | Surface::RampX { min, max, .. } => (min, max),
        };
        if p.x < min.x || p.x > max.x || p.y < min.y || p.y > max.y {
            return None;
        }
        Some(match *self {
            Surface::Flat { h, .. } => h,
            Surface::RampX { h0, h1, .. } => h0 + (h1 - h0) * (p.x - min.x) / (max.x - min.x),
        })
    }
}

/// Height map of the level: the bare ground (the rooms' floor, or the terrain
/// outdoors) plus every raised surface.
#[derive(Resource, Default, Clone)]
pub struct Ground(pub Vec<Surface>);

impl Ground {
    /// Ground height under a point on the floor plane (x, z).
    pub fn height_at(&self, p: Vec2) -> f32 {
        self.height_at_below(p, f32::INFINITY)
    }

    /// Highest surface under `p` that is no taller than `limit`.
    pub fn height_at_below(&self, p: Vec2, limit: f32) -> f32 {
        self.0
            .iter()
            .filter_map(|s| s.height_at(p))
            .filter(|h| *h <= limit)
            .fold(crate::outdoor::base_height(p), f32::max)
    }

    /// Footprints (min, max) of the parts of surfaces taller than `limit`:
    /// those are walls for something standing at `limit - step`.
    pub fn walls_above(&self, limit: f32) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
        self.0.iter().filter_map(move |s| match *s {
            Surface::Flat { min, max, h } => (h > limit).then_some((min, max)),
            Surface::RampX { min, max, h0, h1 } => {
                // the part of the ramp past the x where it gets taller than `limit`
                let t = ((limit - h0) / (h1 - h0)).clamp(0.0, 1.0);
                (t < 1.0).then(|| (Vec2::new(min.x + t * (max.x - min.x), min.y), max))
            }
        })
    }
}

pub struct Builder<'a, 'w, 's> {
    pub commands: &'a mut Commands<'w, 's>,
    pub meshes: &'a mut Assets<Mesh>,
    pub materials: &'a mut Assets<StandardMaterial>,
    pub obstacles: Vec<(Vec2, Vec2)>,
    pub ground: Vec<Surface>,
    pub tex: Textures,
}

impl<'a, 'w, 's> Builder<'a, 'w, 's> {
    pub fn new(
        commands: &'a mut Commands<'w, 's>,
        meshes: &'a mut Assets<Mesh>,
        materials: &'a mut Assets<StandardMaterial>,
        tex: &Textures,
    ) -> Self {
        Self {
            commands,
            meshes,
            materials,
            obstacles: Vec::new(),
            ground: Vec::new(),
            tex: tex.clone(),
        }
    }

    /// A matte-ish material.
    pub fn mat(&mut self, color: Color, roughness: f32, metallic: f32) -> Handle<StandardMaterial> {
        self.materials.add(StandardMaterial {
            base_color: color,
            perceptual_roughness: roughness,
            metallic,
            ..default()
        })
    }

    /// A material with a texture, repeated `tiles` times across each face.
    pub fn textured(
        &mut self,
        color: Color,
        texture: &Handle<Image>,
        tiles: Vec2,
        roughness: f32,
        metallic: f32,
    ) -> Handle<StandardMaterial> {
        self.materials.add(StandardMaterial {
            base_color: color,
            base_color_texture: Some(texture.clone()),
            uv_transform: Affine2::from_scale(tiles),
            perceptual_roughness: roughness,
            metallic,
            ..default()
        })
    }

    /// A glowing material.
    pub fn glow(&mut self, color: Color, strength: f32) -> Handle<StandardMaterial> {
        let lin = color.to_linear();
        self.materials.add(StandardMaterial {
            base_color: color,
            emissive: LinearRgba::rgb(lin.red * strength, lin.green * strength, lin.blue * strength),
            ..default()
        })
    }

    /// An empty transform node, optionally parented.
    pub fn group(&mut self, parent: Option<Entity>, t: Transform) -> Entity {
        let mut e = self.commands.spawn((t, Visibility::default()));
        if let Some(p) = parent {
            e.insert(ChildOf(p));
        }
        e.id()
    }

    /// A mesh, optionally parented.
    pub fn part(
        &mut self,
        parent: Option<Entity>,
        mesh: impl Into<Mesh>,
        mat: &Handle<StandardMaterial>,
        t: Transform,
    ) -> Entity {
        let mesh = self.meshes.add(mesh.into());
        let mut e = self
            .commands
            .spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), t));
        if let Some(p) = parent {
            e.insert(ChildOf(p));
        }
        e.id()
    }

    /// Cuboid of `size` centred at `pos`.
    pub fn cube(
        &mut self,
        parent: Option<Entity>,
        size: Vec3,
        pos: Vec3,
        mat: &Handle<StandardMaterial>,
    ) -> Entity {
        self.part(
            parent,
            Cuboid::from_size(size),
            mat,
            Transform::from_translation(pos),
        )
    }

    /// Register a floor obstacle by centre and half-extents.
    pub fn block(&mut self, center: Vec2, half: Vec2) {
        self.obstacles.push((center - half, center + half));
    }

    /// A box with rounded edges, built from 3 cuboids, 12 cylinders and 8 spheres.
    pub fn rounded_box(
        &mut self,
        parent: Option<Entity>,
        size: Vec3,
        r: f32,
        t: Transform,
        mat: &Handle<StandardMaterial>,
    ) -> Entity {
        let g = self.group(parent, t);
        let h = size / 2.0;
        let inner = h - Vec3::splat(r);
        self.cube(Some(g), Vec3::new(size.x, size.y - 2.0 * r, size.z - 2.0 * r), Vec3::ZERO, mat);
        self.cube(Some(g), Vec3::new(size.x - 2.0 * r, size.y, size.z - 2.0 * r), Vec3::ZERO, mat);
        self.cube(Some(g), Vec3::new(size.x - 2.0 * r, size.y - 2.0 * r, size.z), Vec3::ZERO, mat);
        for sa in [-1.0, 1.0] {
            for sb in [-1.0, 1.0] {
                // edges along X
                self.part(
                    Some(g),
                    Cylinder::new(r, inner.x * 2.0),
                    mat,
                    Transform::from_xyz(0.0, sa * inner.y, sb * inner.z)
                        .with_rotation(Quat::from_rotation_z(FRAC_PI_2)),
                );
                // edges along Y
                self.part(
                    Some(g),
                    Cylinder::new(r, inner.y * 2.0),
                    mat,
                    Transform::from_xyz(sa * inner.x, 0.0, sb * inner.z),
                );
                // edges along Z
                self.part(
                    Some(g),
                    Cylinder::new(r, inner.z * 2.0),
                    mat,
                    Transform::from_xyz(sa * inner.x, sb * inner.y, 0.0)
                        .with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
                );
                for sc in [-1.0, 1.0] {
                    self.part(
                        Some(g),
                        Sphere::new(r).mesh().uv(16, 8),
                        mat,
                        Transform::from_translation(inner * Vec3::new(sa, sb, sc)),
                    );
                }
            }
        }
        g
    }

    /// An arched frame in local XY facing +Z, base at y = 0.
    /// `width` is the opening width, `pillar` the straight height before the arch starts.
    pub fn arch(
        &mut self,
        t: Transform,
        width: f32,
        pillar: f32,
        thickness: f32,
        depth: f32,
        frame: &Handle<StandardMaterial>,
        inside: &Handle<StandardMaterial>,
    ) -> Entity {
        let g = self.group(None, t);
        for s in [-1.0, 1.0] {
            self.cube(
                Some(g),
                Vec3::new(thickness, pillar, depth),
                Vec3::new(s * (width + thickness) / 2.0, pillar / 2.0, depth / 2.0),
                frame,
            );
        }
        let r = (width + thickness) / 2.0;
        let n = 14;
        for i in 0..n {
            let a = PI * (i as f32 + 0.5) / n as f32;
            let len = PI * r / n as f32 * 1.12;
            self.part(
                Some(g),
                Cuboid::new(len, thickness, depth),
                frame,
                Transform::from_xyz(r * a.cos(), pillar + r * a.sin(), depth / 2.0)
                    .with_rotation(Quat::from_rotation_z(a + FRAC_PI_2)),
            );
        }
        // the "opening": a recessed panel shaped like the arch
        self.cube(
            Some(g),
            Vec3::new(width, pillar, 0.02),
            Vec3::new(0.0, pillar / 2.0, 0.01),
            inside,
        );
        self.part(
            Some(g),
            Cylinder::new(width / 2.0, 0.02),
            inside,
            Transform::from_xyz(0.0, pillar, 0.01).with_rotation(Quat::from_rotation_x(FRAC_PI_2)),
        );
        g
    }

    /// A wooden pallet of given footprint, top at y = 0.18.
    pub fn pallet(&mut self, center: Vec2, size: Vec2, wood: &Handle<StandardMaterial>) -> Entity {
        self.pallet_at(center.extend(0.0), size, wood)
    }

    /// A pallet standing at height `pos.z` (pos is x, z, base height).
    pub fn pallet_at(&mut self, pos: Vec3, size: Vec2, wood: &Handle<StandardMaterial>) -> Entity {
        let g = self.group(None, Transform::from_xyz(pos.x, pos.z, pos.y));
        // blocks
        for ix in [-1.0, 0.0, 1.0] {
            for iz in [-1.0, 0.0, 1.0] {
                self.cube(
                    Some(g),
                    Vec3::new(0.18, 0.1, 0.18),
                    Vec3::new(ix * (size.x / 2.0 - 0.12), 0.05, iz * (size.y / 2.0 - 0.12)),
                    wood,
                );
            }
        }
        // stringers + top slats
        for iz in [-1.0, 0.0, 1.0] {
            self.cube(
                Some(g),
                Vec3::new(size.x, 0.04, 0.22),
                Vec3::new(0.0, 0.12, iz * (size.y / 2.0 - 0.12)),
                wood,
            );
        }
        let slats = 7;
        for i in 0..slats {
            let x = -size.x / 2.0 + 0.1 + i as f32 * (size.x - 0.2) / (slats - 1) as f32;
            self.cube(Some(g), Vec3::new(0.2, 0.04, size.y), Vec3::new(x, 0.16, 0.0), wood);
        }
        g
    }
}
