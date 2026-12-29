//! Balance tables.

use crate::api::{Faction, Kind, Stats, StructureKind, UnitKind, Weapon};

/// Glass a Gleaner holds before it heads home.
pub const GLEANER_CAPACITY: u32 = 280;
/// Glass lifted and unloaded per tick.
pub const HARVEST_PER_TICK: u32 = 2;
pub const UNLOAD_PER_TICK: u32 = 2;
pub const START_CREDITS: u32 = 3400;
/// Fraction of the cost returned by selling an undamaged structure.
pub const SELL_REFUND: f32 = 0.5;
/// Largest gap in tiles between a new structure and an existing one.
pub const BUILD_REACH: i32 = 3;
pub const MAX_QUEUE: usize = 20;

const fn weapon(
    damage: f32,
    range: f32,
    min_range: f32,
    reload_ticks: u32,
    splash: f32,
) -> Option<Weapon> {
    Some(Weapon {
        damage,
        range,
        min_range,
        reload_ticks,
        splash,
    })
}

pub const fn stats(kind: Kind) -> Stats {
    match kind {
        Kind::Unit(u) => unit(u),
        Kind::Structure(s) => structure(s),
    }
}

const fn unit(kind: UnitKind) -> Stats {
    use StructureKind::*;
    let base = Stats {
        name: "",
        cost: 0,
        build_ticks: 0,
        hp: 0.0,
        sight: 6.0,
        speed: 0.0,
        radius: 0.4,
        footprint: (1, 1),
        power: 0,
        weapon: None,
        requires: &[Foundry],
    };
    match kind {
        UnitKind::Gleaner => Stats {
            name: "Gleaner",
            cost: 1400,
            build_ticks: 300,
            hp: 420.0,
            speed: 2.2,
            radius: 0.6,
            requires: &[Foundry, Kiln],
            ..base
        },
        UnitKind::Jackal => Stats {
            name: "Jackal",
            cost: 250,
            build_ticks: 140,
            hp: 110.0,
            sight: 9.0,
            speed: 3.6,
            radius: 0.35,
            weapon: weapon(7.0, 4.5, 0.0, 6, 0.0),
            ..base
        },
        UnitKind::Mastiff => Stats {
            name: "Mastiff",
            cost: 500,
            build_ticks: 250,
            hp: 340.0,
            speed: 2.0,
            radius: 0.5,
            weapon: weapon(38.0, 5.5, 0.0, 36, 0.4),
            ..base
        },
        UnitKind::Heron => Stats {
            name: "Heron",
            cost: 800,
            build_ticks: 380,
            hp: 280.0,
            sight: 7.0,
            speed: 1.4,
            weapon: weapon(90.0, 11.0, 4.0, 80, 1.0),
            requires: &[Foundry, Spire],
            ..base
        },
    }
}

const fn structure(kind: StructureKind) -> Stats {
    use StructureKind::*;
    let base = Stats {
        name: "",
        cost: 0,
        build_ticks: 0,
        hp: 0.0,
        sight: 7.0,
        speed: 0.0,
        radius: 0.0,
        footprint: (2, 2),
        power: 0,
        weapon: None,
        requires: &[Anchor],
    };
    match kind {
        Anchor => Stats {
            name: "Anchor",
            cost: 3000,
            build_ticks: 600,
            hp: 3200.0,
            sight: 9.0,
            footprint: (3, 3),
            power: 20,
            requires: &[],
            ..base
        },
        Vane => Stats {
            name: "Vane",
            cost: 300,
            build_ticks: 120,
            hp: 500.0,
            power: 100,
            ..base
        },
        Kiln => Stats {
            name: "Kiln",
            cost: 2000,
            build_ticks: 300,
            hp: 1500.0,
            footprint: (3, 2),
            power: -40,
            requires: &[Vane],
            ..base
        },
        Foundry => Stats {
            name: "Foundry",
            cost: 900,
            build_ticks: 280,
            hp: 1600.0,
            footprint: (3, 3),
            power: -30,
            requires: &[Kiln],
            ..base
        },
        Spire => Stats {
            name: "Spire",
            cost: 700,
            build_ticks: 220,
            hp: 800.0,
            sight: 14.0,
            power: -40,
            requires: &[Foundry],
            ..base
        },
        Lance => Stats {
            name: "Lance",
            cost: 450,
            build_ticks: 140,
            hp: 900.0,
            sight: 8.0,
            footprint: (1, 1),
            power: -15,
            weapon: weapon(36.0, 7.0, 0.0, 24, 0.0),
            requires: &[Kiln],
            ..base
        },
        Crucible => Stats {
            name: "Crucible",
            cost: 5000,
            build_ticks: 900,
            hp: 1800.0,
            footprint: (3, 3),
            power: -100,
            requires: &[Spire],
            ..base
        },
    }
}

/// Counters: what each weapon is good and bad against.
pub const fn damage_factor(attacker: Kind, target: Kind) -> f32 {
    use UnitKind::*;
    match (attacker, target) {
        (Kind::Unit(Jackal), Kind::Unit(Mastiff)) => 0.6,
        (Kind::Unit(Jackal), Kind::Structure(_)) => 0.4,
        (Kind::Unit(Mastiff), Kind::Structure(StructureKind::Lance)) => 1.1,
        (Kind::Unit(Mastiff), Kind::Structure(_)) => 1.2,
        (Kind::Unit(Heron), Kind::Unit(Mastiff)) => 1.5,
        (Kind::Unit(Heron), Kind::Unit(Jackal)) => 0.9,
        (Kind::Unit(Heron), Kind::Structure(StructureKind::Lance)) => 1.8,
        (Kind::Unit(Heron), Kind::Structure(_)) => 1.5,
        _ => 1.0,
    }
}

/// Faction flavour as multipliers, so `stats(kind).hp` stays the health bar maximum.
#[derive(Clone, Copy, Debug)]
pub struct Traits {
    pub speed: f32,
    pub range: f32,
    pub damage_taken: f32,
}

pub const fn traits(faction: Faction) -> Traits {
    match faction {
        Faction::Meridian => Traits {
            speed: 1.0,
            range: 1.08,
            damage_taken: 1.0,
        },
        Faction::Cinder => Traits {
            speed: 0.92,
            range: 1.0,
            damage_taken: 0.9,
        },
        Faction::Windward => Traits {
            speed: 1.12,
            range: 1.0,
            damage_taken: 1.1,
        },
    }
}
