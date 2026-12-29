//! Fights for equal money: what each machine and turret is worth.

use super::*;
use UnitKind::*;

const FACTIONS: [Faction; 3] = [Faction::Meridian, Faction::Cinder, Faction::Windward];

/// How a fight ended: what is left of each side, as a share of its cost.
#[derive(Clone, Copy, Debug)]
struct Outcome {
    left: [f32; 2],
    seconds: f32,
}

impl Outcome {
    /// From -1, wiped out for nothing, to 1, won without a scratch.
    fn margin(self) -> f32 {
        self.left[0] - self.left[1]
    }
}

fn worth(w: &World, owner: PlayerId) -> f32 {
    let mine = w.entities.iter().filter(|e| e.owner == owner);
    mine.filter(|e| stats(e.kind).weapon.is_some())
        .map(|e| stats(e.kind).cost as f32 * e.hp.max(0.0) / stats(e.kind).hp)
        .sum()
}

fn fight(w: &mut World) -> Outcome {
    let before = [worth(w, P0), worth(w, P1)];
    let start = w.tick;
    while w.tick < start + 180 * u64::from(TICK_HZ) {
        w.step(&[]);
        w.drain_events();
        if worth(w, P0) == 0.0 || worth(w, P1) == 0.0 {
            break;
        }
    }
    Outcome {
        left: [worth(w, P0) / before[0], worth(w, P1) / before[1]],
        seconds: (w.tick - start) as f32 / TICK_HZ as f32,
    }
}

/// Lines an army up behind `x`, long guns at the back, looking along `dir`.
fn line_up(w: &mut World, owner: PlayerId, army: &[UnitKind], x: f32, dir: f32, seed: u32) {
    let mut army = army.to_vec();
    army.sort_by(|a, b| {
        let range = |k: &UnitKind| stats(Kind::Unit(*k)).weapon.map_or(0.0, |w| w.range);
        range(a).total_cmp(&range(b))
    });
    let rows = (army.len() as f32).sqrt().ceil().max(2.0) as usize;
    let mut units = Vec::new();
    for (i, &kind) in army.iter().enumerate() {
        // A little disorder, different in every run.
        let noise =
            |n: u32| ((seed * 7919 + i as u32 * 104_729 + n * 1_299_709) % 97) as f32 / 97.0 - 0.5;
        let (rank, file) = ((i / rows) as f32, (i % rows) as f32);
        let y = 32.0 + (file - (rows - 1) as f32 * 0.5) * 1.5 + noise(1) * 0.8;
        units.push(unit(
            w,
            owner,
            kind,
            x - dir * rank * 1.6 + noise(2) * 0.8,
            y,
        ));
    }
    // Straight through the enemy and out the other side.
    let to = V2::new(x + dir * 24.0, 32.0);
    w.step(&[(owner, Command::AttackMove { units, to })]);
}

fn field(faction: Faction) -> World {
    let mut w = arena();
    for p in &mut w.players {
        p.faction = faction;
    }
    w
}

/// Two armies drive at each other from `gap` tiles apart. Averaged over factions, sides and disorder.
fn clash(a: &[UnitKind], b: &[UnitKind], gap: f32) -> (f32, f32) {
    let (mut won, mut margin, mut n) = (0, 0.0, 0);
    for faction in FACTIONS {
        for seed in 0..4 {
            for swapped in [false, true] {
                let mut w = field(faction);
                let (left, right) = if swapped { (b, a) } else { (a, b) };
                line_up(&mut w, P0, left, 32.0 - gap * 0.5, 1.0, seed);
                line_up(&mut w, P1, right, 32.0 + gap * 0.5, -1.0, seed + 50);
                let m = fight(&mut w).margin() * if swapped { -1.0 } else { 1.0 };
                won += u32::from(m > 0.0);
                margin += m;
                n += 1;
            }
        }
    }
    (won as f32 / n as f32, margin / n as f32)
}

/// What stands in the way of an assault.
#[derive(Clone, Default)]
struct Defence {
    lances: usize,
    garrison: Vec<UnitKind>,
    /// A Spire sees far, for long guns behind the turrets.
    spire: bool,
    /// The only power plant stands in front of the turrets instead of behind them.
    exposed: bool,
}

impl Defence {
    fn cost(&self) -> u32 {
        let units = self.garrison.iter().map(|&k| Kind::Unit(k));
        let lances = std::iter::repeat_n(Kind::Structure(StructureKind::Lance), self.lances);
        units.chain(lances).map(|k| stats(k).cost).sum()
    }
}

/// An army drives into a defended place. Returns how often it held, the margin and the time.
fn siege(defence: &Defence, attackers: &[UnitKind]) -> (f32, f32, f32) {
    let (mut held, mut margin, mut seconds, mut n) = (0, 0.0, 0.0, 0);
    for faction in FACTIONS {
        for seed in 0..4 {
            let mut w = field(faction);
            let vane = StructureKind::Vane;
            if defence.exposed {
                building(&mut w, P1, vane, 39, 31);
            } else {
                building(&mut w, P1, vane, 56, 29);
                building(&mut w, P1, vane, 56, 34);
            }
            if defence.spire {
                building(&mut w, P1, StructureKind::Spire, 52, 31);
            }
            for i in 0..defence.lances {
                let y = 32 + (i as i32 * 2 - (defence.lances as i32 - 1)) * 3 / 2;
                building(&mut w, P1, StructureKind::Lance, 44, y);
            }
            // The garrison waits just behind the turrets and is not sent anywhere.
            for (i, &kind) in defence.garrison.iter().enumerate() {
                let y = 32.0 + (i as f32 - (defence.garrison.len() - 1) as f32 * 0.5) * 1.6;
                unit(&mut w, P1, kind, 47.0, y);
            }
            line_up(&mut w, P0, attackers, 27.0, 1.0, seed);
            let end = fight(&mut w);
            held += u32::from(end.left[1] > end.left[0]);
            margin += -end.margin();
            seconds += end.seconds;
            n += 1;
        }
    }
    let n = n as f32;
    (held as f32 / n, margin / n, seconds / n)
}

/// Who should beat whom, whatever else is tuned.
#[test]
fn every_machine_earns_its_price() {
    let wins = |a: &[UnitKind], b: &[UnitKind]| clash(a, b, 16.0).0;
    // A Heron is dearer than either and has to beat one of each.
    assert!(wins(&[Heron], &[Mastiff]) > 0.9);
    assert!(wins(&[Heron], &[Jackal]) > 0.9);
    // For equal money it takes on tanks from afar and falls to a pack of Jackals.
    assert!(wins(&[Heron; 5], &[Mastiff; 8]) > 0.5);
    assert!(wins(&[Jackal; 16], &[Heron; 5]) > 0.5);
    assert!(wins(&[Mastiff; 8], &[Jackal; 16]) > 0.9);
    // A bit of everything beats tanks alone.
    assert!(wins(&mix(4, 2, 2), &[Mastiff; 8]) > 0.8);
}

#[test]
fn turrets_hold_against_twice_their_price() {
    let pair = Defence {
        lances: 2,
        ..Defence::default()
    };
    assert!(siege(&pair, &[Mastiff; 4]).0 > 0.9);
    assert!(siege(&pair, &[Jackal; 7]).0 > 0.9);
    // Long guns need somebody in front to see for them.
    assert!(siege(&pair, &[Heron; 2]).0 > 0.9);
    // Nothing holds for ever.
    assert!(siege(&pair, &mix(6, 2, 2)).0 < 0.1);
}

/// How many times its own cost it takes to break a defence with one kind of machine.
fn price_to_break(defence: &Defence, kind: UnitKind) -> f32 {
    let each = stats(Kind::Unit(kind)).cost;
    let enough = (1..=24).find(|&n| siege(defence, &vec![kind; n]).0 < 0.5);
    enough.map_or(f32::INFINITY, |n| {
        n as f32 * each as f32 / defence.cost() as f32
    })
}

fn army(kind: UnitKind, money: u32) -> Vec<UnitKind> {
    let n = (money as f32 / stats(Kind::Unit(kind)).cost as f32).round();
    vec![kind; n.max(1.0) as usize]
}

fn mix(mastiffs: usize, herons: usize, jackals: usize) -> Vec<UnitKind> {
    [(Mastiff, mastiffs), (Heron, herons), (Jackal, jackals)]
        .iter()
        .flat_map(|&(k, n)| vec![k; n])
        .collect()
}

fn describe(army: &[UnitKind]) -> String {
    let count = |k| army.iter().filter(|&&u| u == k).count();
    let parts = [("M", Mastiff), ("H", Heron), ("J", Jackal)]
        .map(|(name, k)| (name, count(k)))
        .into_iter()
        .filter(|p| p.1 > 0)
        .map(|(name, n)| format!("{n}{name}"));
    let cost: u32 = army.iter().map(|&k| stats(Kind::Unit(k)).cost).sum();
    format!("{} ({cost})", parts.collect::<Vec<_>>().join("+"))
}

type Scene = Box<dyn Fn() -> String + Send + Sync>;

/// Plays every scene and prints the whole table.
#[test]
#[ignore = "a measurement"]
fn table() {
    let mut scenes: Vec<Scene> = Vec::new();
    let mut versus = |a: Vec<UnitKind>, b: Vec<UnitKind>, gap: f32| {
        scenes.push(Box::new(move || {
            let (won, margin) = clash(&a, &b, gap);
            let name = format!("{} v {}, {gap} apart", describe(&a), describe(&b));
            format!(
                "{name:<46} wins {:>4.0}%  margin {margin:>+5.2}",
                won * 100.0
            )
        }));
    };
    for (a, b) in [(Heron, Mastiff), (Heron, Jackal), (Mastiff, Jackal)] {
        versus(vec![a], vec![b], 16.0);
        for (money, gap) in [(1600, 16.0), (1600, 6.0), (4000, 16.0), (4000, 6.0)] {
            versus(army(a, money), army(b, money), gap);
        }
    }
    versus(vec![Heron], vec![Jackal; 2], 16.0);
    versus(vec![Heron], vec![Jackal; 3], 16.0);
    // Four thousand on each side, or as near as it goes.
    let mixes = [
        mix(5, 2, 0),
        mix(3, 3, 0),
        mix(4, 2, 2),
        mix(6, 0, 4),
        mix(0, 4, 3),
    ];
    for (i, a) in mixes.iter().enumerate() {
        for kind in [Mastiff, Jackal, Heron] {
            versus(a.clone(), army(kind, 4000), 16.0);
        }
        for b in &mixes[i + 1..] {
            versus(a.clone(), b.clone(), 16.0);
        }
    }
    let lances = |lances| Defence {
        lances,
        ..Defence::default()
    };
    let guarded = |lances, garrison: Vec<UnitKind>| Defence {
        lances,
        garrison,
        ..Defence::default()
    };
    let places = [
        ("1 Lance", lances(1)),
        ("2 Lances", lances(2)),
        ("3 Lances", lances(3)),
        (
            "2 Lances, Vane in front",
            Defence {
                exposed: true,
                ..lances(2)
            },
        ),
        ("2 Lances + 2M", guarded(2, mix(2, 0, 0))),
        (
            "2 Lances + 1H + Spire",
            Defence {
                spire: true,
                ..guarded(2, mix(0, 1, 0))
            },
        ),
        ("no Lances, 4M", guarded(0, mix(4, 0, 0))),
    ];
    for (name, place) in places {
        let title = format!("{name} ({})", place.cost());
        let d = place.clone();
        let head = title.clone();
        scenes.push(Box::new(move || {
            let [m, j, h] = [Mastiff, Jackal, Heron].map(|k| price_to_break(&d, k));
            format!(
                "{head:<34} falls to its cost times: Mastiffs {m:.1}, Jackals {j:.1}, Herons {h:.1}"
            )
        }));
        for force in [
            mix(4, 0, 0),
            mix(2, 2, 0),
            mix(3, 1, 2),
            mix(0, 2, 1),
            mix(6, 2, 2),
        ] {
            let (d, title) = (place.clone(), title.clone());
            scenes.push(Box::new(move || {
                let (held, margin, seconds) = siege(&d, &force);
                let name = format!("{title} v {}", describe(&force));
                format!(
                    "{name:<52} holds {:>4.0}%  margin {margin:>+5.2}  {seconds:>4.0} s",
                    held * 100.0
                )
            }));
        }
    }
    // Every scene is independent, so they are shared out among a few threads.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let lines = std::sync::Mutex::new(vec![String::new(); scenes.len()]);
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| {
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(scene) = scenes.get(i) else {
                        return;
                    };
                    let line = scene();
                    lines.lock().unwrap()[i] = line;
                }
            });
        }
    });
    for line in lines.into_inner().unwrap() {
        println!("BAL {line}");
    }
}
