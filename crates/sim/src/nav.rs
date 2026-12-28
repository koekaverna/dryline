//! Passability, connected regions and shared flow fields.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use crate::api::{Ground, Tile, V2};
use crate::map::Map;

const UNREACHED: u32 = u32::MAX;
const CACHE: usize = 96;
const NEIGHBOURS: [(i32, i32); 8] = [
    (1, 0),
    (-1, 0),
    (0, 1),
    (0, -1),
    (1, 1),
    (-1, 1),
    (1, -1),
    (-1, -1),
];

/// Speed multiplier of a ground type.
pub fn ground_speed(g: Ground) -> f32 {
    match g {
        Ground::Rock => 1.15,
        Ground::Sand | Ground::Cliff => 1.0,
        Ground::Dune => 0.65,
    }
}

#[derive(Clone, Debug)]
struct Field {
    dist: Vec<u32>,
    /// The unexpanded front: fields only grow as far as someone has asked.
    front: BinaryHeap<Reverse<(u32, usize)>>,
    used: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Nav {
    width: i32,
    height: i32,
    blocked: Vec<bool>,
    region: Vec<u32>,
    cost: Vec<u32>,
    fields: BTreeMap<usize, Field>,
    clock: u64,
}

impl Nav {
    /// `footprints` are (top-left, size) of every structure.
    pub fn rebuild(&mut self, map: &Map, footprints: impl Iterator<Item = (Tile, (i32, i32))>) {
        self.width = map.width;
        self.height = map.height;
        let tiles = (0..map.height).flat_map(|y| (0..map.width).map(move |x| Tile::new(x, y)));
        let grounds: Vec<Ground> = tiles
            .map(|t| map.get(t).map_or(Ground::Cliff, |c| c.ground))
            .collect();
        self.blocked = grounds.iter().map(|&g| g == Ground::Cliff).collect();
        self.cost = grounds
            .iter()
            .map(|&g| (10.0 / ground_speed(g)).round() as u32)
            .collect();
        for (at, (w, h)) in footprints {
            for t in (0..h).flat_map(|y| (0..w).map(move |x| Tile::new(at.x + x, at.y + y))) {
                if let Some(i) = map.index(t) {
                    self.blocked[i] = true;
                }
            }
        }
        self.label_regions();
        self.fields.clear();
    }

    fn index(&self, t: Tile) -> Option<usize> {
        let inside = t.x >= 0 && t.y >= 0 && t.x < self.width && t.y < self.height;
        inside.then(|| (t.y * self.width + t.x) as usize)
    }

    fn tile(&self, i: usize) -> Tile {
        Tile::new(i as i32 % self.width, i as i32 / self.width)
    }

    pub fn open(&self, t: Tile) -> bool {
        self.index(t).is_some_and(|i| !self.blocked[i])
    }

    /// Without corner cutting, 8-way connectivity equals 4-way connectivity.
    fn label_regions(&mut self) {
        self.region = vec![0; self.blocked.len()];
        let mut next = 0;
        let mut stack = Vec::new();
        for start in 0..self.blocked.len() {
            if self.blocked[start] || self.region[start] != 0 {
                continue;
            }
            next += 1;
            self.region[start] = next;
            stack.push(start);
            while let Some(i) = stack.pop() {
                let t = self.tile(i);
                for (dx, dy) in &NEIGHBOURS[..4] {
                    if let Some(n) = self.index(Tile::new(t.x + dx, t.y + dy))
                        && !self.blocked[n]
                        && self.region[n] == 0
                    {
                        self.region[n] = next;
                        stack.push(n);
                    }
                }
            }
        }
    }

    pub fn connected(&self, a: Tile, b: Tile) -> bool {
        match (self.index(a), self.index(b)) {
            (Some(a), Some(b)) => self.region[a] != 0 && self.region[a] == self.region[b],
            _ => false,
        }
    }

    /// Closest tile to `to` satisfying `good`, searching outwards ring by ring.
    pub fn nearest(&self, to: Tile, good: impl Fn(Tile) -> bool) -> Option<Tile> {
        let mut best: Option<(i32, Tile)> = None;
        for r in 0..self.width.max(self.height) {
            if best.is_some_and(|(d, _)| r * r > d) {
                break;
            }
            for y in -r..=r {
                let step = if y.abs() == r { 1 } else { 2 * r.max(1) };
                for x in (-r..=r).step_by(step as usize) {
                    let t = Tile::new(to.x + x, to.y + y);
                    let d = x * x + y * y;
                    if best.is_none_or(|(b, _)| d < b) && good(t) {
                        best = Some((d, t));
                    }
                }
            }
        }
        best.map(|(_, t)| t)
    }

    /// `to` itself if `from` can walk there, otherwise the nearest point it can reach.
    pub fn reachable(&self, from: V2, to: V2) -> V2 {
        let here = Tile::containing(from);
        let Some(here) = (if self.open(here) {
            Some(here)
        } else {
            self.nearest(here, |t| self.open(t))
        }) else {
            return from;
        };
        let goal = Tile::containing(to);
        if self.connected(here, goal) {
            to
        } else {
            self.nearest(goal, |t| self.connected(here, t))
                .map_or(from, Tile::center)
        }
    }

    /// Whether a body of radius `r` can drive straight from `a` to `b`.
    pub fn clear(&self, a: V2, b: V2, r: f32) -> bool {
        let d = b - a;
        let len = d.length();
        if len < 1e-4 {
            return self.open(Tile::containing(b));
        }
        let side = V2::new(-d.y, d.x) * (r / len);
        let steps = (len / 0.3).ceil() as i32;
        (0..=steps).all(|i| {
            let p = a + d * (i as f32 / steps as f32);
            [p, p + side, p - side]
                .iter()
                .all(|&q| self.open(Tile::containing(q)))
        })
    }

    fn step_allowed(&self, t: Tile, dx: i32, dy: i32) -> Option<usize> {
        let n = self.index(Tile::new(t.x + dx, t.y + dy))?;
        let diagonal = dx != 0 && dy != 0;
        let free = !self.blocked[n]
            && (!diagonal
                || (self.open(Tile::new(t.x + dx, t.y)) && self.open(Tile::new(t.x, t.y + dy))));
        free.then_some(n)
    }

    /// Dijkstra outwards from the goal until the distance of `want` is settled.
    fn expand(&self, field: &mut Field, want: usize) {
        while let Some(&Reverse((d, i))) = field.front.peek() {
            if d >= field.dist[want] {
                break;
            }
            field.front.pop();
            if d > field.dist[i] {
                continue;
            }
            let t = self.tile(i);
            for (dx, dy) in NEIGHBOURS {
                let Some(n) = self.step_allowed(t, dx, dy) else {
                    continue;
                };
                let base = (self.cost[i] + self.cost[n]) / 2;
                let next = d + if dx != 0 && dy != 0 {
                    base * 14 / 10
                } else {
                    base
                };
                if next < field.dist[n] {
                    field.dist[n] = next;
                    field.front.push(Reverse((next, n)));
                }
            }
        }
    }

    /// Takes the field towards `goal` out of the cache, settled at least up to `from`.
    fn take_field(&mut self, goal: usize, from: usize) -> Field {
        self.clock += 1;
        let mut field = self.fields.remove(&goal).unwrap_or_else(|| {
            if self.fields.len() >= CACHE
                && let Some(&old) = self
                    .fields
                    .iter()
                    .min_by_key(|(_, f)| f.used)
                    .map(|(k, _)| k)
            {
                self.fields.remove(&old);
            }
            let mut dist = vec![UNREACHED; self.blocked.len()];
            dist[goal] = 0;
            Field {
                dist,
                front: BinaryHeap::from([Reverse((0, goal))]),
                used: 0,
            }
        });
        field.used = self.clock;
        self.expand(&mut field, from);
        field
    }

    /// The point to steer at next on the way from `pos` to a reachable `goal`.
    /// Far away, units follow the field of `via`, so a whole group shares one.
    pub fn waypoint(&mut self, pos: V2, goal: V2, via: V2, r: f32) -> V2 {
        let dist = pos.distance(goal);
        if dist < 8.0 && self.clear(pos, goal, r) {
            return goal;
        }
        let shared = dist > 8.0 && self.connected(Tile::containing(pos), Tile::containing(via));
        let target = if shared { via } else { goal };
        let Some(target_i) = self.index(Tile::containing(target)) else {
            return goal;
        };
        let here = Tile::containing(pos);
        let Some(here_i) = self.index(here).filter(|&i| !self.blocked[i]) else {
            return self
                .nearest(here, |t| self.open(t))
                .map_or(goal, Tile::center);
        };
        let field = self.take_field(target_i, here_i);
        let mut at = here;
        let mut aim = None;
        // Look a few tiles down the slope and take the furthest one in plain sight.
        for _ in 0..6 {
            let from = self.index(at).map_or(UNREACHED, |i| field.dist[i]);
            let next = NEIGHBOURS
                .iter()
                .filter_map(|&(dx, dy)| self.step_allowed(at, dx, dy))
                .filter(|&n| field.dist[n] < from)
                .min_by_key(|&n| field.dist[n]);
            let Some(next) = next else { break };
            at = self.tile(next);
            if aim.is_none() || self.clear(pos, at.center(), r) {
                aim = Some(at.center());
            }
            if next == target_i {
                if self.clear(pos, target, r) {
                    aim = Some(target);
                }
                break;
            }
        }
        self.fields.insert(target_i, field);
        aim.unwrap_or(goal)
    }
}
