//! Poses the named nodes from what the entity is doing.

use std::f32::consts::{FRAC_PI_2, TAU};

use bevy::prelude::*;
use dryline_sim::{Activity, Event, GLEANER_CAPACITY, Kind, StructureKind, UnitKind};
use dryline_view::{Sim, SimEntity, SimEvent};

use crate::rig::{Part, Rig};
use crate::{Model, Motion, pose};

/// Must match `PITCH` in `tools/blender/models/mastiff.py`.
const TREAD_PITCH: f32 = 0.06;
/// How far a walker sinks to fire.
const KNEEL: f32 = 0.24;

fn wheel_radius(kind: Kind) -> f32 {
    match kind {
        Kind::Unit(UnitKind::Gleaner) => 0.17,
        Kind::Unit(UnitKind::Jackal) => 0.14,
        _ => 0.1,
    }
}

fn kick(kind: Kind) -> f32 {
    match kind {
        Kind::Unit(UnitKind::Jackal) => 0.035,
        Kind::Unit(UnitKind::Heron) => 0.08,
        _ => 0.09,
    }
}

/// Leans a part `angle` outward about its foot.
fn tipped(rest: Transform, angle: f32) -> Quat {
    let out = Vec3::new(rest.translation.x, 0.0, rest.translation.z);
    Dir3::new(Vec3::Y.cross(out.normalize_or_zero())).map_or(rest.rotation, |axis| {
        Quat::from_axis_angle(*axis, angle) * rest.rotation
    })
}

fn shown(yes: bool) -> Visibility {
    if yes {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    }
}

pub fn animate(
    sim: Res<Sim>,
    time: Res<Time>,
    mut events: MessageReader<SimEvent>,
    mut roots: Query<(&SimEntity, &Model, &mut Motion, &Rig)>,
    mut nodes: Query<(&mut Transform, &mut Visibility), Without<Model>>,
) {
    let dt = time.delta_secs();
    let now = time.elapsed_secs();
    let mut shooters = Vec::new();
    let mut delivered = Vec::new();
    let mut kindled = Vec::new();
    for SimEvent(event) in events.read() {
        match *event {
            Event::Shot { shooter, .. } => shooters.push(shooter),
            Event::UnitReady { owner, .. } => delivered.push(owner),
            Event::SunKindled { owner, from, .. } => kindled.push((owner, from)),
            _ => {}
        }
    }

    for (id, model, mut m, rig) in &mut roots {
        let Some(e) = sim.world.entity(id.0) else {
            continue;
        };
        let player = sim.world.players.iter().find(|p| p.id == e.owner);
        let built = !matches!(e.activity, Activity::Constructing(_));
        let powered = player.is_none_or(|p| p.power_made >= p.power_used);

        m.recoil = pose::approach(m.recoil, 0.0, dt * 3.5);
        m.firing = (m.firing - dt).max(0.0);
        if shooters.contains(&id.0) {
            m.recoil = 1.0;
            m.firing = 3.0;
        }
        m.aim = pose::lerp_angle(m.aim, e.aim, 1.0 - (-18.0 * dt).exp());

        let harvesting = e.activity == Activity::Harvesting;
        let comb = if harvesting {
            0.3 + 0.3 * (now * 9.0).sin()
        } else if m.walk > 0.5 {
            0.25
        } else {
            0.0
        };
        m.comb = pose::approach(m.comb, comb, dt * 4.0);

        let stance =
            m.walk < 0.1 && (m.firing > 0.0 || matches!(e.activity, Activity::Attacking(_)));
        m.kneel = pose::approach(m.kneel, f32::from(u8::from(stance)), dt * 2.0);

        if model.kind == Kind::Structure(StructureKind::Foundry) {
            let building = player
                .and_then(|p| p.unit_queue.first())
                .is_some_and(|job| job.done_ticks as f32 > job.total_ticks as f32 * 0.85);
            // Stays open a moment after the vehicle has rolled out.
            if delivered.contains(&e.owner) {
                m.firing = 2.5;
            }
            let open = built && (building || m.firing > 0.0);
            m.roof = pose::approach(m.roof, f32::from(u8::from(open)), dt * 0.8);
        }
        if model.kind == Kind::Structure(StructureKind::Crucible) {
            if kindled.contains(&(e.owner, e.pos)) {
                m.silo.launch();
            }
            m.silo.grown = match e.activity {
                Activity::Constructing(t) => t,
                _ => 1.0,
            };
            m.silo
                .run(sim.world.charge(id.0), powered, dt, now + id.0.0 as f32);
        }
        if built && powered {
            m.spin = (m.spin + dt).rem_euclid(TAU * 100.0);
        }

        let turret = Quat::from_rotation_y(-pose::wrap(m.aim - m.yaw));
        let fill = (e.cargo as f32 / GLEANER_CAPACITY as f32).min(1.0);
        let bob = m.walk * 0.018 * (m.left / 0.7 * TAU * 2.0).cos();
        let drop = m.kneel * KNEEL - bob;

        // Leg bones, read from the rest pose so the model can change freely.
        let bone = |wanted: Part| {
            rig.parts
                .iter()
                .find(|p| p.1 == wanted)
                .map(|p| p.2.translation.xy())
        };

        for &(node, part, rest) in &rig.parts {
            let Ok((mut t, mut visibility)) = nodes.get_mut(node) else {
                continue;
            };
            let mut pose = rest;
            let odometer = |left: bool| if left { m.left } else { m.right };
            match part {
                Part::Wheel { left } => {
                    pose.rotation =
                        Quat::from_rotation_z(-odometer(left) / wheel_radius(model.kind));
                }
                Part::Tread { left, top } => {
                    let run = if top { odometer(left) } else { -odometer(left) };
                    pose.translation.x += run.rem_euclid(TREAD_PITCH);
                }
                Part::Turret => pose.rotation = turret,
                Part::Barrel => pose.translation.x -= m.recoil * m.recoil * kick(model.kind),
                Part::Comb => pose.rotation = Quat::from_rotation_z(m.comb),
                Part::Cargo => {
                    pose.scale = Vec3::new(1.0, 0.35 + 0.65 * fill, 1.0);
                    visibility.set_if_neq(shown(e.cargo > 0));
                }
                Part::Body => pose.translation.y -= drop,
                Part::Hip { left } | Part::Knee { left } | Part::Foot { left } => {
                    let (Some(thigh), Some(shin)) =
                        (bone(Part::Knee { left }), bone(Part::Foot { left }))
                    else {
                        continue;
                    };
                    let step = pose::step(m.left, if left { 0.0 } else { 0.5 }) * m.walk;
                    // The kneeling walker spreads its feet for balance.
                    let spread = m.kneel * if left { 0.1 } else { -0.06 };
                    let target = thigh + shin + step + Vec2::new(spread, drop);
                    let (hip, knee) = pose::leg(thigh, shin, target);
                    pose.rotation = Quat::from_rotation_z(match part {
                        Part::Hip { .. } => hip,
                        Part::Knee { .. } => knee,
                        _ => -hip - knee,
                    });
                }
                Part::Rotor => pose.rotation = Quat::from_rotation_y(m.spin * 2.6),
                Part::Dish => pose.rotation = Quat::from_rotation_y(m.spin * 1.1 + FRAC_PI_2),
                Part::Roof { side } => pose.translation.x += side * 0.55 * m.roof,
                Part::Arm => {
                    pose.rotation = tipped(rest, m.silo.arm);
                    pose.translation.y -= m.silo.still_down(0.4, 2.4);
                }
                Part::Mast => pose.translation.y -= m.silo.still_down(0.1, 3.3),
                Part::Clamp => pose.rotation = tipped(rest, m.silo.clamp),
                // Both booms swing the same way, round the mast.
                Part::Boom => pose.rotation = Quat::from_rotation_y(m.silo.boom),
                Part::Door { side } => pose.translation.x += side * 0.5 * m.silo.door,
            }
            t.set_if_neq(pose);
        }
    }
}
