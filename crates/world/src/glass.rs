//! Fulgurite: branching glass growing out of the sand, sized by what is left in each tile.

use bevy::light::NotShadowCaster;
use bevy::math::{Vec2, Vec3};
use bevy::prelude::*;
use dryline_view::{Quality, Sim};

use crate::knowledge::{FULL_GLASS, Knowledge};
use crate::material::GlassMaterial;
use crate::noise::hash;
use crate::shape::Shape;
use crate::terrain::MeshData;

const VARIANTS: usize = 6;
/// Seconds to approach a new size.
const GROWTH: f32 = 0.7;

#[derive(Resource)]
pub struct Field {
    pub meshes: Vec<Handle<Mesh>>,
    material: Handle<GlassMaterial>,
    /// Amount currently drawn per tile and the entities drawing it.
    tiles: Vec<(u16, Vec<Entity>)>,
}

#[derive(Component)]
pub struct Cluster {
    target: f32,
    size: f32,
}

impl Field {
    pub fn new(meshes: &mut Assets<Mesh>) -> Self {
        Self {
            meshes: (0..VARIANTS).map(|v| meshes.add(cluster_mesh(v as i32))).collect(),
            material: Handle::default(),
            tiles: Vec::new(),
        }
    }

    /// Starts over for a new map. The caller despawns the old clusters.
    pub fn reset(&mut self, material: Handle<GlassMaterial>, tiles: usize) {
        self.material = material;
        self.tiles = vec![(0, Vec::new()); tiles];
    }
}

/// Where and how big the clusters of one tile are: (ground position, scale, turn, variant).
fn layout(x: i32, y: i32, amount: u16) -> Vec<(Vec2, f32, f32, usize)> {
    if amount == 0 {
        return Vec::new();
    }
    let full = (f32::from(amount) / FULL_GLASS).min(1.0).sqrt();
    let r = |n: i32| hash(x, y, n);
    // Great pieces stand on every other tile, so each shows its branches. The tiles
    // in between carry a sprig: whatever can be harvested has to be seen.
    let great = (x + y) % 2 == 0;
    let at = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) + (Vec2::new(r(0), r(1)) - 0.5) * 0.45;
    // The size tells how much glass there is; low enough for vehicles to show.
    let size = match great {
        true => 0.85 + 0.3 * r(2),
        false if full < 0.75 => 0.42 + 0.16 * r(2),
        false => 0.5 + 0.2 * r(2),
    };
    let scale = (0.5 + 0.9 * full * full) * size;
    vec![(at, scale, r(3) * std::f32::consts::TAU, (r(4) * VARIANTS as f32) as usize % VARIANTS)]
}

pub fn plant(
    mut commands: Commands,
    sim: Res<Sim>,
    knowledge: Res<Knowledge>,
    quality: Res<Quality>,
    mut field: ResMut<Field>,
    mut clusters: Query<&mut Cluster>,
) {
    let width = sim.world.map.width;
    let shape = Shape { map: &sim.world.map };
    let field = field.as_mut();
    for (i, (&amount, (shown, entities))) in knowledge.glass.iter().zip(&mut field.tiles).enumerate() {
        if amount == *shown {
            continue;
        }
        *shown = amount;
        let wanted = layout(i as i32 % width, i as i32 / width, amount);
        for (k, &(at, scale, turn, variant)) in wanted.iter().enumerate() {
            if let Some(mut cluster) = entities.get(k).and_then(|&e| clusters.get_mut(e).ok()) {
                cluster.target = scale;
                continue;
            }
            // A new map appears fully grown, even behind a paused menu.
            let size = if knowledge.first { scale } else { 0.02 };
            let mut entity = commands.spawn((
                Cluster { target: scale, size },
                Mesh3d(field.meshes[variant].clone()),
                MeshMaterial3d(field.material.clone()),
                Transform::from_translation(shape.point(at) - Vec3::Y * 0.04)
                    .with_rotation(Quat::from_rotation_y(turn))
                    .with_scale(Vec3::splat(size)),
            ));
            if *quality == Quality::Low {
                entity.insert(NotShadowCaster);
            }
            // Replaces a stale id, if any.
            match entities.get_mut(k) {
                Some(slot) => *slot = entity.id(),
                None => entities.push(entity.id()),
            }
        }
        for &extra in entities.iter().skip(wanted.len()) {
            if let Ok(mut cluster) = clusters.get_mut(extra) {
                cluster.target = 0.0;
            }
        }
        entities.truncate(wanted.len());
    }
}

pub fn grow(
    mut commands: Commands,
    time: Res<Time>,
    mut clusters: Query<(Entity, &mut Cluster, &mut Transform)>,
) {
    let step = 1.0 - (-time.delta_secs() / GROWTH * 3.0).exp();
    for (entity, mut cluster, mut transform) in &mut clusters {
        if cluster.size == cluster.target {
            continue;
        }
        cluster.size += (cluster.target - cluster.size) * step;
        if (cluster.size - cluster.target).abs() < 0.005 {
            cluster.size = cluster.target;
        }
        if cluster.size == 0.0 {
            commands.entity(entity).despawn();
        } else {
            transform.scale = Vec3::splat(cluster.size);
        }
    }
}

/// Glass in the shape of the bolt that made it, standing: a short thick stem
/// that splits into crooked arms, each forking again.
fn cluster_mesh(seed: i32) -> Mesh {
    let mut data = MeshData::default();
    let mut n = 0;
    let mut random = move || {
        n += 1;
        hash(seed, n, 99)
    };
    let fork = Vec3::new(random() - 0.5, 0.0, random() - 0.5) * 0.1 + Vec3::Y * 0.28;
    prism(&mut data, Vec3::ZERO, fork, 0.2, 0.15);
    let turn = random() * std::f32::consts::TAU;
    for i in 0..4 {
        // Uneven angles, heights and lengths, so it grows like a mineral.
        let turn = turn + (i as f32 + random() * 0.6) / 4.0 * std::f32::consts::TAU;
        let rise = [2.4, 0.8, 1.3, 0.45][i] + random() * 0.3;
        let out = Vec3::new(turn.cos(), rise, turn.sin()).normalize();
        let length = [0.95, 0.85, 0.65, 0.72][i] + random() * 0.15;
        bolt(&mut data, fork, out, length, 0.125, if i < 2 { 2 } else { 1 }, &mut random);
    }
    data.build()
}

/// A zigzag of short segments tapering to a needle, forking at its corners.
fn bolt(
    data: &mut MeshData,
    from: Vec3,
    direction: Vec3,
    length: f32,
    radius: f32,
    depth: u32,
    random: &mut impl FnMut() -> f32,
) {
    const SEGMENTS: usize = 4;
    let side = direction.any_orthonormal_vector();
    let mut at = from;
    let mut zig = random() * std::f32::consts::TAU;
    for i in 0..SEGMENTS {
        // Alternating sides, unevenly: the sawtooth of a spark.
        zig += std::f32::consts::PI + (random() - 0.5) * 2.2;
        let kink = Quat::from_axis_angle(direction, zig) * side;
        let heading = (direction + kink * (0.4 + random() * 0.65)).normalize();
        let next = at + heading * length / SEGMENTS as f32 * (0.7 + random() * 0.65);
        let thin = |i: usize| radius * (1.0 - i as f32 / SEGMENTS as f32).powf(0.8);
        prism(data, at, next, thin(i), thin(i + 1));
        at = next;
        if depth > 0 && i < SEGMENTS - 1 && random() < 0.75 {
            let away = Quat::from_axis_angle(direction, zig + 1.3 + random() * 1.6) * side;
            let fork = (direction * 0.7 + away + Vec3::Y * 0.25).normalize();
            let reach = length * (0.3 + random() * 0.28) * (1.0 - i as f32 * 0.14);
            bolt(data, at, fork, reach, thin(i + 1) * 0.66, depth - 1, random);
        }
    }
}

/// A faceted segment. Vertex colour: red is the thickness, alpha the height.
fn prism(data: &mut MeshData, from: Vec3, to: Vec3, r0: f32, r1: f32) {
    let axis = (to - from).normalize();
    let side = axis.any_orthonormal_vector();
    let ring = |centre: Vec3, r: f32, k: u32| {
        centre + Quat::from_axis_angle(axis, k as f32 * std::f32::consts::FRAC_PI_2) * side * r
    };
    let color = |p: Vec3| [(r0 / 0.15).min(1.0), 1.0, 1.0, p.y.clamp(0.0, 1.0)];
    for k in 0..4 {
        let (a, b) = (ring(from, r0, k), ring(from, r0, k + 1));
        let (c, d) = (ring(to, r1, k + 1), ring(to, r1, k));
        for t in [[a, b, c], [a, c, d]] {
            let normal = (t[1] - t[0]).cross(t[2] - t[0]);
            if normal.length_squared() > 1e-10 {
                data.triangle(t, [normal.normalize(); 3], t.map(color));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_worth_harvesting_is_visible() {
        for (x, y) in (0..96).flat_map(|x| (0..96).map(move |y| (x, y))) {
            assert!(layout(x, y, 0).is_empty());
            for amount in [1, 40, 300, 1200] {
                assert!(layout(x, y, amount).iter().any(|piece| piece.1 > 0.15), "{amount} at {x},{y}");
            }
        }
    }
}
