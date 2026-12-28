//! Meshes: the continuous ground out to the horizon and the cliff mesas.

use bevy::asset::RenderAssetUsages;
use bevy::math::{Vec2, Vec3};
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::Mesh;
use dryline_sim::{Ground, Tile};

use crate::shape::{HORIZON, Shape, smooth};

/// Quads per side of one culling chunk.
const CHUNK: usize = 96;

/// Heights on a tensor grid: fine over the map, coarsening towards the horizon.
pub struct Heightfield {
    xs: Vec<f32>,
    zs: Vec<f32>,
    heights: Vec<f32>,
}

fn lines(length: i32, per_tile: u32) -> Vec<f32> {
    let step = 1.0 / per_tile as f32;
    let mut outer = Vec::new();
    let (mut d, mut grow) = (0.0, step);
    while d < HORIZON {
        grow = (grow * 1.09).max(0.35);
        d += grow;
        outer.push(d);
    }
    let inner = (0..=length as u32 * per_tile).map(|i| i as f32 * step);
    let far = length as f32;
    outer.iter().rev().map(|d| -d).chain(inner).chain(outer.iter().map(|d| far + d)).collect()
}

impl Heightfield {
    pub fn new(shape: &Shape, per_tile: u32) -> Self {
        let xs = lines(shape.map.width, per_tile);
        let zs = lines(shape.map.height, per_tile);
        let heights = zs
            .iter()
            .flat_map(|&z| xs.iter().map(move |&x| Vec2::new(x, z)))
            .map(|p| shape.height(p))
            .collect();
        Self { xs, zs, heights }
    }

    fn at(&self, i: usize, j: usize) -> f32 {
        self.heights[j * self.xs.len() + i]
    }

    /// Height of the drawn triangle under `p`.
    pub fn sample(&self, p: Vec2) -> f32 {
        let find = |lines: &[f32], v: f32| {
            let i = lines.partition_point(|&l| l <= v).clamp(1, lines.len() - 1) - 1;
            (i, ((v - lines[i]) / (lines[i + 1] - lines[i])).clamp(0.0, 1.0))
        };
        let ((i, u), (j, v)) = (find(&self.xs, p.x), find(&self.zs, p.y));
        let (h00, h10) = (self.at(i, j), self.at(i + 1, j));
        let (h01, h11) = (self.at(i, j + 1), self.at(i + 1, j + 1));
        if u + v <= 1.0 {
            h00 + (h10 - h00) * u + (h01 - h00) * v
        } else {
            h11 + (h01 - h11) * (1.0 - u) + (h10 - h11) * (1.0 - v)
        }
    }

    /// Vertex colour carries material data: rock weight, wall, occlusion, crest.
    fn vertex(&self, shape: &Shape, i: usize, j: usize) -> ([f32; 3], [f32; 3], [f32; 4]) {
        let (nx, nz) = (self.xs.len(), self.zs.len());
        let (x, z, h) = (self.xs[i], self.zs[j], self.at(i, j));
        let (l, r) = (i.saturating_sub(1), (i + 1).min(nx - 1));
        let (u, d) = (j.saturating_sub(1), (j + 1).min(nz - 1));
        let dx = (self.at(r, j) - self.at(l, j)) / (self.xs[r] - self.xs[l]);
        let dz = (self.at(i, d) - self.at(i, u)) / (self.zs[d] - self.zs[u]);
        let normal = Vec3::new(-dx, 1.0, -dz).normalize();

        let p = Vec2::new(x, z);
        let inside = x > -2.0 && z > -2.0 && x < shape.size().x + 2.0 && z < shape.size().y + 2.0;
        let (mut around, mut ring) = (0.0, 0.0);
        if inside {
            for o in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
                around += self.sample(p + o * 0.7) - h;
                ring += self.sample(p + o * 0.25) - h;
            }
        }
        // Darker in hollows and at the foot of cliffs.
        let foot = if inside { smooth(-0.7, 0.05, shape.cliff_depth(p)) } else { 0.0 };
        let ao = 1.0 - (around / 4.0 * 0.9).clamp(0.0, 0.35) - foot * 0.35;
        let crest = (0.5 - ring * 6.0).clamp(0.0, 1.0);
        ([x, h, z], normal.to_array(), [shape.rock(p), 0.0, ao, crest])
    }

    pub fn meshes(&self, shape: &Shape) -> Vec<Mesh> {
        let (nx, nz) = (self.xs.len(), self.zs.len());
        let mut meshes = Vec::new();
        for z0 in (0..nz - 1).step_by(CHUNK) {
            for x0 in (0..nx - 1).step_by(CHUNK) {
                let (w, h) = (CHUNK.min(nx - 1 - x0) + 1, CHUNK.min(nz - 1 - z0) + 1);
                let mut data = MeshData::default();
                for j in 0..h {
                    for i in 0..w {
                        let (p, n, c) = self.vertex(shape, x0 + i, z0 + j);
                        data.push(p, n, c);
                    }
                }
                for j in 0..h as u32 - 1 {
                    for i in 0..w as u32 - 1 {
                        let a = j * w as u32 + i;
                        let b = a + w as u32;
                        data.indices.extend([a, b, a + 1, a + 1, b, b + 1]);
                    }
                }
                meshes.push(data.build());
            }
        }
        meshes
    }
}

#[derive(Default)]
pub struct MeshData {
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub colors: Vec<[f32; 4]>,
    pub indices: Vec<u32>,
}

impl MeshData {
    pub fn push(&mut self, p: [f32; 3], n: [f32; 3], c: [f32; 4]) {
        self.positions.push(p);
        self.normals.push(n);
        self.colors.push(c);
    }

    pub fn triangle(&mut self, p: [Vec3; 3], n: [Vec3; 3], c: [[f32; 4]; 3]) {
        let first = self.positions.len() as u32;
        for k in 0..3 {
            self.push(p[k].to_array(), n[k].to_array(), c[k]);
        }
        self.indices.extend([first, first + 1, first + 2]);
    }

    pub fn build(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_indices(Indices::U32(self.indices))
    }
}

/// Cliff mesas: flat stepped caps and vertical layered walls, cut by marching
/// squares from `Shape::mesa`. One mesh per 16x16 tile block.
pub fn cliffs(shape: &Shape, per_tile: u32) -> Vec<Mesh> {
    const BLOCK: i32 = 16;
    let map = shape.map;
    let mut meshes = Vec::new();
    for by in (0..map.height).step_by(BLOCK as usize) {
        for bx in (0..map.width).step_by(BLOCK as usize) {
            let mut data = MeshData::default();
            for y in by..(by + BLOCK).min(map.height) {
                for x in bx..(bx + BLOCK).min(map.width) {
                    if map.get(Tile::new(x, y)).is_some_and(|c| c.ground == Ground::Cliff) {
                        mesa_tile(&mut data, shape, x, y, per_tile);
                    }
                }
            }
            if !data.indices.is_empty() {
                meshes.push(data.build());
            }
        }
    }
    meshes
}

fn mesa_tile(data: &mut MeshData, shape: &Shape, x: i32, y: i32, n: u32) {
    let step = 1.0 / n as f32;
    let point = |i: u32, j: u32| Vec2::new(x as f32 + i as f32 * step, y as f32 + j as f32 * step);
    let field: Vec<f32> = (0..=n).flat_map(|j| (0..=n).map(move |i| (i, j))).map(|(i, j)| shape.mesa(point(i, j))).collect();
    for j in 0..n {
        for i in 0..n {
            // Counter-clockwise seen from above.
            let corners = [(i, j), (i, j + 1), (i + 1, j + 1), (i + 1, j)];
            let values = corners.map(|(i, j)| field[(j * (n + 1) + i) as usize]);
            let mut polygon: Vec<(Vec2, bool)> = Vec::with_capacity(6);
            for k in 0..4 {
                let (a, b) = (k, (k + 1) % 4);
                let (pa, pb) = (point(corners[a].0, corners[a].1), point(corners[b].0, corners[b].1));
                if values[a] > 0.0 {
                    polygon.push((pa, false));
                }
                if (values[a] > 0.0) != (values[b] > 0.0) {
                    polygon.push((pa.lerp(pb, values[a] / (values[a] - values[b])), true));
                }
            }
            if polygon.len() < 3 {
                continue;
            }
            for k in 1..polygon.len() - 1 {
                cap(data, shape, [polygon[0].0, polygon[k].0, polygon[k + 1].0]);
            }
            for k in 0..polygon.len() {
                let (a, b) = (polygon[k], polygon[(k + 1) % polygon.len()]);
                // Two crossings in a row are the outline.
                if a.1 && b.1 {
                    wall(data, shape, a.0, b.0);
                }
            }
        }
    }
}

fn cap(data: &mut MeshData, shape: &Shape, corners: [Vec2; 3]) {
    let position = corners.map(|p| Vec3::new(p.x, shape.mesa_top(p), p.y));
    let normal = corners.map(|p| {
        let e = 0.12;
        let dx = shape.mesa_top(p + Vec2::X * e) - shape.mesa_top(p - Vec2::X * e);
        let dz = shape.mesa_top(p + Vec2::Y * e) - shape.mesa_top(p - Vec2::Y * e);
        Vec3::new(-dx, 2.0 * e, -dz).normalize()
    });
    let color = corners.map(|p| {
        let rim = smooth(0.0, 0.35, shape.mesa(p));
        [1.0, 0.0, 0.9 + 0.1 * rim, 1.0 - rim]
    });
    data.triangle(position, normal, color);
}

fn wall(data: &mut MeshData, shape: &Shape, a: Vec2, b: Vec2) {
    const LAYERS: usize = 6;
    // Outward bulge of each ledge, bottom to top.
    const BULGE: [f32; LAYERS + 1] = [0.09, 0.02, 0.05, -0.02, 0.01, -0.06, -0.01];
    let column = |p: Vec2| {
        let e = 0.1;
        let gradient = Vec2::new(
            shape.mesa(p + Vec2::X * e) - shape.mesa(p - Vec2::X * e),
            shape.mesa(p + Vec2::Y * e) - shape.mesa(p - Vec2::Y * e),
        );
        let out = -gradient.normalize_or_zero();
        let (low, high) = (shape.height(p) - 0.12, shape.mesa_top(p));
        let points: [Vec3; LAYERS + 1] = std::array::from_fn(|k| {
            let t = k as f32 / LAYERS as f32;
            let rough = crate::noise::value(Vec2::new(p.x * 3.1 + p.y * 2.3, t * 7.0), 0) - 0.5;
            // Vertical flutes, always cut inwards so nothing overhangs open tiles.
            let flute = crate::noise::value(p * 4.7, 0).powi(2) * 0.13;
            let push = if k == LAYERS { 0.0 } else { BULGE[k] + rough * 0.09 - flute };
            let q = p + out * push;
            Vec3::new(q.x, low + (high - low) * t, q.y)
        });
        (points, Vec3::new(out.x, 0.0, out.y))
    };
    let (ca, cb) = (column(a), column(b));
    for k in 0..LAYERS {
        let quad = [ca.0[k], cb.0[k], cb.0[k + 1], ca.0[k + 1]];
        let shade = |k: usize| 0.45 + 0.55 * smooth(0.0, 0.6, k as f32 / LAYERS as f32);
        let color = |k: usize| [1.0, 1.0, shade(k), 0.0];
        let face = (quad[1] - quad[0]).cross(quad[3] - quad[0]).normalize_or_zero();
        let outward = if face.dot(ca.1) < 0.0 { -face } else { face };
        // Keep the front side outwards whichever way the segment runs.
        let order: [[usize; 3]; 2] = if face == outward { [[0, 1, 2], [0, 2, 3]] } else { [[0, 2, 1], [0, 3, 2]] };
        for tri in order {
            let levels = tri.map(|c| if c < 2 { k } else { k + 1 });
            data.triangle(tri.map(|c| quad[c]), [outward; 3], levels.map(color));
        }
    }
}
