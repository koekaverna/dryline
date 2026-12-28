//! The visible ground as a function of map position. On every tile a unit can
//! stand on it follows `Map::elevation` closely; the freedom is used elsewhere.

use bevy::math::{Vec2, Vec3};
use dryline_sim::{Ground, Map, Tile, V2};

use crate::noise;

/// Level of the lowest mesa tops, above anything the simulation puts under them.
const MESA_TOP: f32 = 3.95;
/// How far the desert is drawn beyond the map edge.
pub const HORIZON: f32 = 700.0;

pub struct Shape<'a> {
    pub map: &'a Map,
}

impl Shape<'_> {
    pub fn size(&self) -> Vec2 {
        Vec2::new(self.map.width as f32, self.map.height as f32)
    }

    fn outside(&self, p: Vec2) -> f32 {
        p.distance(p.clamp(Vec2::ZERO, self.size()))
    }

    fn tile(&self, x: i32, y: i32) -> Ground {
        let t = Tile::new(x.clamp(0, self.map.width - 1), y.clamp(0, self.map.height - 1));
        self.map.get(t).map_or(Ground::Sand, |c| c.ground)
    }

    /// Bilinear blend between tile centres of a per-tile property.
    fn blend(&self, p: Vec2, value: impl Fn(Ground) -> f32) -> f32 {
        let q = p - 0.5;
        let cell = q.floor();
        let (x, y) = (cell.x as i32, cell.y as i32);
        let t = q - cell;
        let at = |x, y| value(self.tile(x, y));
        let top = at(x, y) * (1.0 - t.x) + at(x + 1, y) * t.x;
        let bottom = at(x, y + 1) * (1.0 - t.x) + at(x + 1, y + 1) * t.x;
        top * (1.0 - t.y) + bottom * t.y
    }

    /// 0 on sand to 1 on bedrock, 0.5 on the tile border.
    pub fn rock(&self, p: Vec2) -> f32 {
        let rock = self.blend(p, |g| f32::from(matches!(g, Ground::Rock | Ground::Cliff)));
        let far = smooth(0.0, 6.0, self.outside(p));
        rock * (1.0 - far) + self.butte(p).1 * far
    }

    /// 1 where soft deep dunes are.
    fn duneness(&self, p: Vec2) -> f32 {
        self.blend(p, |g| f32::from(g == Ground::Dune))
    }

    /// Sharp-crested ridges running across the prevailing wind, -0.5..0.5.
    fn crest(p: Vec2) -> f32 {
        let q = Vec2::new(p.x * 0.93 + p.y * 0.36, p.y * 0.93 - p.x * 0.36);
        let warp = noise::fbm(q * 0.21, 3, 0) * 5.0;
        let phase = (q.x * 0.42 + warp).fract().abs();
        let edge = 0.72;
        let saw = if phase < edge { phase / edge } else { (1.0 - phase) / (1.0 - edge) };
        saw.powf(1.6) - 0.5
    }

    /// Far mesas on the horizon: (height, rock weight).
    fn butte(&self, p: Vec2) -> (f32, f32) {
        let d = self.outside(p);
        let n = noise::fbm(p * 0.018 + 31.0, 4, 0);
        let mesa = smooth(0.66, 0.70, n) * smooth(45.0, 90.0, d);
        let tall = 7.0 + 16.0 * noise::fbm(p * 0.006, 2, 0) + 1.5 * smooth(0.72, 0.73, n);
        (mesa * tall, smooth(0.63, 0.67, n) * smooth(45.0, 90.0, d))
    }

    /// Height of the sand and bedrock surface (cliff mesas sit on top of it).
    pub fn height(&self, p: Vec2) -> f32 {
        let base = self.map.elevation(V2::new(p.x, p.y));
        let open = (1.0 - self.blend(p, |g| f32::from(matches!(g, Ground::Rock | Ground::Cliff)))).max(0.0);
        let dune = self.duneness(p);
        let ripple = (noise::fbm(p * 0.9, 3, 0) - 0.5) * 0.07;
        // A crisp lip where bedrock breaks out of the sand, flush again further in
        // so that units and structures on the plateau neither sink nor float.
        let bedrock = self.blend(p, |g| f32::from(g == Ground::Rock)) + (noise::fbm(p * 1.9, 2, 0) - 0.5) * 0.3;
        let ledge = 0.08 * smooth(0.46, 0.56, bedrock) - 0.07 * smooth(0.62, 0.92, bedrock);
        let near = base + open * (ripple + dune * Self::crest(p) * 0.17) + ledge;

        let d = self.outside(p);
        if d <= 0.0 {
            return near;
        }
        let swell = noise::fbm(p * 0.022, 3, 0);
        let ridge = 1.0 - (noise::fbm(p * Vec2::new(0.05, 0.028) + 3.0, 3, 0) * 2.0 - 1.0).abs();
        let grow = 1.0 + 5.0 * smooth(20.0, 220.0, d);
        // The outer grid is too coarse for sharp crests far out: they would alias.
        let dunes = 0.3 + (ridge.powi(3) * 0.9 + swell * 0.8) * grow + Self::crest(p) * 0.3 * (1.0 - smooth(4.0, 22.0, d));
        let t = smooth(0.0, 14.0, d);
        near * (1.0 - t) + dunes * t + self.butte(p).0
    }

    /// Positive inside a cliff: roughly the distance to the nearest open tile,
    /// negative outside. Used to cut mesa outlines.
    pub fn cliff_depth(&self, p: Vec2) -> f32 {
        let cell = p.floor().as_ivec2();
        let is_cliff = |x: i32, y: i32| {
            x >= 0 && y >= 0 && x < self.map.width && y < self.map.height && self.tile(x, y) == Ground::Cliff
        };
        let here = is_cliff(cell.x, cell.y);
        let mut nearest: f32 = 1.0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (x, y) = (cell.x + dx, cell.y + dy);
                if is_cliff(x, y) != here {
                    let corner = Vec2::new(x as f32, y as f32);
                    nearest = nearest.min(p.distance(p.clamp(corner, corner + 1.0)));
                }
            }
        }
        if here { nearest } else { -nearest }
    }

    /// Signed field whose zero line is the foot of the cliff wall. It never
    /// reaches outside cliff tiles, so units cannot clip into rock.
    pub fn mesa(&self, p: Vec2) -> f32 {
        let around = [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y];
        let soft = around.iter().map(|&o| self.cliff_depth(p + o * 0.22)).sum::<f32>();
        let depth = (soft + self.cliff_depth(p) * 2.0) / 6.0;
        let inset = 0.04 + 0.22 * smooth(0.25, 0.8, noise::fbm(p * 1.7, 3, 0));
        depth.min(self.cliff_depth(p)) - inset
    }

    pub fn mesa_top(&self, p: Vec2) -> f32 {
        // Level tops: the dip of the simulated elevation at the edges stays inside the wall.
        let base = (self.map.elevation(V2::new(p.x, p.y)) + 0.75).max(MESA_TOP);
        let n = noise::fbm(p * 0.55 + 11.0, 3, 0);
        // Stepped layers rather than rounded hills.
        let terraces = smooth(0.45, 0.51, n) * 0.18 + smooth(0.59, 0.65, n) * 0.2;
        base + terraces + (noise::fbm(p * 2.3, 2, 0) - 0.5) * 0.06
    }

    pub fn point(&self, p: Vec2) -> Vec3 {
        Vec3::new(p.x, self.height(p), p.y)
    }
}

pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
