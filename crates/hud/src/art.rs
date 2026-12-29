//! Painted interface art: frames, portraits, emblems and signs.
//!
//! It is built into the program, so nothing pops in while the menu is already on screen.
//! `assets/ui/cards` comes from the `portraits` example of the models crate,
//! the rest from `tools/blender/ui`.

use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, ImageFilterMode, ImageSampler, ImageSamplerDescriptor, ImageType};
use bevy::prelude::*;
use bevy::ui::widget::NodeImageMode;
use dryline_sim::{Faction, Kind, StructureKind, UnitKind};

use crate::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Art {
    Panel,
    Button,
    ButtonHover,
    ButtonOn,
    Card,
    CardHover,
    CardOn,
    Title(Lang),
    Emblem(Faction),
    Portrait(Kind, Faction),
    Glass,
    Power,
    Storm,
    Sun,
    Attack,
    Stop,
    Sell,
    Map,
    Arrow,
    /// Our replacement for the system cursor, tip near the top left.
    Cursor,
}

/// Source pixels of the corners of a frame, and how wide they are drawn, in interface units.
const PANEL_CORNER: (f32, f32) = (48.0, 20.0);
const BUTTON_CORNER: (f32, f32) = (28.0, 11.0);

macro_rules! png {
    ($($name:literal),+) => {
        include_bytes!(concat!("../../../assets/ui/", $($name,)+ ".png")).as_slice()
    };
}

macro_rules! portraits {
    ($faction:expr, $($kind:expr => $name:literal),* $(,)?) => {
        match $faction {
            Faction::Meridian => [$(($kind, png!("cards/", $name, "_meridian"))),*],
            Faction::Cinder => [$(($kind, png!("cards/", $name, "_cinder"))),*],
            Faction::Windward => [$(($kind, png!("cards/", $name, "_windward"))),*],
        }
    };
}

const FACTIONS: [Faction; 3] = [Faction::Meridian, Faction::Cinder, Faction::Windward];

fn portraits(faction: Faction) -> [(Kind, &'static [u8]); 11] {
    use StructureKind::*;
    use UnitKind::*;
    portraits!(
        faction,
        Kind::Structure(Anchor) => "anchor",
        Kind::Structure(Vane) => "vane",
        Kind::Structure(Kiln) => "kiln",
        Kind::Structure(Foundry) => "foundry",
        Kind::Structure(Spire) => "spire",
        Kind::Structure(Lance) => "lance",
        Kind::Structure(Crucible) => "crucible",
        Kind::Unit(Gleaner) => "gleaner",
        Kind::Unit(Jackal) => "jackal",
        Kind::Unit(Mastiff) => "mastiff",
        Kind::Unit(Heron) => "heron",
    )
}

pub(crate) fn sources() -> Vec<(Art, &'static [u8])> {
    let mut all = vec![
        (Art::Panel, png!("panel")),
        (Art::Button, png!("button")),
        (Art::ButtonHover, png!("button_hover")),
        (Art::ButtonOn, png!("button_on")),
        (Art::Card, png!("card")),
        (Art::CardHover, png!("card_hover")),
        (Art::CardOn, png!("card_on")),
        (Art::Title(Lang::Ru), png!("title_ru")),
        (Art::Title(Lang::En), png!("title_en")),
        (Art::Emblem(Faction::Meridian), png!("emblem_meridian")),
        (Art::Emblem(Faction::Cinder), png!("emblem_cinder")),
        (Art::Emblem(Faction::Windward), png!("emblem_windward")),
        (Art::Glass, png!("icon_glass")),
        (Art::Power, png!("icon_power")),
        (Art::Storm, png!("icon_storm")),
        (Art::Sun, png!("icon_sun")),
        (Art::Attack, png!("icon_attack")),
        (Art::Stop, png!("icon_stop")),
        (Art::Sell, png!("icon_sell")),
        (Art::Map, png!("icon_map")),
        (Art::Arrow, png!("arrow")),
        (Art::Cursor, png!("cursor")),
    ];
    for f in FACTIONS {
        all.extend(portraits(f).map(|(kind, bytes)| (Art::Portrait(kind, f), bytes)));
    }
    all
}

#[derive(Resource)]
pub struct Gallery(std::collections::HashMap<Art, (Handle<Image>, f32)>);

impl Gallery {
    pub fn get(&self, art: Art) -> Handle<Image> {
        self.0.get(&art).map(|a| a.0.clone()).unwrap_or_default()
    }

    /// Width over height.
    pub fn ratio(&self, art: Art) -> f32 {
        self.0.get(&art).map_or(1.0, |a| a.1)
    }

    /// The picture, filling its node.
    pub fn picture(&self, art: Art) -> ImageNode {
        let mode = match art {
            Art::Panel => sliced(PANEL_CORNER),
            Art::Button | Art::ButtonHover | Art::ButtonOn => sliced(BUTTON_CORNER),
            _ => NodeImageMode::Stretch,
        };
        // Over the padding as well.
        ImageNode { visual_box: VisualBox::BorderBox, ..ImageNode::new(self.get(art)).with_mode(mode) }
    }
}

fn sliced((pixels, units): (f32, f32)) -> NodeImageMode {
    NodeImageMode::Sliced(TextureSlicer {
        border: BorderRect::all(pixels),
        center_scale_mode: SliceScaleMode::Stretch,
        sides_scale_mode: SliceScaleMode::Stretch,
        max_corner_scale: units / pixels,
    })
}

/// A frame that changes under the pointer, and one for the chosen state.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq)]
pub struct Skin {
    pub card: bool,
    pub on: bool,
}

impl Skin {
    pub const BUTTON: Self = Self { card: false, on: false };
    pub const CARD: Self = Self { card: true, on: false };

    pub fn chosen(self, on: bool) -> Self {
        Self { on, ..self }
    }

    pub fn art(self, hovered: bool) -> Art {
        match (self.card, self.on, hovered) {
            (false, true, _) => Art::ButtonOn,
            (false, false, true) => Art::ButtonHover,
            (false, false, false) => Art::Button,
            (true, true, _) => Art::CardOn,
            (true, false, true) => Art::CardHover,
            (true, false, false) => Art::Card,
        }
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(PreStartup, load);
}

fn load(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let pictures = sources().into_iter().map(|(art, bytes)| {
        let framing = matches!(art, Art::Panel | Art::Button | Art::ButtonHover | Art::ButtonOn);
        let image = decode(bytes, !framing);
        let ratio = image.width() as f32 / image.height() as f32;
        (art, (images.add(image), ratio))
    });
    commands.insert_resource(Gallery(pictures.collect()));
}

/// Decodes a picture and adds smaller copies of it, without which it glitters when drawn small.
/// Stretched frames go without: where their slices meet, the smallest copy would show as a line.
pub(crate) fn decode(bytes: &[u8], smaller: bool) -> Image {
    let read = Image::from_buffer(
        bytes,
        ImageType::Extension("png"),
        CompressedImageFormats::NONE,
        true,
        ImageSampler::Descriptor(ImageSamplerDescriptor { mipmap_filter: ImageFilterMode::Linear, ..ImageSamplerDescriptor::linear() }),
        RenderAssetUsages::RENDER_WORLD,
    );
    let mut image = read.expect("built-in art is valid");
    let (mut w, mut h) = (image.width() as usize, image.height() as usize);
    let Some(data) = image.data.as_mut().filter(|d| d.len() == w * h * 4) else { return image };
    let mut level = data.clone();
    let mut levels = 1;
    while smaller && (w > 1 || h > 1) {
        (level, w, h) = halved(&level, w, h);
        data.extend(&level);
        levels += 1;
    }
    image.texture_descriptor.mip_level_count = levels;
    image
}

/// Half the size, averaging light rather than numbers, and leaving out clear pixels' colour.
fn halved(from: &[u8], w: usize, h: usize) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut to = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        for x in 0..nw {
            let mut sum = [0.0f32; 4];
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let at = ((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4;
                let alpha = f32::from(from[at + 3]) / 255.0;
                for c in 0..3 {
                    // Close enough to the sRGB curve.
                    sum[c] += (f32::from(from[at + c]) / 255.0).powi(2) * alpha;
                }
                sum[3] += alpha;
            }
            let weight = sum[3].max(1e-4);
            to.extend([sum[0], sum[1], sum[2]].map(|c| ((c / weight).sqrt() * 255.0).round() as u8));
            to.push((sum[3] * 0.25 * 255.0).round() as u8);
        }
    }
    (to, nw, nh)
}
