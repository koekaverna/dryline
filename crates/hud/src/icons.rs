//! Our own line icons, rasterised at startup from a few primitives.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use dryline_sim::{Kind, StructureKind, UnitKind};

const GRID: f32 = 64.0;
const PIXELS: u32 = 128;

/// Coordinates are on a 64x64 grid, y down.
enum Shape {
    Line(f32, f32, f32, f32, f32),
    Ring(f32, f32, f32, f32),
    Disc(f32, f32, f32),
    Fill(&'static [(f32, f32)]),
}

use Shape::{Disc, Fill, Line, Ring};

impl Shape {
    /// Signed distance, negative inside.
    fn distance(&self, p: Vec2) -> f32 {
        let v = |x, y| Vec2::new(x, y);
        let segment = |a: Vec2, b: Vec2| {
            let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
            p.distance(a + (b - a) * t)
        };
        match *self {
            Line(x0, y0, x1, y1, w) => segment(v(x0, y0), v(x1, y1)) - w * 0.5,
            Ring(x, y, r, w) => (p.distance(v(x, y)) - r).abs() - w * 0.5,
            Disc(x, y, r) => p.distance(v(x, y)) - r,
            Fill(points) => {
                let mut inside = false;
                let mut nearest = f32::MAX;
                for (i, &(x, y)) in points.iter().enumerate() {
                    let (a, b) = (v(x, y), Vec2::from(points[(i + 1) % points.len()]));
                    nearest = nearest.min(segment(a, b));
                    if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                        inside = !inside;
                    }
                }
                if inside { -nearest } else { nearest }
            }
        }
    }
}

fn shapes(icon: Icon) -> &'static [Shape] {
    use StructureKind::*;
    use UnitKind::*;
    match icon {
        Icon::Kind(Kind::Structure(Anchor)) => &[
            Ring(32.0, 11.0, 6.0, 4.0),
            Line(32.0, 17.0, 32.0, 56.0, 6.0),
            Line(20.0, 25.0, 44.0, 25.0, 4.0),
            Fill(&[(32.0, 60.0), (8.0, 40.0), (20.0, 42.0), (32.0, 50.0), (44.0, 42.0), (56.0, 40.0)]),
        ],
        Icon::Kind(Kind::Structure(Vane)) => &[
            Line(32.0, 14.0, 32.0, 56.0, 4.0),
            Line(36.0, 2.0, 29.0, 9.0, 3.0),
            Line(29.0, 9.0, 35.0, 9.0, 3.0),
            Line(35.0, 9.0, 30.0, 16.0, 3.0),
            Fill(&[(30.0, 16.0), (16.0, 19.0), (9.0, 27.0), (10.0, 38.0), (16.0, 30.0), (23.0, 27.0), (30.0, 28.0)]),
            Fill(&[(34.0, 30.0), (48.0, 31.0), (55.0, 39.0), (54.0, 50.0), (48.0, 43.0), (41.0, 40.0), (34.0, 42.0)]),
            Line(18.0, 59.0, 46.0, 59.0, 6.0),
        ],
        Icon::Kind(Kind::Structure(Kiln)) => &[
            Ring(32.0, 34.0, 23.0, 5.0),
            Disc(32.0, 34.0, 10.0),
            Line(32.0, 34.0, 32.0, 60.0, 6.0),
            Line(20.0, 6.0, 20.0, 12.0, 5.0),
            Line(44.0, 6.0, 44.0, 12.0, 5.0),
        ],
        Icon::Kind(Kind::Structure(Foundry)) => &[
            Fill(&[(6.0, 30.0), (22.0, 16.0), (22.0, 28.0), (40.0, 16.0), (40.0, 28.0), (58.0, 16.0), (58.0, 34.0), (6.0, 34.0)]),
            Line(9.0, 34.0, 9.0, 56.0, 6.0),
            Line(55.0, 34.0, 55.0, 56.0, 6.0),
            Line(9.0, 56.0, 55.0, 56.0, 6.0),
            Fill(&[(22.0, 56.0), (22.0, 40.0), (42.0, 40.0), (42.0, 56.0)]),
        ],
        Icon::Kind(Kind::Structure(Spire)) => &[
            Line(22.0, 58.0, 32.0, 20.0, 4.0),
            Line(42.0, 58.0, 32.0, 20.0, 4.0),
            Line(26.0, 44.0, 38.0, 44.0, 3.0),
            Disc(32.0, 18.0, 5.0),
            Line(17.0, 8.0, 12.0, 18.0, 4.0),
            Line(12.0, 18.0, 17.0, 28.0, 4.0),
            Line(47.0, 8.0, 52.0, 18.0, 4.0),
            Line(52.0, 18.0, 47.0, 28.0, 4.0),
        ],
        Icon::Kind(Kind::Structure(Lance)) => &[
            Fill(&[(12.0, 58.0), (20.0, 42.0), (40.0, 42.0), (48.0, 58.0)]),
            Disc(30.0, 36.0, 10.0),
            Line(30.0, 36.0, 56.0, 8.0, 7.0),
        ],
        Icon::Kind(Kind::Structure(Crucible)) => &[
            Fill(&[(32.0, 2.0), (39.0, 15.0), (39.0, 40.0), (25.0, 40.0), (25.0, 15.0)]),
            Fill(&[(25.0, 27.0), (25.0, 40.0), (17.0, 45.0), (17.0, 37.0)]),
            Fill(&[(39.0, 27.0), (47.0, 37.0), (47.0, 45.0), (39.0, 40.0)]),
            Line(10.0, 14.0, 10.0, 48.0, 4.0),
            Line(54.0, 14.0, 54.0, 48.0, 4.0),
            Fill(&[(5.0, 48.0), (59.0, 48.0), (53.0, 61.0), (11.0, 61.0)]),
        ],
        Icon::Kind(Kind::Unit(Gleaner)) => &[
            Fill(&[(18.0, 18.0), (52.0, 18.0), (58.0, 26.0), (58.0, 40.0), (18.0, 40.0)]),
            Disc(23.0, 47.0, 7.0),
            Disc(39.0, 47.0, 7.0),
            Disc(54.0, 47.0, 7.0),
            Line(14.0, 22.0, 4.0, 50.0, 4.0),
            Line(11.0, 31.0, 3.0, 31.0, 3.0),
            Line(9.0, 40.0, 2.0, 40.0, 3.0),
        ],
        Icon::Kind(Kind::Unit(Jackal)) => &[
            Line(14.0, 16.0, 50.0, 48.0, 4.0),
            Line(14.0, 48.0, 50.0, 16.0, 4.0),
            Disc(12.0, 14.0, 9.0),
            Disc(52.0, 14.0, 9.0),
            Disc(12.0, 50.0, 9.0),
            Disc(52.0, 50.0, 9.0),
            Fill(&[(24.0, 24.0), (40.0, 24.0), (40.0, 40.0), (24.0, 40.0)]),
        ],
        Icon::Kind(Kind::Unit(Mastiff)) => &[
            Line(8.0, 52.0, 22.0, 52.0, 10.0),
            Line(42.0, 52.0, 56.0, 52.0, 10.0),
            Fill(&[(6.0, 44.0), (18.0, 32.0), (46.0, 32.0), (58.0, 44.0)]),
            Fill(&[(18.0, 32.0), (24.0, 20.0), (38.0, 20.0), (42.0, 32.0)]),
            Line(36.0, 25.0, 62.0, 25.0, 5.0),
        ],
        Icon::Kind(Kind::Unit(Heron)) => &[
            Line(22.0, 34.0, 12.0, 46.0, 5.0),
            Line(12.0, 46.0, 18.0, 60.0, 5.0),
            Line(34.0, 34.0, 44.0, 46.0, 5.0),
            Line(44.0, 46.0, 38.0, 60.0, 5.0),
            Disc(28.0, 30.0, 10.0),
            Line(8.0, 40.0, 60.0, 8.0, 5.0),
        ],
        Icon::Glass => &[
            Fill(&[(36.0, 3.0), (48.0, 24.0), (40.0, 61.0), (26.0, 44.0)]),
            Fill(&[(14.0, 20.0), (25.0, 30.0), (26.0, 50.0), (16.0, 40.0)]),
            Line(46.0, 38.0, 56.0, 30.0, 5.0),
        ],
        Icon::Power => &[Fill(&[(38.0, 2.0), (12.0, 36.0), (28.0, 36.0), (22.0, 62.0), (52.0, 24.0), (34.0, 24.0)])],
        Icon::Arrow => &[Fill(&[(62.0, 32.0), (32.0, 6.0), (32.0, 22.0), (4.0, 22.0), (4.0, 42.0), (32.0, 42.0), (32.0, 58.0)])],
        Icon::Cursor => &[
            Ring(32.0, 32.0, 14.0, 4.0),
            Line(32.0, 4.0, 32.0, 16.0, 4.0),
            Line(32.0, 48.0, 32.0, 60.0, 4.0),
            Line(4.0, 32.0, 16.0, 32.0, 4.0),
            Line(48.0, 32.0, 60.0, 32.0, 4.0),
            Disc(32.0, 32.0, 3.0),
        ],
        Icon::Hand => &[Fill(&[(10.0, 8.0), (16.0, 54.0), (27.0, 38.0), (47.0, 38.0)])],
        Icon::HandEdge => &[
            Fill(&[(10.0, 8.0), (16.0, 54.0), (27.0, 38.0), (47.0, 38.0)]),
            Line(10.0, 8.0, 16.0, 54.0, 10.0),
            Line(16.0, 54.0, 27.0, 38.0, 10.0),
            Line(27.0, 38.0, 47.0, 38.0, 10.0),
            Line(47.0, 38.0, 10.0, 8.0, 10.0),
        ],
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Kind(Kind),
    Glass,
    Power,
    Arrow,
    Cursor,
    /// Our replacement for the system cursor, tip near the top left.
    Hand,
    /// The same, wider: drawn underneath as an outline.
    HandEdge,
}

fn render(icon: Icon) -> Image {
    let cell = GRID / PIXELS as f32;
    let mut data = Vec::with_capacity((PIXELS * PIXELS * 4) as usize);
    for y in 0..PIXELS {
        for x in 0..PIXELS {
            let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * cell;
            let d = shapes(icon).iter().map(|s| s.distance(p)).fold(f32::MAX, f32::min);
            let alpha = (0.5 - d / cell).clamp(0.0, 1.0);
            data.extend([255, 255, 255, (alpha * 255.0) as u8]);
        }
    }
    let size = Extent3d { width: PIXELS, height: PIXELS, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::default())
}

#[derive(Resource)]
pub struct Icons(std::collections::HashMap<Icon, Handle<Image>>);

impl Icons {
    pub fn get(&self, icon: Icon) -> Handle<Image> {
        self.0.get(&icon).cloned().unwrap_or_default()
    }
}

pub(crate) fn plugin(app: &mut App) {
    app.add_systems(PreStartup, load);
}

fn load(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let kinds = crate::build::STRUCTURES
        .map(Kind::Structure)
        .into_iter()
        .chain([UnitKind::Gleaner, UnitKind::Jackal, UnitKind::Mastiff, UnitKind::Heron].map(Kind::Unit))
        .map(Icon::Kind)
        .chain([Icon::Glass, Icon::Power, Icon::Arrow, Icon::Cursor, Icon::Hand, Icon::HandEdge]);
    commands.insert_resource(Icons(kinds.map(|i| (i, images.add(render(i)))).collect()));
}
