//! Terrain grid and seeded map generation.

use crate::api::{Cell, Ground, Tile, V2};
use crate::exact;

#[derive(Clone, Debug)]
pub struct Map {
    pub width: i32,
    pub height: i32,
    cells: Vec<Cell>,
}

/// The two fields nearest the first base, in map fractions.
pub(crate) const HOME_FIELDS: [(f32, f32); 2] = [(0.31, 0.19), (0.14, 0.45)];

/// Guaranteed glass fields as (centre in map fractions, radius, glass at the centre).
/// Each is mirrored through the map centre for the other side.
const FIELDS: [(f32, f32, f32, u16); 4] = [
    (HOME_FIELDS[0].0, HOME_FIELDS[0].1, 3.5, 300), // home
    (HOME_FIELDS[1].0, HOME_FIELDS[1].1, 3.5, 400), // expansion
    (0.47, 0.46, 4.5, 900),                         // contested centre
    (0.72, 0.22, 4.0, 700),                         // contested flank
];

/// Plateaus with room for a second base, in map fractions, each beside a glass field and
/// mirrored for the other side: one on the own flank, one in the corner both can reach.
pub(crate) const OUTPOSTS: [(f32, f32); 2] = [(0.15, 0.60), (0.83, 0.17)];
/// Radius of such a plateau in tiles, before its edge is roughened.
const OUTPOST_RADIUS: f32 = 8.0;

/// Height of the band over which the two halves of the map are blended.
const SEAM_BAND: f32 = 24.0;

impl Map {
    pub(crate) fn cells(&self) -> &[Cell] {
        &self.cells
    }

    pub fn get(&self, t: Tile) -> Option<&Cell> {
        self.index(t).map(|i| &self.cells[i])
    }

    pub fn get_mut(&mut self, t: Tile) -> Option<&mut Cell> {
        self.index(t).map(|i| &mut self.cells[i])
    }

    pub fn index(&self, t: Tile) -> Option<usize> {
        let inside = t.x >= 0 && t.y >= 0 && t.x < self.width && t.y < self.height;
        inside.then(|| (t.y * self.width + t.x) as usize)
    }

    /// Smooth ground height at any point, clamped at the map edge.
    pub fn elevation(&self, p: V2) -> f32 {
        let (fx, fy) = (p.x - 0.5, p.y - 0.5);
        let (x0, y0) = (fx.floor(), fy.floor());
        let at = |x: f32, y: f32| {
            let t = Tile::new(
                (x as i32).clamp(0, self.width - 1),
                (y as i32).clamp(0, self.height - 1),
            );
            self.get(t).map_or(0.0, |c| c.elevation)
        };
        let (tx, ty) = (fx - x0, fy - y0);
        let top = at(x0, y0) * (1.0 - tx) + at(x0 + 1.0, y0) * tx;
        let bottom = at(x0, y0 + 1.0) * (1.0 - tx) + at(x0 + 1.0, y0 + 1.0) * tx;
        top * (1.0 - ty) + bottom * ty
    }

    /// Player bases sit on plateaus in opposite corners.
    pub fn base_sites(&self) -> [V2; 2] {
        let (w, h) = (self.width as f32, self.height as f32);
        [V2::new(w * 0.17, h * 0.17), V2::new(w * 0.83, h * 0.83)]
    }

    /// Centres of the plateaus for second bases, on both halves of the map.
    pub fn outposts(&self) -> [V2; 4] {
        let (w, h) = (self.width as f32, self.height as f32);
        let [a, b] = OUTPOSTS.map(|(x, y)| V2::new(x * w, y * h));
        [a, b, V2::new(w - a.x, h - a.y), V2::new(w - b.x, h - b.y)]
    }

    /// The map is point-symmetric, so neither side has an advantage.
    pub fn generate(seed: u64, width: i32, height: i32) -> Self {
        let mut map = Self {
            width,
            height,
            cells: Vec::with_capacity((width * height) as usize),
        };
        let bases = map.base_sites();
        let outposts = map.outposts();
        let total = (width * height) as usize;
        for i in 0..total.div_ceil(2) {
            let p = Tile::new(i as i32 % width, i as i32 / width).center();
            let nearest =
                |sites: &[V2]| sites.iter().map(|b| b.distance(p)).fold(f32::MAX, f32::min);
            let near_base = nearest(&bases);
            let near_outpost = nearest(&outposts);
            let other = V2::new(width as f32 - p.x, height as f32 - p.y);
            // Noise that meets its own mirror image smoothly along the middle row.
            let joined = |f: &dyn Fn(V2) -> f32| {
                let t = (0.5 - (p.y - height as f32 * 0.5) / SEAM_BAND).clamp(0.0, 1.0);
                let w = t * t * (3.0 - 2.0 * t);
                // Rescaled so blending does not flatten the contrast.
                0.5 + ((f(p) - 0.5) * w + (f(other) - 0.5) * (1.0 - w)) / exact::hypot(w, 1.0 - w)
            };
            let outcrop = joined(&|q| fbm(seed, q * 0.07));
            let dune = joined(&|q| fbm(seed ^ 0x9E37, V2::new(q.x * 0.05, q.y * 0.12)));
            let rough = (joined(&|q| fbm(seed ^ 0x51ED, q * 0.2)) - 0.5) * 5.0;
            let ground = if near_base + rough < 10.0 || near_outpost + rough < OUTPOST_RADIUS {
                Ground::Rock
            } else if near_base > 15.0 && near_outpost > 13.0 && outcrop > 0.72 {
                Ground::Cliff
            } else if near_base > 13.0 && outcrop > 0.63 {
                Ground::Rock
            } else if dune > 0.58 {
                Ground::Dune
            } else {
                Ground::Sand
            };
            let elevation = match ground {
                Ground::Rock => 0.9,
                Ground::Cliff => 2.6 + outcrop,
                Ground::Dune | Ground::Sand => dune * 1.4,
            };
            let vein = joined(&|q| fbm(seed ^ 0xB5297A4D, q * 0.11));
            let open = matches!(ground, Ground::Sand | Ground::Dune);
            // Wild veins only well away from the bases.
            let wild = open && near_base > 30.0 && vein > 0.70;
            let glass = if wild {
                ((vein - 0.70) * 2000.0) as u16 + 60
            } else {
                0
            };
            map.cells.push(Cell {
                ground,
                elevation,
                glass,
            });
        }
        for i in map.cells.len()..total {
            map.cells.push(map.cells[total - 1 - i]);
        }
        map.lay_fields(seed);
        map.join_bases();
        map
    }

    fn mirror(&self, t: Tile) -> Tile {
        Tile::new(self.width - 1 - t.x, self.height - 1 - t.y)
    }

    fn set_both(&mut self, t: Tile, change: impl Fn(&mut Cell)) {
        let other = self.mirror(t);
        for tile in [Some(t), (other != t).then_some(other)]
            .into_iter()
            .flatten()
        {
            if let Some(cell) = self.get_mut(tile) {
                change(cell);
            }
        }
    }

    fn lay_fields(&mut self, seed: u64) {
        for (n, (fx, fy, radius, rich)) in FIELDS.into_iter().enumerate() {
            let jitter = |k: u64| (hash(seed ^ k, n as i32, 0) - 0.5) * 4.0;
            let c = V2::new(
                fx * self.width as f32 + jitter(11),
                fy * self.height as f32 + jitter(23),
            );
            let r = radius.ceil() as i32;
            let mid = Tile::containing(c);
            for (dx, dy) in (-r..=r).flat_map(|x| (-r..=r).map(move |y| (x, y))) {
                let t = Tile::new(mid.x + dx, mid.y + dy);
                let fall = 1.0 - t.center().distance(c) / (radius + 0.5);
                if fall <= 0.0 {
                    continue;
                }
                let glass = (rich as f32 * (0.35 + 0.65 * fall)) as u16;
                self.set_both(t, |cell| {
                    if matches!(cell.ground, Ground::Cliff | Ground::Rock) {
                        cell.ground = Ground::Sand;
                        cell.elevation = 0.5;
                    }
                    cell.glass = cell.glass.max(glass);
                });
            }
        }
    }

    fn bases_joined(&self) -> bool {
        let [a, b] = self
            .base_sites()
            .map(|p| Tile::containing(p + V2::new(3.0, 0.0)));
        let mut seen = vec![false; self.cells.len()];
        let mut stack = vec![a];
        while let Some(t) = stack.pop() {
            if t == b {
                return true;
            }
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let n = Tile::new(t.x + dx, t.y + dy);
                if let Some(i) = self.index(n)
                    && !seen[i]
                    && self.cells[i].ground != Ground::Cliff
                {
                    seen[i] = true;
                    stack.push(n);
                }
            }
        }
        false
    }

    /// Cuts a pass through the middle if cliffs happen to wall the bases apart.
    fn join_bases(&mut self) {
        if self.bases_joined() {
            return;
        }
        let [a, b] = self.base_sites();
        for step in 0..=200 {
            let p = a + (b - a) * (step as f32 / 200.0);
            for (dx, dy) in (-1..=1).flat_map(|x| (-1..=1).map(move |y| (x, y))) {
                let t = Tile::containing(p);
                self.set_both(Tile::new(t.x + dx, t.y + dy), |cell| {
                    if cell.ground == Ground::Cliff {
                        cell.ground = Ground::Sand;
                        cell.elevation = 0.5;
                    }
                });
            }
        }
    }
}

fn hash(seed: u64, x: i32, y: i32) -> f32 {
    let mut h = seed ^ (x as u32 as u64) << 32 ^ y as u32 as u64;
    h = (h ^ h >> 30).wrapping_mul(0xBF58476D1CE4E5B9);
    h = (h ^ h >> 27).wrapping_mul(0x94D049BB133111EB);
    ((h ^ h >> 31) >> 40) as f32 / (1u64 << 24) as f32
}

fn noise(seed: u64, p: V2) -> f32 {
    let (x, y) = (p.x.floor(), p.y.floor());
    let ease = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty) = (ease(p.x - x), ease(p.y - y));
    let (x, y) = (x as i32, y as i32);
    let top = hash(seed, x, y) * (1.0 - tx) + hash(seed, x + 1, y) * tx;
    let bottom = hash(seed, x, y + 1) * (1.0 - tx) + hash(seed, x + 1, y + 1) * tx;
    top * (1.0 - ty) + bottom * ty
}

/// Fractal noise in 0..1.
pub fn fbm(seed: u64, p: V2) -> f32 {
    let (mut sum, mut amp, mut q) = (0.0, 0.5, p);
    for octave in 0..4 {
        sum += noise(seed.wrapping_add(octave * 7919), q) * amp;
        amp *= 0.5;
        q = q * 2.03;
    }
    sum / 0.9375
}
