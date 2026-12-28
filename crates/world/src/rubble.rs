//! Loose stones: thick at cliff feet and plateau edges, sparse on open sand.
//! They wear the ground material, so light and fog of war treat them alike.

use bevy::math::{Vec2, Vec3};
use bevy::mesh::VertexAttributeValues;
use bevy::prelude::*;
use dryline_sim::{Ground, Tile, V2};
use dryline_view::Quality;

use crate::material::SandMaterial;
use crate::noise::hash;
use crate::scene::Terrain;
use crate::shape::Shape;
use crate::terrain::{Heightfield, MeshData};

const VARIANTS: usize = 5;

pub fn scatter(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<SandMaterial>,
    shape: &Shape,
    field: &Heightfield,
    quality: Quality,
) {
    let stones: Vec<_> = (0..VARIANTS).map(|v| meshes.add(stone(v as i32))).collect();
    let density = if quality == Quality::Low { 0.4 } else { 1.0 };
    let map = shape.map;
    for y in 0..map.height {
        for x in 0..map.width {
            let Some(&cell) = map.get(Tile::new(x, y)) else { continue };
            for k in 0..7 {
                let r = |n: i32| hash(x, y, 300 + k * 8 + n);
                let p = Vec2::new(x as f32 + r(0), y as f32 + r(1));
                let near_cliff = shape.cliff_depth(p);
                let rock = shape.rock(p);
                // Where it lies, how likely and how big.
                let (at, chance, size) = if cell.ground == Ground::Cliff {
                    if shape.mesa(p) < 0.12 {
                        continue;
                    }
                    (Vec3::new(p.x, shape.mesa_top(p), p.y), 0.35, 0.05 + 0.13 * r(2) * r(2))
                } else if near_cliff > -0.55 {
                    (shape.point(p), 0.75, 0.05 + 0.17 * r(2) * r(2))
                } else if (0.25..0.55).contains(&rock) {
                    (shape.point(p), 0.4, 0.035 + 0.11 * r(2) * r(2))
                } else if cell.ground == Ground::Rock {
                    // Chips on the plateaus, too small to look like obstacles.
                    (shape.point(p), 0.22, 0.02 + 0.04 * r(2) * r(2))
                } else if cell.glass == 0 && map.elevation(V2::new(p.x, p.y)) >= 0.0 {
                    // Pebbles gather in drifts.
                    let drift = crate::noise::fbm(p * 0.23, 2, 0);
                    (shape.point(p), if drift > 0.56 { 0.45 } else { 0.03 }, 0.025 + 0.05 * r(2) * r(2))
                } else {
                    continue;
                };
                if r(3) > chance * density {
                    continue;
                }
                let ground = if cell.ground == Ground::Cliff { at.y } else { field.sample(p) };
                commands.spawn((
                    Terrain,
                    Mesh3d(stones[(r(4) * VARIANTS as f32) as usize % VARIANTS].clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_xyz(p.x, ground + size * 0.12, p.y)
                        .with_rotation(Quat::from_euler(EulerRot::YXZ, r(5) * 6.3, (r(6) - 0.5) * 0.5, 0.0))
                        .with_scale(Vec3::new(size, size * (0.5 + 0.4 * r(7)), size)),
                ));
            }
        }
    }
}

/// A faceted lump of unit radius.
fn stone(seed: i32) -> Mesh {
    let base = Sphere::new(1.0).mesh().ico(1).expect("low subdivision");
    let Some(VertexAttributeValues::Float32x3(points)) = base.attribute(Mesh::ATTRIBUTE_POSITION) else {
        unreachable!("spheres have positions");
    };
    let lumpy: Vec<Vec3> = points
        .iter()
        .enumerate()
        .map(|(i, &p)| Vec3::from(p) * (0.6 + 0.8 * hash(seed, i as i32, 71)))
        .collect();
    let mut data = MeshData::default();
    let indices: Vec<usize> = base.indices().expect("indexed").iter().collect();
    for face in indices.chunks_exact(3) {
        let corners = [lumpy[face[0]], lumpy[face[1]], lumpy[face[2]]];
        let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]).normalize_or_zero();
        // Marked as rock wall: stone texture from every side, no ripples.
        let color = corners.map(|c| [1.0, 1.0, (0.75 + c.y * 0.35).clamp(0.4, 1.0), 0.0]);
        data.triangle(corners, [normal; 3], color);
    }
    data.build()
}
