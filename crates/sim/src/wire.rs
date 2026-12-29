//! Player commands as bytes, for the way to another machine.
//!
//! Whoever is at the other end is not trusted: whatever arrives, decoding ends in a
//! list of well-formed commands or in `None`. Whether a command is legal is for the
//! world to decide, as always.

use crate::api::*;

/// More than any player can own, less than would hurt.
pub const MAX_UNITS: usize = 1024;
pub const MAX_COMMANDS: usize = 64;
/// Nobody points further than this from the origin, in tiles.
const FAR: f32 = 10_000.0;

const UNITS: [UnitKind; 4] = [
    UnitKind::Gleaner,
    UnitKind::Jackal,
    UnitKind::Mastiff,
    UnitKind::Heron,
];
const STRUCTURES: [StructureKind; 7] = [
    StructureKind::Anchor,
    StructureKind::Vane,
    StructureKind::Kiln,
    StructureKind::Foundry,
    StructureKind::Spire,
    StructureKind::Lance,
    StructureKind::Crucible,
];

/// Appends a number, seven bits to a byte: small ones take one.
pub fn put(out: &mut Vec<u8>, mut v: u64) {
    while v > 0x7F {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

/// Reads back what `put` wrote, giving up at the first thing that is wrong.
#[derive(Clone, Debug)]
pub struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn rest(&self) -> &'a [u8] {
        self.0
    }

    pub fn byte(&mut self) -> Option<u8> {
        let (&first, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(first)
    }

    pub fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    pub fn number(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            let part = u64::from(b & 0x7F);
            // The tenth byte has room for a single bit.
            if shift == 63 && part > 1 {
                return None;
            }
            v |= part << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }

    /// A number no greater than `limit`.
    pub fn at_most(&mut self, limit: usize) -> Option<usize> {
        let v = usize::try_from(self.number()?).ok()?;
        (v <= limit).then_some(v)
    }
}

/// Signed numbers with the small ones of either sign first.
fn fold(v: i64) -> u64 {
    (v << 1 ^ v >> 63) as u64
}

fn unfold(v: u64) -> i64 {
    (v >> 1) as i64 ^ -((v & 1) as i64)
}

fn put_point(out: &mut Vec<u8>, p: V2) {
    out.extend(p.x.to_le_bytes());
    out.extend(p.y.to_le_bytes());
}

fn point(from: &mut Reader) -> Option<V2> {
    let mut coordinate = || {
        let v = f32::from_le_bytes(from.bytes(4)?.try_into().ok()?);
        // Also refuses anything that is not a number.
        (v.abs() <= FAR).then_some(v)
    };
    Some(V2::new(coordinate()?, coordinate()?))
}

fn put_tile(out: &mut Vec<u8>, t: Tile) {
    put(out, fold(t.x.into()));
    put(out, fold(t.y.into()));
}

fn tile(from: &mut Reader) -> Option<Tile> {
    let mut coordinate = || {
        let v = unfold(from.number()?);
        (v.unsigned_abs() <= FAR as u64).then_some(v as i32)
    };
    Some(Tile::new(coordinate()?, coordinate()?))
}

fn id(from: &mut Reader) -> Option<EntityId> {
    Some(EntityId(u32::try_from(from.number()?).ok()?))
}

/// Ids as steps from one to the next: a squad was often built in a row.
fn put_units(out: &mut Vec<u8>, units: &[EntityId]) {
    put(out, units.len() as u64);
    let mut last = 0;
    for u in units {
        put(out, fold(i64::from(u.0) - last));
        last = u.0.into();
    }
}

fn units(from: &mut Reader) -> Option<Vec<EntityId>> {
    let count = from.at_most(MAX_UNITS)?;
    let mut last = 0i64;
    let mut out = Vec::new();
    for _ in 0..count {
        last = last.checked_add(unfold(from.number()?))?;
        out.push(EntityId(u32::try_from(last).ok()?));
    }
    Some(out)
}

fn put_structure(out: &mut Vec<u8>, kind: StructureKind) {
    out.push(STRUCTURES.iter().position(|&s| s == kind).unwrap_or(0) as u8);
}

fn structure(from: &mut Reader) -> Option<StructureKind> {
    STRUCTURES.get(usize::from(from.byte()?)).copied()
}

/// Units follow the structures in the same numbering.
fn put_kind(out: &mut Vec<u8>, kind: Kind) {
    match kind {
        Kind::Structure(s) => put_structure(out, s),
        Kind::Unit(u) => {
            let n = UNITS.iter().position(|&k| k == u).unwrap_or(0);
            out.push((STRUCTURES.len() + n) as u8);
        }
    }
}

fn kind(from: &mut Reader) -> Option<Kind> {
    let n = usize::from(from.byte()?);
    let unit = || UNITS.get(n - STRUCTURES.len()).map(|&u| Kind::Unit(u));
    STRUCTURES
        .get(n)
        .map_or_else(unit, |&s| Some(Kind::Structure(s)))
}

pub fn encode(commands: &[Command]) -> Vec<u8> {
    let mut out = Vec::new();
    for command in commands {
        match command {
            Command::Move { units, to } => {
                out.push(0);
                put_units(&mut out, units);
                put_point(&mut out, *to);
            }
            Command::AttackMove { units, to } => {
                out.push(1);
                put_units(&mut out, units);
                put_point(&mut out, *to);
            }
            Command::Attack { units, target } => {
                out.push(2);
                put_units(&mut out, units);
                put(&mut out, target.0.into());
            }
            Command::Harvest { units, at } => {
                out.push(3);
                put_units(&mut out, units);
                put_tile(&mut out, *at);
            }
            Command::Stop { units } => {
                out.push(4);
                put_units(&mut out, units);
            }
            Command::Build(kind) => {
                out.push(5);
                put_kind(&mut out, *kind);
            }
            Command::CancelBuild(kind) => {
                out.push(6);
                put_kind(&mut out, *kind);
            }
            Command::Place { kind, at } => {
                out.push(7);
                put_structure(&mut out, *kind);
                put_tile(&mut out, *at);
            }
            Command::SetRally { structure, to } => {
                out.push(8);
                put(&mut out, structure.0.into());
                put_point(&mut out, *to);
            }
            Command::Sell(id) => {
                out.push(9);
                put(&mut out, id.0.into());
            }
            Command::Kindle { crucible, at } => {
                out.push(10);
                put(&mut out, crucible.0.into());
                put_point(&mut out, *at);
            }
        }
    }
    out
}

/// `None` unless the bytes are, to the last one, commands somebody could have meant.
pub fn decode(bytes: &[u8]) -> Option<Vec<Command>> {
    let from = &mut Reader::new(bytes);
    let mut out = Vec::new();
    while !from.is_empty() {
        if out.len() == MAX_COMMANDS {
            return None;
        }
        out.push(command(from)?);
    }
    Some(out)
}

fn command(from: &mut Reader) -> Option<Command> {
    Some(match from.byte()? {
        0 => Command::Move {
            units: units(from)?,
            to: point(from)?,
        },
        1 => Command::AttackMove {
            units: units(from)?,
            to: point(from)?,
        },
        2 => Command::Attack {
            units: units(from)?,
            target: id(from)?,
        },
        3 => Command::Harvest {
            units: units(from)?,
            at: tile(from)?,
        },
        4 => Command::Stop {
            units: units(from)?,
        },
        5 => Command::Build(kind(from)?),
        6 => Command::CancelBuild(kind(from)?),
        7 => Command::Place {
            kind: structure(from)?,
            at: tile(from)?,
        },
        8 => Command::SetRally {
            structure: id(from)?,
            to: point(from)?,
        },
        9 => Command::Sell(id(from)?),
        10 => Command::Kindle {
            crucible: id(from)?,
            at: point(from)?,
        },
        _ => return None,
    })
}
