//! The shared model material and its textures.

use bevy::asset::embedded_asset;
use bevy::image::{
    ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor,
};
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use dryline_sim::Faction;

pub type SurfaceMaterial = ExtendedMaterial<StandardMaterial, Surface>;

#[derive(ShaderType, Clone, Debug)]
pub struct Palette {
    color: [Vec4; 13],
    roughness: [Vec4; 13],
    faction: UVec4,
}

#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
pub struct Surface {
    #[uniform(100)]
    palette: Palette,
    #[texture(101)]
    #[sampler(105)]
    surface: Handle<Image>,
    #[texture(102)]
    grime: Handle<Image>,
    #[texture(103)]
    trim: Handle<Image>,
    #[texture(104)]
    decals: Handle<Image>,
}

impl MaterialExtension for Surface {
    fn fragment_shader() -> ShaderRef {
        "embedded://dryline_models/surface.wesl".into()
    }
}

pub fn plugin(app: &mut App) {
    embedded_asset!(app, "surface.wesl");
    app.add_plugins(MaterialPlugin::<SurfaceMaterial>::default());
}

/// Faction colours, linear: primary paint, accent, secondary plates.
fn livery(faction: Faction) -> [Vec3; 3] {
    let rgb = Vec3::new;
    match faction {
        Faction::Meridian => [
            rgb(0.64, 0.57, 0.42),
            rgb(0.022, 0.088, 0.42),
            rgb(0.36, 0.33, 0.27),
        ],
        // Charcoal lifted a little, with lighter plates, so it does not read as a black blob.
        Faction::Cinder => [
            rgb(0.105, 0.098, 0.102),
            rgb(0.72, 0.058, 0.014),
            rgb(0.25, 0.23, 0.215),
        ],
        Faction::Windward => [
            rgb(0.22, 0.33, 0.19),
            rgb(0.19, 0.066, 0.37),
            rgb(0.40, 0.44, 0.30),
        ],
    }
}

fn palette(faction: Faction) -> Palette {
    let [primary, accent, trim] = livery(faction);
    // (colour, metalness, roughness, emission) in the order of `kit.MATERIALS`.
    let table = [
        (primary, 0.12, 0.55, 0.0),
        (accent, 0.18, 0.44, 0.0),
        (Vec3::new(0.05, 0.052, 0.06), 0.72, 0.48, 0.0),
        (Vec3::new(0.36, 0.34, 0.31), 0.9, 0.34, 0.0),
        (Vec3::new(0.018, 0.017, 0.016), 0.0, 0.88, 0.0),
        (Vec3::new(0.006, 0.27, 0.235), 0.0, 0.1, 0.75),
        (Vec3::new(1.0, 0.62, 0.25), 0.0, 0.3, 4.0),
        (Vec3::new(0.20, 0.125, 0.08), 0.0, 0.95, 0.0),
        (Vec3::new(0.8, 0.78, 0.7), 0.0, 0.6, 0.0),
        (trim, 0.15, 0.55, 0.0),
        (Vec3::new(1.0, 0.004, 0.001), 0.0, 0.3, 2.6),
        // The missile's pale paint, then the same where frost gathers.
        (Vec3::new(0.50, 0.49, 0.455), 0.0, 0.4, 0.0),
        (Vec3::new(0.50, 0.49, 0.455), 0.0, 0.4, 0.0),
    ];
    Palette {
        color: table.map(|(c, metallic, _, _)| c.extend(metallic)),
        roughness: table
            .map(|(_, _, roughness, emission)| Vec4::new(roughness, emission, 0.0, 0.0)),
        faction: UVec4::new(faction as u32, 0, 0, 0),
    }
}

/// The four shared textures of one detail set, mipmapped once they arrive.
pub struct Textures {
    maps: [Handle<Image>; 4],
    materials: [Option<Handle<SurfaceMaterial>>; 3],
    /// The same, see-through, for units coming into sight or leaving it.
    sheer: [Option<Handle<SurfaceMaterial>>; 3],
    ready: bool,
}

impl Textures {
    pub fn load(assets: &AssetServer, folder: &str) -> Self {
        let maps = ["surface", "grime", "trim", "decals"].map(|name| {
            assets
                .load_builder()
                .with_settings(|s: &mut ImageLoaderSettings| {
                    s.is_srgb = false;
                    s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                        address_mode_u: ImageAddressMode::Repeat,
                        address_mode_v: ImageAddressMode::Repeat,
                        mag_filter: ImageFilterMode::Linear,
                        min_filter: ImageFilterMode::Linear,
                        mipmap_filter: ImageFilterMode::Linear,
                        anisotropy_clamp: 8,
                        ..default()
                    });
                })
                .load(format!("{folder}/{name}.png"))
        });
        Self {
            maps,
            materials: [None, None, None],
            sheer: [None, None, None],
            ready: false,
        }
    }

    /// Builds the mip chains; true once the textures can be used.
    pub fn prepare(&mut self, images: &mut Assets<Image>) -> bool {
        if !self.ready && self.maps.iter().all(|h| images.contains(h)) {
            for handle in &self.maps {
                if let Some(mut image) = images.get_mut(handle) {
                    add_mips(&mut image);
                }
            }
            self.ready = true;
        }
        self.ready
    }

    pub fn material(
        &mut self,
        faction: Faction,
        sheer: bool,
        materials: &mut Assets<SurfaceMaterial>,
    ) -> Handle<SurfaceMaterial> {
        let [surface, grime, trim, decals] = self.maps.clone();
        let (made, alpha_mode) = if sheer {
            (&mut self.sheer, AlphaMode::Blend)
        } else {
            (&mut self.materials, AlphaMode::Opaque)
        };
        made[faction as usize]
            .get_or_insert_with(|| {
                materials.add(SurfaceMaterial {
                    base: StandardMaterial {
                        alpha_mode,
                        ..default()
                    },
                    extension: Surface {
                        palette: palette(faction),
                        surface,
                        grime,
                        trim,
                        decals,
                    },
                })
            })
            .clone()
    }
}

/// Appends box-filtered mip levels to an RGBA8 image; Bevy does not for PNG files.
fn add_mips(image: &mut Image) {
    let size = image.texture_descriptor.size;
    let Some(data) = image.data.as_mut() else {
        return;
    };
    if image.texture_descriptor.mip_level_count > 1
        || data.len() != (size.width * size.height * 4) as usize
    {
        return;
    }
    let (mut w, mut h, mut start, mut levels) = (size.width as usize, size.height as usize, 0, 1);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let next = data.len();
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let at = |x: usize, y: usize| {
                        u32::from(data[start + (y.min(h - 1) * w + x.min(w - 1)) * 4 + c])
                    };
                    let sum = at(2 * x, 2 * y)
                        + at(2 * x + 1, 2 * y)
                        + at(2 * x, 2 * y + 1)
                        + at(2 * x + 1, 2 * y + 1);
                    data.push(((sum + 2) / 4) as u8);
                }
            }
        }
        (w, h, start) = (nw, nh, next);
        levels += 1;
    }
    image.texture_descriptor.mip_level_count = levels;
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::asset::RenderAssetUsages;
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

    #[test]
    fn mips_go_down_to_one_texel() {
        let mut image = Image::new(
            Extent3d {
                width: 8,
                height: 4,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![100; 8 * 4 * 4],
            TextureFormat::Rgba8Unorm,
            RenderAssetUsages::default(),
        );
        add_mips(&mut image);
        assert_eq!(image.texture_descriptor.mip_level_count, 4);
        let data = image.data.unwrap();
        assert_eq!(data.len(), (32 + 8 + 2 + 1) * 4);
        assert!(data.iter().all(|&v| v == 100));
    }
}
