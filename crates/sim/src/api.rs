//! Shared contract between the simulation and every presentation crate.

use std::ops::{Add, Mul, Sub};

use crate::exact;

pub const TICK_HZ: u32 = 20;
pub const TICK_SECONDS: f32 = 1.0 / TICK_HZ as f32;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V2 {
    pub x: f32,
    pub y: f32,
}

impl V2 {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }

    pub fn length(self) -> f32 {
        exact::hypot(self.x, self.y)
    }
    pub fn distance(self, other: Self) -> f32 {
        (self - other).length()
    }
    pub fn angle(self) -> f32 {
        exact::atan2(self.y, self.x)
    }
}

impl Add for V2 {
    type Output = Self;
    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y)
    }
}
impl Sub for V2 {
    type Output = Self;
    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for V2 {
    type Output = Self;
    fn mul(self, k: f32) -> Self {
        Self::new(self.x * k, self.y * k)
    }
}

/// Integer tile coordinate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tile {
    pub x: i32,
    pub y: i32,
}

impl Tile {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
    pub fn center(self) -> V2 {
        V2::new(self.x as f32 + 0.5, self.y as f32 + 0.5)
    }
    pub fn containing(p: V2) -> Self {
        Self::new(p.x.floor() as i32, p.y.floor() as i32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EntityId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PlayerId(pub u8);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Faction {
    Meridian,
    Cinder,
    Windward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ground {
    /// Open sand: normal speed.
    Sand,
    /// Deep dune: slow.
    Dune,
    /// Bedrock: fast, the only ground that carries structures.
    Rock,
    /// Impassable.
    Cliff,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub ground: Ground,
    pub elevation: f32,
    /// Fulgurite left in this tile.
    pub glass: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnitKind {
    Gleaner,
    Jackal,
    Mastiff,
    Heron,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StructureKind {
    Anchor,
    Vane,
    Kiln,
    Foundry,
    Spire,
    Lance,
    /// Charges and launches the Small Sun.
    Crucible,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Unit(UnitKind),
    Structure(StructureKind),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weapon {
    pub damage: f32,
    pub range: f32,
    pub min_range: f32,
    pub reload_ticks: u32,
    /// Splash radius in tiles, 0 for a direct hit.
    pub splash: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    pub name: &'static str,
    pub cost: u32,
    pub build_ticks: u32,
    pub hp: f32,
    pub sight: f32,
    /// Tiles per second on sand. 0 for structures.
    pub speed: f32,
    /// Collision radius for units.
    pub radius: f32,
    /// Footprint in tiles for structures, (1, 1) for units.
    pub footprint: (i32, i32),
    /// Positive produces power, negative consumes it.
    pub power: i32,
    pub weapon: Option<Weapon>,
    pub requires: &'static [StructureKind],
}

/// What an entity is visibly doing. Drives animation and sound.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Activity {
    #[default]
    Idle,
    Moving,
    Attacking(EntityId),
    Harvesting,
    Unloading,
    /// Structure rising out of the ground, 0.0 to 1.0.
    Constructing(f32),
}

#[derive(Clone, Debug)]
pub struct Entity {
    pub id: EntityId,
    pub owner: PlayerId,
    pub kind: Kind,
    /// Centre of the unit or of the footprint.
    pub pos: V2,
    /// Position on the previous tick, for render interpolation.
    pub prev_pos: V2,
    pub facing: f32,
    pub prev_facing: f32,
    /// World-space aim direction of the turret or weapon.
    pub aim: f32,
    pub hp: f32,
    pub activity: Activity,
    /// Glass carried by a Gleaner.
    pub cargo: u32,
    pub rally: Option<V2>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Production {
    pub kind: Kind,
    pub done_ticks: u32,
    pub total_ticks: u32,
    /// Finished structure waiting for `Command::Place`.
    pub ready: bool,
}

#[derive(Clone, Debug)]
pub struct Player {
    pub id: PlayerId,
    pub faction: Faction,
    pub is_ai: bool,
    pub credits: u32,
    pub power_made: i32,
    pub power_used: i32,
    /// One structure at a time, one queue of units.
    pub structure_job: Option<Production>,
    pub unit_queue: Vec<Production>,
    pub defeated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    Hidden,
    Explored,
    Visible,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Storm {
    pub center: V2,
    pub velocity: V2,
    pub radius: f32,
    /// 0.0 calm to 1.0 full strength, for fading in and out.
    pub intensity: f32,
}

/// A Small Sun on its way down. Everyone sees it and where it will land.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmallSun {
    pub owner: PlayerId,
    /// Crucible it was launched from.
    pub from: V2,
    /// Where it will land. A live storm moves this.
    pub at: V2,
    /// `at` on the previous tick, for render interpolation.
    pub prev_at: V2,
    /// 0.0 at launch to 1.0 at the burst.
    pub fall: f32,
}

/// Scar of a burst. Stays for the rest of the match.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crater {
    pub at: V2,
    pub radius: f32,
    /// 1.0 fresh and burning to 0.0 cold, when it turns to glass.
    pub heat: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Move {
        units: Vec<EntityId>,
        to: V2,
    },
    AttackMove {
        units: Vec<EntityId>,
        to: V2,
    },
    Attack {
        units: Vec<EntityId>,
        target: EntityId,
    },
    Harvest {
        units: Vec<EntityId>,
        at: Tile,
    },
    Stop {
        units: Vec<EntityId>,
    },
    Build(Kind),
    CancelBuild(Kind),
    /// Top-left tile of the footprint.
    Place {
        kind: StructureKind,
        at: Tile,
    },
    SetRally {
        structure: EntityId,
        to: V2,
    },
    Sell(EntityId),
    /// Launches a charged Small Sun.
    Kindle {
        crucible: EntityId,
        at: V2,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceError {
    OutOfBounds,
    NeedsRock,
    Occupied,
    TooFarFromBase,
    /// An Anchor away from the base needs a machine of its owner in sight of the site.
    NotScouted,
    NothingReady,
}

/// How well the computer plays. It never changes the rules it plays by.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Difficulty {
    Easy,
    #[default]
    Normal,
    Hard,
}

/// What a match allows, the same for both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rules {
    pub difficulty: Difficulty,
    pub small_sun: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            difficulty: Difficulty::default(),
            small_sun: true,
        }
    }
}

/// One-shot happenings for effects, audio and the announcer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Shot {
        shooter: EntityId,
        kind: Kind,
        from: V2,
        to: V2,
    },
    Impact {
        at: V2,
        splash: f32,
    },
    Destroyed {
        id: EntityId,
        owner: PlayerId,
        kind: Kind,
        at: V2,
    },
    UnitReady {
        id: EntityId,
        owner: PlayerId,
        kind: UnitKind,
    },
    StructureReady {
        owner: PlayerId,
        kind: StructureKind,
    },
    StructurePlaced {
        id: EntityId,
        owner: PlayerId,
        kind: StructureKind,
    },
    GlassDelivered {
        owner: PlayerId,
        amount: u32,
    },
    UnderAttack {
        owner: PlayerId,
        at: V2,
    },
    LowPower {
        owner: PlayerId,
    },
    StormRising,
    StormFading,
    Lightning {
        at: V2,
    },
    GlassFormed {
        at: Tile,
        amount: u16,
    },
    Defeated {
        player: PlayerId,
    },
    /// A Crucible has finished charging.
    SunCharged {
        owner: PlayerId,
        id: EntityId,
    },
    /// Launched: it lands `sun::FALL` seconds from now.
    SunKindled {
        owner: PlayerId,
        from: V2,
        at: V2,
    },
    SunBurst {
        owner: PlayerId,
        at: V2,
        radius: f32,
    },
}
