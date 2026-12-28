//! Meshes of every model and detail level, merged to one per moving node.

use std::collections::HashMap;

use bevy::gltf::{Gltf, GltfMesh, GltfNode};
use bevy::prelude::*;

/// Full detail for close views on [`dryline_view::Quality::High`], and the light set.
pub const FOLDERS: [&str; 2] = ["hi", "lo"];
pub const HI: usize = 0;
pub const LO: usize = 1;

/// Node name to merged mesh.
pub type Meshes = HashMap<String, Handle<Mesh>>;

#[derive(Resource, Default)]
pub struct Library {
    loading: Vec<(usize, &'static str, Handle<Gltf>)>,
    merged: HashMap<(usize, &'static str), Meshes>,
}

impl Library {
    pub fn load(&mut self, assets: &AssetServer, level: usize, name: &'static str, path: String) {
        self.loading.push((level, name, assets.load(path)));
    }

    pub fn get(&self, level: usize, name: &'static str) -> Option<&Meshes> {
        self.merged.get(&(level, name))
    }
}

/// Merges the material primitives of each node as files arrive. Which material a
/// vertex has is in its colour, so one draw per node is enough.
pub fn merge(
    mut library: ResMut<Library>,
    assets: Res<AssetServer>,
    gltfs: Res<Assets<Gltf>>,
    nodes: Res<Assets<GltfNode>>,
    parts: Res<Assets<GltfMesh>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Library { loading, merged } = &mut *library;
    loading.retain(|(level, name, handle)| {
        if !assets.is_loaded_with_dependencies(handle) {
            return true;
        }
        let Some(gltf) = gltfs.get(handle) else {
            return true;
        };
        let mut out = Meshes::new();
        for node in gltf.nodes.iter().filter_map(|h| nodes.get(h)) {
            let Some(group) = node.mesh.as_ref().and_then(|h| parts.get(h)) else {
                continue;
            };
            let mut whole: Option<Mesh> = None;
            for primitive in &group.primitives {
                let Some(mesh) = meshes.get(&primitive.mesh) else {
                    continue;
                };
                match &mut whole {
                    None => whole = Some(mesh.clone()),
                    Some(whole) => {
                        if let Err(error) = whole.merge(mesh) {
                            error!("{name}/{}: {error}", node.name);
                        }
                    }
                }
            }
            if let Some(mesh) = whole {
                out.insert(node.name.clone(), meshes.add(mesh));
            }
        }
        merged.insert((*level, *name), out);
        false
    });
}
