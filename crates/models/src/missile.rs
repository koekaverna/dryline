//! The missiles: the one standing in a Crucible and the ones in the air, drawn from the
//! same mesh so that nothing jumps at lift-off.

use bevy::mesh::MeshTag;
use bevy::prelude::*;
use dryline_sim::Faction;
use dryline_view::missile::IGNITION;
use dryline_view::{MainCamera, Sim};

use crate::library::{HI, LO, Library};
use crate::rig::{Detail, FAR, Looks};
use crate::surface::SurfaceMaterial;
use crate::{Model, Motion, crucible};

pub const NAME: &str = "missile";

/// One drawn missile. It is no entity of the sim and fog does not hide it.
#[derive(Component)]
pub struct MissileBody;

struct Pose {
    at: Transform,
    faction: Faction,
    frost: f32,
    thrust: f32,
}

/// Turn about its own axis on the way, easing in after lift-off.
fn roll(fall: f32) -> f32 {
    let up = (fall * dryline_sim::sun::FALL - IGNITION).max(0.0);
    0.9 * (up - 0.5 * (1.0 - (-2.0 * up).exp()))
}

#[allow(clippy::too_many_arguments)]
pub fn draw(
    mut commands: Commands,
    sim: Res<Sim>,
    detail: Option<Res<Detail>>,
    library: Res<Library>,
    mut looks: ResMut<Looks>,
    mut materials: ResMut<Assets<SurfaceMaterial>>,
    silos: Query<(&Model, &Motion, &Transform, &Visibility), Without<MissileBody>>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut bodies: Query<
        (
            Entity,
            &mut Transform,
            &mut Mesh3d,
            &mut MeshMaterial3d<SurfaceMaterial>,
            &mut MeshTag,
        ),
        With<MissileBody>,
    >,
) {
    let (Some(detail), Some(textures)) = (detail, looks.0.as_mut()) else {
        return;
    };
    let mesh = |level| library.get(level, NAME).and_then(|m| m.get(NAME));
    let (Some(near), Some(far)) = (mesh(detail.near), mesh(LO)) else {
        return;
    };
    let mut wanted = Vec::new();
    for (model, motion, root, visibility) in &silos {
        let Some(height) = motion.silo.missile() else {
            continue;
        };
        if *visibility != Visibility::Hidden {
            wanted.push(Pose {
                at: Transform::from_translation(root.translation + Vec3::Y * height),
                faction: model.faction,
                frost: motion.silo.frost(),
                thrust: 0.0,
            });
        }
    }
    for sun in &sim.world.suns {
        let Some(flight) = sim.missile(sun) else {
            continue;
        };
        let (_, fall) = sim.sun_moment(sun);
        let spin = Quat::from_rotation_y(if flight.rising {
            roll(fall)
        } else {
            roll(1.0 - fall)
        });
        wanted.push(Pose {
            at: Transform::from_translation(flight.tail)
                .with_rotation(Quat::from_rotation_arc(Vec3::Y, flight.nose) * spin),
            faction: sim
                .world
                .players
                .iter()
                .find(|p| p.id == sun.owner)
                .map_or(Faction::Meridian, |p| p.faction),
            // The ice shakes off on the way up.
            frost: 1.0 - fall * 3.0,
            thrust: flight.thrust,
        });
    }

    let eye = camera.single().map(GlobalTransform::translation).ok();
    let mut bodies = bodies.iter_mut();
    for pose in wanted {
        let distant =
            detail.near != HI || eye.is_some_and(|e| e.distance(pose.at.translation) > FAR);
        let shape = if distant { far } else { near }.clone();
        let material = textures.material(pose.faction, false, &mut materials);
        let tag = MeshTag::new(crucible::lights(pose.frost, 0.0, pose.thrust));
        match bodies.next() {
            Some((_, mut at, mut drawn, mut worn, mut bits)) => {
                at.set_if_neq(pose.at);
                if drawn.0 != shape {
                    drawn.0 = shape;
                }
                if worn.0 != material {
                    worn.0 = material;
                }
                bits.set_if_neq(tag);
            }
            None => {
                commands.spawn((
                    MissileBody,
                    Name::new("missile"),
                    pose.at,
                    Mesh3d(shape),
                    MeshMaterial3d(material),
                    tag,
                ));
            }
        }
    }
    for (entity, ..) in bodies {
        commands.entity(entity).despawn();
    }
}
