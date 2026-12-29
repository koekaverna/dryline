//! What each player has seen and can see.

use crate::api::{Tile, V2, Visibility};
use crate::digest::{Digest, Mixer};
use crate::storm::MURK;

#[derive(Clone, Debug)]
pub struct Fog {
    width: i32,
    height: i32,
    seen: Vec<Visibility>,
}

impl Digest for Fog {
    fn feed(&self, to: &mut Mixer) {
        for tiles in self.seen.chunks(32) {
            to.add(tiles.iter().fold(0, |sum, &v| sum << 2 | v as u64));
        }
    }
}

impl Fog {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            seen: vec![Visibility::Hidden; (width * height) as usize],
        }
    }

    pub fn get(&self, t: Tile) -> Visibility {
        let inside = t.x >= 0 && t.y >= 0 && t.x < self.width && t.y < self.height;
        if inside {
            self.seen[(t.y * self.width + t.x) as usize]
        } else {
            Visibility::Hidden
        }
    }

    pub fn dim(&mut self) {
        for v in &mut self.seen {
            if *v == Visibility::Visible {
                *v = Visibility::Explored;
            }
        }
    }

    /// Sight is halved for a viewer inside the `storm` disc and when peering into it.
    pub fn reveal(&mut self, centre: V2, mut radius: f32, mut storm: Option<(V2, f32)>) {
        if storm.is_some_and(|(c, r)| centre.distance(c) < r) {
            radius *= MURK;
            storm = None;
        }
        let y0 = ((centre.y - radius).floor() as i32).max(0);
        let y1 = ((centre.y + radius).floor() as i32).min(self.height - 1);
        for y in y0..=y1 {
            let dy = y as f32 + 0.5 - centre.y;
            let half = radius * radius - dy * dy;
            if half < 0.0 {
                continue;
            }
            let half = half.sqrt();
            let x0 = ((centre.x - half - 0.5).ceil() as i32).max(0);
            let x1 = ((centre.x + half - 0.5).floor() as i32).min(self.width - 1);
            for x in x0..=x1 {
                let p = V2::new(x as f32 + 0.5, y as f32 + 0.5);
                if storm
                    .is_some_and(|(c, r)| p.distance(c) < r && p.distance(centre) > radius * MURK)
                {
                    continue;
                }
                self.seen[(y * self.width + x) as usize] = Visibility::Visible;
            }
        }
    }
}
