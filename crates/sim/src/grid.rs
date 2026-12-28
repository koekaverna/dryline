//! Spatial buckets over units for neighbour queries.

use crate::api::V2;

const SIZE: f32 = 4.0;

#[derive(Clone, Debug, Default)]
pub struct Grid {
    width: i32,
    height: i32,
    buckets: Vec<Vec<u32>>,
}

impl Grid {
    pub fn rebuild(&mut self, width: i32, height: i32, points: impl Iterator<Item = (usize, V2)>) {
        self.width = (width as f32 / SIZE).ceil() as i32;
        self.height = (height as f32 / SIZE).ceil() as i32;
        self.buckets.iter_mut().for_each(Vec::clear);
        self.buckets
            .resize((self.width * self.height) as usize, Vec::new());
        for (i, p) in points {
            let (x, y) = self.cell(p);
            self.buckets[(y * self.width + x) as usize].push(i as u32);
        }
    }

    fn cell(&self, p: V2) -> (i32, i32) {
        (
            ((p.x / SIZE) as i32).clamp(0, self.width - 1),
            ((p.y / SIZE) as i32).clamp(0, self.height - 1),
        )
    }

    /// Indices of everything that may be within `r` of `p`.
    pub fn near(&self, p: V2, r: f32) -> impl Iterator<Item = usize> + '_ {
        let (x0, y0) = self.cell(p - V2::new(r, r));
        let (x1, y1) = self.cell(p + V2::new(r, r));
        (y0..=y1)
            .flat_map(move |y| (x0..=x1).map(move |x| (y * self.width + x) as usize))
            .flat_map(|c| self.buckets[c].iter().map(|&i| i as usize))
    }
}
