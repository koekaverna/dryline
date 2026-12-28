//! Branching bolts with return strokes, what they hit, and the glass that cools
//! where they reach the sand.

use bevy::prelude::*;
use dryline_sim::{Activity, Ground, Kind, StructureKind, Tile, V2, stats};
use dryline_view::Sim;

use super::{Flash, Fx, Rand, Sound, Surface, dust_color, rgba, surface, visible};
use crate::audio::Sfx;
use crate::particles::{Instance, Particle, Shape};

/// Height the strike comes from. It has to stay below the camera.
const SKY: f32 = 9.0;
/// Strokes, then the channel's afterglow.
const LIFE: f32 = 1.3;
/// Seconds a Vane spends carrying a catch down its rotor.
const CATCH: f32 = 1.4;
/// Tiles per second, for the delay between flash and thunder.
const SOUND_SPEED: f32 = 22.0;
/// Closer than this to the camera focus a strike cracks; further it only rolls.
pub const NEAR: f32 = 15.0;
/// Bolts drawn at once; older ones give way.
const MAX_BOLTS: usize = 10;

/// What the bolt found.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Ground,
    /// Centre of the building on the ground, height of its roof, half width.
    Structure { base: Vec3, height: f32, half: f32 },
    /// A Vane takes it on the rod and leads it down.
    Vane { base: Vec3 },
}

/// Height of the rod above a Vane's footing, and of its rotor's lower end.
const ROD: f32 = 2.8;
const ROTOR_FOOT: f32 = 0.8;

struct Segment {
    a: Vec3,
    b: Vec3,
    width: f32,
    /// 1 for the main channel, less for forks.
    power: f32,
}

pub struct Bolt {
    segments: Vec<Segment>,
    pub foot: Vec3,
    pub target: Target,
    pub age: f32,
    /// Start and strength of each stroke.
    strokes: Vec<(f32, f32)>,
    struck: usize,
}

#[derive(Resource, Default)]
pub struct Bolts(pub Vec<Bolt>);

/// Bolts and arcs, redrawn every frame.
#[derive(Resource, Default)]
pub struct BoltInstances(pub Vec<Instance>);

pub(crate) fn roof(kind: StructureKind) -> f32 {
    match kind {
        StructureKind::Anchor => 3.0,
        StructureKind::Vane => ROD,
        StructureKind::Kiln => 1.55,
        StructureKind::Foundry => 1.3,
        StructureKind::Spire => 2.0,
        StructureKind::Lance => 0.9,
        StructureKind::Crucible => 1.4,
    }
}

/// What stands at a strike point.
pub fn target_at(sim: &Sim, at: V2) -> Target {
    let hit = sim.world.entities.iter().find_map(|e| {
        let Kind::Structure(kind) = e.kind else { return None };
        let (w, h) = stats(e.kind).footprint;
        let inside = (at.x - e.pos.x).abs() <= w as f32 * 0.5 + 0.3 && (at.y - e.pos.y).abs() <= h as f32 * 0.5 + 0.3;
        // A mast still going up catches nothing.
        let kind = if matches!(e.activity, Activity::Constructing(_)) && kind == StructureKind::Vane { StructureKind::Lance } else { kind };
        inside.then(|| (kind, sim.ground(e.pos), w.min(h) as f32 * 0.5))
    });
    match hit {
        Some((StructureKind::Vane, base, _)) => Target::Vane { base },
        Some((kind, base, half)) => Target::Structure { base, height: roof(kind), half },
        None => Target::Ground,
    }
}

/// Midpoint displacement from `a` to `b`, forking now and then.
#[allow(clippy::too_many_arguments)]
fn fork(out: &mut Vec<Segment>, rng: &mut Rand, a: Vec3, b: Vec3, sway: f32, depth: u32, width: f32, power: f32, eager: f32) {
    if depth == 0 {
        out.push(Segment { a, b, width, power });
        return;
    }
    let mid = a.lerp(b, rng.range(0.4, 0.6)) + Vec3::new(rng.signed(), rng.signed() * 0.3, rng.signed()) * sway;
    fork(out, rng, a, mid, sway * 0.52, depth - 1, width, power, eager);
    fork(out, rng, mid, b, sway * 0.52, depth - 1, width, power, eager);
    // Forks off forks only near the middle scales, or the sky turns into a net.
    let chance = match depth {
        4 => 0.95,
        3 => 0.6,
        2 => 0.18,
        _ => 0.0,
    };
    if rng.unit() < chance * eager {
        let length = (b - a).length() * rng.range(0.55, 1.1);
        let aside = Vec3::new(rng.signed(), rng.signed() * 0.3, rng.signed());
        let dir = ((b - a).normalize_or(Vec3::NEG_Y) * 0.7 + aside).normalize_or(Vec3::X);
        let mut end = mid + dir * length;
        end.y = end.y.max(b.y.min(a.y) - 0.3).max(0.0);
        fork(out, rng, mid, end, sway * 0.5, depth - 2, width * 0.5, power * 0.5, eager);
    }
}

pub fn strike(fx: &mut Fx, bolts: &mut Bolts, sim: &Sim, at: V2, focus: Option<Vec3>) {
    let ground = surface(sim, at.x, at.y);
    let target = target_at(sim, at);
    let foot = Vec3::new(at.x, ground.height, at.y);
    let end = match target {
        Target::Ground => foot,
        Target::Structure { base, height, .. } => Vec3::new(at.x, base.y + height, at.y),
        Target::Vane { base } => base + Vec3::Y * ROD,
    };
    let top = Vec3::new(end.x + fx.rng.signed() * 2.2, SKY, end.z - fx.rng.unit() * 3.0);
    let mut segments = Vec::new();
    let eager = 0.4 + 0.6 * fx.detail();
    fork(&mut segments, &mut fx.rng, top, end, 1.5, 6, 0.19, 1.0, eager);
    let mut strokes = vec![(0.0, 1.0)];
    let mut t = 0.0;
    for _ in 0..2 + (fx.rng.unit() * 3.0) as usize {
        t += fx.rng.range(0.08, 0.2);
        strokes.push((t, fx.rng.range(0.55, 1.0)));
    }
    if bolts.0.len() >= MAX_BOLTS {
        bolts.0.remove(0);
    }
    bolts.0.push(Bolt { segments, foot, target, age: 0.0, strokes, struck: 0 });

    // Thunder is heard even from the dark, later and duller the further off.
    let distance = focus.map_or(0.0, |f| f.distance(foot));
    let delay = (distance / SOUND_SPEED).min(4.5);
    let near = distance < NEAR;
    if near {
        fx.sounds.push(Sound { sfx: Sfx::Crack, pos: Some(foot), gain: 1.0, delay: delay * 0.4, through_fog: true });
    }
    let roll = if near { 0.55 } else { (1.0 - distance / 100.0).clamp(0.25, 0.85) };
    fx.sounds.push(Sound { sfx: Sfx::Thunder, pos: None, gain: roll, delay: delay + 0.08, through_fog: true });

    if !visible(sim, foot) {
        // Only a distant glow in the storm.
        fx.flashes.push(Flash { pos: foot + Vec3::Y * 7.0, color: Color::srgb(0.55, 0.65, 1.0), lumens: 900_000.0, life: 0.4, through_fog: true });
        for (size, alpha) in [(7.0, 0.22), (3.0, 0.3)] {
            fx.particles.spawn(Particle {
                pos: foot + Vec3::Y * 3.0,
                life: 0.45,
                size: [size, size * 1.2],
                color: [rgba(0.7, 0.85, 2.0, alpha), Vec4::ZERO],
                through_fog: true,
                ..default()
            });
        }
        return;
    }

    fx.flash(end + Vec3::Y * 1.2, Color::srgb(0.65, 0.75, 1.0), 500_000.0, 0.35);
    fx.burst(end + Vec3::Y * 0.2, 0.95, Vec3::new(5.0, 6.5, 11.0), 0.18);
    let blue = rgba(1.2, 1.8, 4.0, 0.7);
    let pool = fx.decal(Shape::Pool, foot, ground, [2.6, 3.2], [blue, blue.with_w(0.0)], 1.0, 0.55);
    fx.spawn(pool);
    fx.jolts.push((foot, 0.38));
    fx.sparks(end + Vec3::Y * 0.1, 55, 6.5, Vec3::new(5.0, 6.5, 9.0), ground.height);
    match target {
        Target::Ground => on_ground(fx, sim, at, foot, ground),
        Target::Structure { base, height, half } => on_structure(fx, base, height, half, end, ground),
        Target::Vane { base } => {
            fx.sounds.push(Sound { sfx: Sfx::Catch, pos: Some(base), gain: 1.0, delay: 0.06, through_fog: false });
            let teal = rgba(0.05, 1.6, 1.4, 0.8);
            for (start, to) in [(0.08, 2.2), (0.45, 3.0)] {
                let ring = fx.decal(Shape::Ring, base, ground, [0.4, to], [teal, teal.with_w(0.0)], 0.8, 0.6);
                fx.spawn(Particle { age: -start, ..ring });
            }
        }
    }
}

/// Sand thrown, a burnt rim and a molten heart.
fn on_ground(fx: &mut Fx, sim: &Sim, at: V2, foot: Vec3, ground: Surface) {
    fx.plume(foot, 1.35, ground);
    fx.debris(foot + Vec3::Y * 0.1, 14, 3.2, ground.height);
    fx.sparks(foot + Vec3::Y * 0.05, 30, 4.0, Vec3::new(8.0, 4.0, 1.0), ground.height);
    fx.scorch(foot, ground, 1.25);
    if !matches!(ground.ground, Ground::Sand | Ground::Dune) {
        return;
    }
    cooling_glass(fx, sim, at, 1.25);
    // The crater keeps smoking.
    for i in 0..fx.amount(10) {
        let off = fx.rng.flat() * fx.rng.unit() * 0.4;
        let shade = fx.rng.range(0.14, 0.24);
        let before = fx.particles.live.len();
        fx.puff(foot + off + Vec3::Y * 0.1, Vec3::new(0.25, 0.6, 0.1), Vec3::splat(shade), 0.45, [0.1, 0.6], 1.8, ground.height);
        if let Some(p) = fx.particles.live.get_mut(before) {
            p.age = -0.3 - i as f32 * 0.22;
            p.drag = 0.3;
        }
    }
}

/// Splinters off the roof, arcs spilling over the edges, smoke where it hit.
fn on_structure(fx: &mut Fx, base: Vec3, height: f32, half: f32, end: Vec3, ground: Surface) {
    fx.debris(end, 16, 2.6, ground.height);
    fx.sparks(end, 30, 4.5, Vec3::new(8.0, 4.0, 1.0), ground.height);
    for _ in 0..fx.amount(5) {
        let dir = fx.rng.flat();
        let knee = base + dir * half * 0.9 + Vec3::Y * height * 0.55;
        let toe = base + dir * (half + 0.35) + Vec3::Y * 0.06;
        for (from, to) in [(end, knee), (knee, toe)] {
            let mid = from.lerp(to, 0.5) + fx.rng.in_ball() * 0.3;
            for (a, b) in [(from, mid), (mid, to)] {
                let h = (b - a) * 0.5;
                fx.particles.spawn(Particle {
                    pos: a + h,
                    axis: h,
                    life: 0.45,
                    size: [0.07, 0.02],
                    color: [rgba(2.0, 3.0, 8.0, 1.0), rgba(0.4, 0.5, 2.0, 0.0)],
                    shape: Shape::Bolt,
                    ..default()
                });
            }
        }
    }
    for i in 0..fx.amount(12) {
        let shade = fx.rng.range(0.04, 0.1);
        let off = fx.rng.in_ball() * 0.4;
        let before = fx.particles.live.len();
        fx.puff(end + off, Vec3::new(0.3, 0.8, 0.1), Vec3::splat(shade), 0.7, [0.18, 0.9], 2.0, ground.height);
        if let Some(p) = fx.particles.live.get_mut(before) {
            p.age = -(i as f32) * 0.07;
            p.drag = 0.4;
        }
    }
}

/// Molten glass: white, orange, red, and finally the teal it keeps.
pub fn cooling_glass(fx: &mut Fx, sim: &Sim, at: V2, size: f32) {
    glass(fx, sim, at, size, false);
}

/// With `cold`, only the teal end of the cooling: a whole sheet at once must
/// not blaze.
fn glass(fx: &mut Fx, sim: &Sim, at: V2, size: f32, cold: bool) {
    let ground = surface(sim, at.x, at.y);
    let foot = Vec3::new(at.x, ground.height, at.y);
    // (start, length, size, additive, birth colour, death colour)
    let stages = [
        (0.0, 1.6, 0.55, 0.8, rgba(5.0, 2.0, 0.25, 0.95), rgba(2.4, 0.45, 0.02, 0.8)),
        (1.0, 2.8, 0.6, 0.6, rgba(2.6, 0.5, 0.02, 0.85), rgba(0.5, 0.02, 0.01, 0.0)),
        (2.2, 9.0, 0.6, 0.12, rgba(0.004, 0.55, 0.45, 0.92), rgba(0.003, 0.16, 0.2, 0.0)),
    ];
    for (start, life, radius, additive, from, to) in stages.into_iter().skip(if cold { 2 } else { 0 }) {
        let start = if cold { 0.0 } else { start };
        let r = radius * size;
        let pool = fx.decal(Shape::Scorch, foot, ground, [r, r], [from, to], additive, life);
        fx.spawn(Particle { age: -start, fade_in: 0.15, hold: 0.35, ..pool });
    }
    // Splinters standing in the melt, catching the light as it cools.
    for _ in 0..fx.amount((if cold { 4.0 } else { 16.0 } * size) as usize) {
        let off = fx.rng.flat() * fx.rng.unit().sqrt() * 0.65 * size;
        let scale = fx.rng.range(0.04, 0.13);
        let rot = fx.rng.signed() * 0.5;
        let age = -fx.rng.range(1.4, 3.4);
        let life = fx.rng.range(2.0, 6.5);
        fx.particles.spawn(Particle {
            pos: foot + off + Vec3::Y * scale,
            age,
            life,
            size: [scale, scale],
            color: [rgba(0.4, 2.2, 1.8, 0.95), rgba(0.02, 0.6, 0.6, 0.0)],
            hold: 0.6,
            rot,
            shape: Shape::Shard,
            additive: 0.35,
            fade_in: 0.1,
            ..default()
        });
    }
    // Fine branches of glass reaching out from the strike.
    for _ in 0..if cold { 0 } else { fx.amount((8.0 * size) as usize) } {
        let dir = fx.rng.flat();
        let mut p = foot;
        let mut heading = dir;
        for step in 0..3 {
            heading = (heading + fx.rng.flat() * 1.3).normalize_or(dir);
            let next = p + heading * fx.rng.range(0.14, 0.38) * size;
            let under = surface(sim, next.x, next.z);
            let next = Vec3::new(next.x, under.height + 0.05, next.z);
            let half = (next - p) * 0.5;
            fx.particles.spawn(Particle {
                pos: p + half + Vec3::Y * 0.02,
                axis: half,
                age: -0.1 * step as f32,
                life: 7.0,
                size: [0.065 - step as f32 * 0.018, 0.025],
                color: [rgba(0.05, 0.85, 0.7, 0.7), rgba(0.005, 0.3, 0.3, 0.0)],
                hold: 0.3,
                shape: Shape::Bolt,
                ..default()
            });
            p = next;
        }
    }
}

/// `GlassFormed` marks a tile rather than a strike.
pub fn glass_formed(fx: &mut Fx, sim: &Sim, at: Tile, sheet: bool) {
    let centre = at.center();
    if !visible(sim, sim.ground(centre)) {
        return;
    }
    let jitter = V2::new(fx.rng.signed() * 0.25, fx.rng.signed() * 0.25);
    glass(fx, sim, centre + jitter, 0.6, sheet);
}

/// One straight piece of lightning.
fn beam(out: &mut Vec<Instance>, a: Vec3, b: Vec3, width: f32, color: Vec4) {
    let half = (b - a) * 0.5;
    out.push(Instance {
        pos_size: (a + half).extend(width).to_array(),
        axis_rot: half.extend(0.0).to_array(),
        color: color.to_array(),
        params: [Shape::Bolt as u8 as f32, 1.0, 0.0, 0.0],
    });
}

/// A crooked line from `a` to `b` that moves every time it is drawn.
fn arc(out: &mut Vec<Instance>, rng: &mut Rand, a: Vec3, b: Vec3, sway: f32, width: f32, color: Vec4) {
    let mut from = a;
    for i in 1..=5 {
        let to = if i == 5 { b } else { a.lerp(b, i as f32 / 5.0) + rng.in_ball() * sway };
        beam(out, from, to, width, color);
        from = to;
    }
}

/// The current winding down the rotor and jumping from its foot into the ground.
fn catch(out: &mut Vec<Instance>, fx: &mut Fx, sim: &Sim, base: Vec3, age: f32) {
    let fade = (1.0 - (age - 0.6).max(0.0) / (CATCH - 0.6)).max(0.0);
    let teal = rgba(0.5, 5.0, 4.4, fade);
    // How far down the rotor the charge has run.
    let reached = (age / 0.3).min(1.0);
    let spin = age * 9.0;
    for strand in 0..2 {
        let at = |k: f32| {
            let angle = k * 8.0 + spin + strand as f32 * std::f32::consts::PI;
            let radius = 0.62 * (k * std::f32::consts::PI).sin().max(0.12);
            base + Vec3::new(angle.cos() * radius, ROD - (ROD - ROTOR_FOOT) * k, angle.sin() * radius)
        };
        let steps = 12;
        for i in 0..steps {
            let (a, b) = (i as f32 / steps as f32, (i + 1) as f32 / steps as f32);
            if a >= reached {
                break;
            }
            let wobble = fx.rng.in_ball() * 0.09;
            beam(out, at(a), at(b) + wobble, 0.075, teal);
        }
    }
    beam(out, base + Vec3::Y * ROD, base + Vec3::Y * ROTOR_FOOT, 0.05, teal * Vec4::new(1.0, 1.0, 1.0, 0.7));
    if age > 0.22 {
        for i in 0..4 {
            let angle = i as f32 * 1.57 + 0.6 + fx.rng.signed() * 0.25;
            let toe = base + Vec3::new(angle.cos(), 0.0, angle.sin()) * fx.rng.range(1.1, 1.5);
            let toe = Vec3::new(toe.x, surface(sim, toe.x, toe.z).height + 0.05, toe.z);
            arc(out, &mut fx.rng, base + Vec3::Y * ROTOR_FOOT, toe, 0.22, 0.06, teal);
            if fx.rng.unit() < 0.12 * fade {
                fx.sparks(toe, 2, 2.0, Vec3::new(1.0, 6.0, 5.0), base.y);
            }
        }
    }
    // The charge held in the works, and motes boiling off it.
    out.push(Instance {
        pos_size: (base + Vec3::Y * 1.4).extend(1.5).to_array(),
        axis_rot: [0.0; 4],
        color: rgba(0.05, 1.4, 1.2, 0.45 * fade * reached).to_array(),
        params: [Shape::Glow as u8 as f32, 1.0, 0.0, 0.0],
    });
    if fx.rng.unit() < 0.6 * fade {
        let pos = base + fx.rng.flat() * 0.6 + Vec3::Y * fx.rng.range(0.6, 2.4);
        fx.particles.spawn(Particle {
            pos,
            vel: Vec3::Y * fx.rng.range(0.5, 1.4),
            life: 0.6,
            size: [0.07, 0.01],
            color: [rgba(0.6, 5.0, 4.0, 1.0), rgba(0.05, 1.0, 0.9, 0.0)],
            ..default()
        });
    }
}

pub fn animate(mut bolts: ResMut<Bolts>, mut out: ResMut<BoltInstances>, mut fx: ResMut<Fx>, sim: Res<Sim>, time: Res<Time>) {
    let dt = time.delta_secs();
    // Paused: the last frame's bolts stay on screen as they are.
    if dt == 0.0 {
        return;
    }
    out.0.clear();
    bolts.0.retain_mut(|bolt| {
        let seen = visible(&sim, bolt.foot);
        // The stroke that is lighting the channel now.
        let now = bolt.strokes.iter().filter(|s| s.0 <= bolt.age).count().saturating_sub(1);
        let (start, strength) = bolt.strokes[now];
        let flare = strength * (-(bolt.age - start) / 0.06).exp();
        let glow = (1.0 - bolt.age / LIFE).max(0.0).powi(2);
        if seen && now > bolt.struck {
            bolt.struck = now;
            fx.flash(bolt.foot + Vec3::Y * 2.0, Color::srgb(0.65, 0.75, 1.0), 300_000.0 * strength, 0.12);
        }
        for s in &bolt.segments {
            let main = s.power >= 1.0;
            // Only the first stroke lights every fork.
            let flare = if main || now == 0 { flare } else { flare * 0.2 };
            // In fog only the high part of the channel shows, faintly.
            let shade = if seen { 1.0 } else if s.a.y - bolt.foot.y > 5.0 { 0.25 } else { continue };
            let alpha = (flare + glow * if main { 0.5 } else { 0.2 }).min(1.0) * shade;
            // Cooling from blue-white to violet.
            let color = rgba(1.2, 1.3, 5.0, 1.0).lerp(rgba(2.6, 3.8, 9.0, 1.0), flare.min(1.0));
            let width = s.width * (0.35 + flare);
            beam(&mut out.0, s.a, s.b, width, (color * s.power.max(0.6)).with_w(alpha));
            if main {
                beam(&mut out.0, s.a, s.b, width * 4.0, rgba(0.5, 0.6, 2.2, 0.13 * alpha));
            }
        }
        if let Target::Vane { base } = bolt.target
            && seen
            && bolt.age < CATCH
        {
            catch(&mut out.0, &mut fx, &sim, base, bolt.age);
        }
        let jumps = 30.0 * dt * flare;
        if seen && fx.rng.unit() < jumps {
            let p = bolt.foot + fx.rng.flat() * fx.rng.unit() + Vec3::Y * 0.1;
            fx.sparks(p, 3, 3.0, dust_color(Ground::Sand) * 10.0, bolt.foot.y);
        }
        bolt.age += dt;
        bolt.age < LIFE.max(if matches!(bolt.target, Target::Vane { .. }) { CATCH } else { 0.0 })
    });
}
