//! Finds the moving nodes and materials of a spawned scene, and repaints them.

use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;
use dryline_sim::{GLEANER_CAPACITY, Kind, StructureKind, stats};
use dryline_view::{MainCamera, Quality, Sim, SimEntity};

use crate::library::{FOLDERS, HI, LO, Library};
use crate::surface::{SurfaceMaterial, Textures};
use crate::{Model, Motion};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Wheel { left: bool },
    Tread { left: bool, top: bool },
    Turret,
    Barrel,
    Comb,
    Cargo,
    Body,
    Hip { left: bool },
    Knee { left: bool },
    Foot { left: bool },
    Rotor,
    Dish,
    Roof { side: f32 },
    Arm,
    Boom,
    Mast,
    Clamp,
    Door { side: f32 },
}

impl Part {
    pub fn from_node(name: &str) -> Option<Self> {
        let side = |rest: &str| rest.contains('l');
        Some(match name {
            "turret" => Self::Turret,
            "barrel" => Self::Barrel,
            "comb" => Self::Comb,
            "cargo" => Self::Cargo,
            "body" => Self::Body,
            "rotor" => Self::Rotor,
            "dish" => Self::Dish,
            "roof_l" => Self::Roof { side: -1.0 },
            "roof_r" => Self::Roof { side: 1.0 },
            "mast" => Self::Mast,
            "door_l" => Self::Door { side: -1.0 },
            "door_r" => Self::Door { side: 1.0 },
            _ => {
                if let Some(rest) = name.strip_prefix("wheel_") {
                    Self::Wheel { left: side(rest) }
                } else if let Some(rest) = name.strip_prefix("tread_top_") {
                    Self::Tread {
                        left: side(rest),
                        top: true,
                    }
                } else if let Some(rest) = name.strip_prefix("tread_bot_") {
                    Self::Tread {
                        left: side(rest),
                        top: false,
                    }
                } else if name.starts_with("arm_") {
                    Self::Arm
                } else if name.starts_with("boom_") {
                    Self::Boom
                } else if name.starts_with("clamp_") {
                    Self::Clamp
                } else if let Some(rest) = name.strip_prefix("hip_") {
                    Self::Hip { left: side(rest) }
                } else if let Some(rest) = name.strip_prefix("knee_") {
                    Self::Knee { left: side(rest) }
                } else if let Some(rest) = name.strip_prefix("foot_") {
                    Self::Foot { left: side(rest) }
                } else {
                    return None;
                }
            }
        })
    }
}

/// Present once a model's scene has spawned.
#[derive(Component)]
pub struct Rig {
    /// Node, role and rest pose.
    pub parts: Vec<(Entity, Part, Transform)>,
    nodes: Vec<(Entity, String)>,
    /// Entities that draw, with their mesh per detail level.
    drawn: Vec<(Entity, [Option<Handle<Mesh>>; 2])>,
    level: usize,
    tag: Option<u32>,
    /// Wears the see-through material.
    sheer: bool,
    shadow: bool,
}

impl Rig {
    /// The merged meshes are in place and the model can be shown.
    pub fn dressed(&self) -> bool {
        !self.drawn.is_empty()
    }
}

/// Which mesh sets and textures this run uses.
#[derive(Resource)]
pub struct Detail {
    /// The level used up close; the light set is always loaded.
    pub near: usize,
}

impl Detail {
    pub fn new(quality: Quality) -> Self {
        // The browser only ever downloads the light set.
        let full = quality == Quality::High && !cfg!(target_arch = "wasm32");
        Self {
            near: if full { HI } else { LO },
        }
    }
}

pub fn collect(
    ready: On<WorldInstanceReady>,
    mut commands: Commands,
    models: Query<(), With<Model>>,
    children: Query<&Children>,
    nodes: Query<(&Name, &Transform), Without<MeshMaterial3d<StandardMaterial>>>,
) {
    if !models.contains(ready.entity) {
        return;
    }
    let mut rig = Rig {
        parts: Vec::new(),
        nodes: Vec::new(),
        drawn: Vec::new(),
        level: LO,
        tag: None,
        sheer: false,
        shadow: true,
    };
    for entity in children.iter_descendants(ready.entity) {
        if let Ok((name, rest)) = nodes.get(entity) {
            rig.nodes.push((entity, name.to_string()));
            if let Some(part) = Part::from_node(name) {
                rig.parts.push((entity, part, *rest));
            }
        }
    }
    commands.entity(ready.entity).insert(rig);
}

/// The shared textures and materials of the detail set in use.
#[derive(Resource, Default)]
pub struct Looks(pub Option<Textures>);

/// Replaces the glTF primitives with one merged mesh per node in the shared material.
#[allow(clippy::too_many_arguments)]
pub fn dress(
    mut commands: Commands,
    detail: Res<Detail>,
    library: Res<Library>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<SurfaceMaterial>>,
    mut looks: ResMut<Looks>,
    assets: Res<AssetServer>,
    config: Res<crate::ModelsConfig>,
    mut roots: Query<(&Model, &mut Rig)>,
    children: Query<&Children>,
    primitives: Query<(), With<MeshMaterial3d<StandardMaterial>>>,
) {
    let textures = looks.0.get_or_insert_with(|| {
        Textures::load(&assets, &format!("{}/{}", config.dir, FOLDERS[detail.near]))
    });
    if !textures.prepare(&mut images) {
        return;
    }
    for (model, mut rig) in &mut roots {
        if rig.dressed() {
            continue;
        }
        let name = crate::model_name(model.kind);
        let (Some(near), Some(far)) = (library.get(detail.near, name), library.get(LO, name))
        else {
            continue;
        };
        let material = textures.material(model.faction, false, &mut materials);
        let mut drawn = Vec::new();
        for (node, node_name) in &rig.nodes {
            let meshes = [near.get(node_name), far.get(node_name)].map(Option::<&_>::cloned);
            if meshes.iter().all(Option::is_none) {
                continue;
            }
            for child in children.get(*node).into_iter().flatten() {
                if primitives.contains(*child) {
                    commands.entity(*child).despawn();
                }
            }
            let mut entity = commands.entity(*node);
            entity.insert((MeshMaterial3d(material.clone()), MeshTag::new(0)));
            if let Some(mesh) = &meshes[0] {
                entity.insert(Mesh3d(mesh.clone()));
            }
            drawn.push((*node, meshes));
        }
        rig.drawn = drawn;
        rig.level = detail.near;
    }
}

/// Camera distances at which the full set gives way to the light one, and returns.
pub const FAR: f32 = 34.0;
const NEAR: f32 = 31.0;

/// Swaps meshes by distance; textures and materials stay.
pub fn level_of_detail(
    mut commands: Commands,
    detail: Res<Detail>,
    camera: Query<&GlobalTransform, With<MainCamera>>,
    mut roots: Query<(&Transform, &mut Rig)>,
) {
    let (HI, Ok(camera)) = (detail.near, camera.single()) else {
        return;
    };
    for (transform, mut rig) in &mut roots {
        let distance = camera.translation().distance(transform.translation);
        let level = if distance > FAR {
            LO
        } else if distance < NEAR {
            HI
        } else {
            rig.level
        };
        if level == rig.level || !rig.dressed() {
            continue;
        }
        rig.level = level;
        for (node, meshes) in &rig.drawn {
            match &meshes[usize::from(level == LO)] {
                Some(mesh) => commands.entity(*node).insert(Mesh3d(mesh.clone())),
                None => commands.entity(*node).remove::<Mesh3d>(),
            };
        }
    }
}

/// What the shader reads per mesh: unit number, battle damage, a harvester's load.
pub fn tag(number: u32, damaged: bool, load: u32) -> u32 {
    number % 100 | u32::from(damaged) << 7 | load.min(3) << 8
}

/// Tag bits of a unit that is only partly there: how much of it, in the bits a Crucible
/// has its lamps in, and a flag.
fn sheer(presence: f32) -> u32 {
    (presence.clamp(0.0, 1.0) * 63.0).round() as u32 * (1 << 10) | 1 << 30
}

pub fn paint(
    mut commands: Commands,
    sim: Res<Sim>,
    mut looks: ResMut<Looks>,
    mut materials: ResMut<Assets<SurfaceMaterial>>,
    mut roots: Query<(&SimEntity, &Model, &Motion, &mut Rig)>,
) {
    for (id, model, motion, mut rig) in &mut roots {
        let Some(e) = sim.world.entity(id.0) else {
            continue;
        };
        // Everything but a harvester glows at the middle step.
        let load = if crate::model_name(e.kind) == "gleaner" {
            (e.cargo * 3).div_ceil(GLEANER_CAPACITY)
        } else {
            2
        };
        let mut value = tag(e.id.0, e.hp < stats(model.kind).hp * 0.5, load as u32);
        if model.kind == Kind::Structure(StructureKind::Crucible) {
            value |= motion.silo.tag();
        }
        let partly = motion.presence < 1.0 && matches!(model.kind, Kind::Unit(_));
        if partly {
            value |= sheer(motion.presence);
        }
        if !rig.dressed() || rig.tag == Some(value) {
            continue;
        }
        if rig.sheer != partly
            && let Some(textures) = &mut looks.0
        {
            let material = textures.material(model.faction, partly, &mut materials);
            for (node, _) in &rig.drawn {
                commands
                    .entity(*node)
                    .insert(MeshMaterial3d(material.clone()));
            }
            rig.sheer = partly;
        }
        // A shadow is there or not: it goes halfway through.
        let shadow = !partly || motion.presence > 0.5;
        if rig.shadow != shadow {
            for (node, _) in &rig.drawn {
                let mut node = commands.entity(*node);
                if shadow {
                    node.remove::<NotShadowCaster>();
                } else {
                    node.insert(NotShadowCaster);
                }
            }
            rig.shadow = shadow;
        }
        for (node, _) in &rig.drawn {
            commands.entity(*node).insert(MeshTag::new(value));
        }
        rig.tag = Some(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn node_names_map_to_sides() {
        assert_eq!(
            Part::from_node("wheel_fr"),
            Some(Part::Wheel { left: false })
        );
        assert_eq!(
            Part::from_node("wheel_bl1"),
            Some(Part::Wheel { left: true })
        );
        assert_eq!(
            Part::from_node("tread_bot_fl"),
            Some(Part::Tread {
                left: true,
                top: false
            })
        );
        assert_eq!(Part::from_node("pod_fl"), None);
    }

    #[test]
    fn tag_packs_number_damage_and_load() {
        assert_eq!(tag(137, false, 0), 37);
        assert_eq!(tag(5, true, 9), 5 | 128 | 3 << 8);
    }
}
