//! Two sides on a simulated link, each with its own clock, frame rate and troubles.

use dryline_sim::*;

use super::*;

const TICK: f64 = TICK_SECONDS as f64;

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let h = (self.0 ^ self.0 >> 30).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let h = (h ^ h >> 27).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^ h >> 31
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
}

/// One direction of a reliable, ordered link.
struct Wire {
    latency: f64,
    jitter: f64,
    /// Share of the packets that get lost and are sent again, and how long that takes.
    lost: f64,
    again: f64,
    /// Nothing gets through before this moment.
    blocked_until: f64,
    on_the_way: VecDeque<(f64, Vec<u8>)>,
    last: f64,
}

impl Wire {
    fn send(&mut self, packets: Vec<Vec<u8>>, now: f64, random: &mut Random) {
        for p in packets {
            assert!(p.len() <= MAX_PACKET);
            let mut due = now.max(self.blocked_until) + self.latency + self.jitter * random.unit();
            if random.unit() < self.lost {
                due += self.again;
            }
            self.last = self.last.max(due);
            self.on_the_way.push_back((self.last, p));
        }
    }

    fn arrived(&mut self, now: f64) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while self.on_the_way.front().is_some_and(|p| p.0 <= now) {
            out.extend(self.on_the_way.pop_front().map(|p| p.1));
        }
        out
    }
}

struct Side {
    duel: Duel,
    world: Option<World>,
    tick: u64,
    frame: f64,
    /// How fast this machine's clock runs, and what it shows at the start.
    pace: f64,
    epoch: f64,
    next_frame: f64,
    last_frame: f64,
    owed: f64,
    /// The program hangs until then.
    hangs_until: f64,
    /// Moments when a tick was due and could not be played.
    starved: Vec<f64>,
    given: Vec<Command>,
    played: Vec<(u64, Vec<(PlayerId, Command)>)>,
    digests: Vec<u64>,
    delays: Vec<u32>,
}

impl Side {
    fn new(player: u8, fps: f64) -> Self {
        Self {
            duel: Duel::new(PlayerId(player)),
            world: None,
            tick: 0,
            frame: 1.0 / fps,
            pace: 1.0,
            epoch: 1000.0 * f64::from(player),
            next_frame: 0.004 * f64::from(player),
            last_frame: 0.0,
            owed: 0.0,
            hangs_until: 0.0,
            starved: Vec::new(),
            given: Vec::new(),
            played: Vec::new(),
            digests: Vec::new(),
            delays: Vec::new(),
        }
    }

    fn play(&mut self) -> bool {
        let Some(commands) = self.duel.advance() else {
            return false;
        };
        self.tick += 1;
        if let Some(w) = &mut self.world {
            w.step(&commands);
            w.drain_events();
            assert_eq!(w.tick, self.tick);
            if self.tick.is_multiple_of(50) {
                self.digests.push(w.digest());
            }
            self.duel.stepped(self.tick, || w.digest());
        } else {
            self.duel.stepped(self.tick, || 7);
        }
        if !commands.is_empty() {
            self.played.push((self.tick, commands));
        }
        true
    }

    /// One frame, the way the game is meant to run it.
    fn run_frame(
        &mut self,
        time: f64,
        arrived: Vec<Vec<u8>>,
        orders: Vec<Command>,
    ) -> Vec<Vec<u8>> {
        let now = self.epoch + time * self.pace;
        for p in arrived {
            self.duel.receive(&p, now);
        }
        self.given.extend(orders.iter().cloned());
        self.duel.order(orders);
        // Bevy lets no more than a quarter of a second pass in one frame.
        self.owed += (time - self.last_frame).min(0.25) * self.pace;
        self.last_frame = time;
        while self.owed >= TICK {
            if !self.play() {
                self.starved.push(time);
                self.owed = TICK;
                break;
            }
            self.owed -= TICK;
        }
        if self.duel.surplus() > 0 {
            self.play();
        }
        self.delays.push(self.duel.delay());
        self.duel.outgoing(now)
    }

    fn starved_between(&self, from: f64, to: f64) -> usize {
        self.starved
            .iter()
            .filter(|&&t| t >= from && t < to)
            .count()
    }
}

struct Match {
    sides: [Side; 2],
    wires: [Wire; 2],
    random: Random,
    time: f64,
}

impl Match {
    fn new(latency: f64, jitter: f64, fps: [f64; 2]) -> Self {
        let wire = || Wire {
            latency,
            jitter,
            lost: 0.0,
            again: 0.0,
            blocked_until: 0.0,
            on_the_way: VecDeque::new(),
            last: 0.0,
        };
        Self {
            sides: [Side::new(0, fps[0]), Side::new(1, fps[1])],
            wires: [wire(), wire()],
            random: Random(42),
            time: 0.0,
        }
    }

    fn with_worlds(mut self, seed: u64) -> Self {
        let rules = Rules {
            difficulty: Difficulty::Normal,
            small_sun: true,
        };
        for side in &mut self.sides {
            let factions = [Faction::Cinder, Faction::Windward];
            let mut world = World::duel(rules, seed, factions);
            world.players.iter_mut().for_each(|p| p.credits = 30_000);
            side.world = Some(world);
        }
        self
    }

    fn run(
        &mut self,
        seconds: f64,
        mut orders: impl FnMut(&Side, usize, &mut Random) -> Vec<Command>,
    ) {
        let until = self.time + seconds;
        while self.time < until {
            for i in 0..2 {
                let side = &self.sides[i];
                if side.next_frame > self.time || side.hangs_until > self.time {
                    continue;
                }
                let given = orders(side, i, &mut self.random);
                let arrived = self.wires[1 - i].arrived(self.time);
                let side = &mut self.sides[i];
                side.next_frame = (side.next_frame + side.frame).max(self.time);
                let packets = side.run_frame(self.time, arrived, given);
                self.wires[i].send(packets, self.time, &mut self.random);
            }
            self.time += 0.001;
        }
    }

    fn idle(&mut self, seconds: f64) {
        self.run(seconds, |_, _, _| Vec::new());
    }

    /// Orders of both sides as they were played, up to the last tick both have reached.
    fn assert_same_match(&self) {
        let [a, b] = &self.sides;
        assert_eq!((a.duel.fault(), b.duel.fault()), (None, None));
        let end = a.tick.min(b.tick);
        assert!(a.tick.abs_diff(b.tick) <= 20, "{} {}", a.tick, b.tick);
        let until = |s: &Side| {
            let both = s.played.iter().filter(|p| p.0 <= end);
            both.cloned().collect::<Vec<_>>()
        };
        assert!(until(a) == until(b));
        let common = a.digests.len().min(b.digests.len());
        assert_eq!(a.digests[..common], b.digests[..common]);
        // Every order given was played once and in order, but for the last few.
        for (i, side) in self.sides.iter().enumerate() {
            let own = side.played.iter().flat_map(|p| &p.1);
            let own: Vec<&Command> = own.filter(|c| c.0.0 as usize == i).map(|c| &c.1).collect();
            assert!(own.iter().zip(&side.given).all(|(a, b)| *a == b));
            assert!(
                side.given.len() - own.len() < 40,
                "{}",
                side.given.len() - own.len()
            );
        }
    }
}

/// Something a player might do, about twice a second.
fn some_orders(side: &Side, i: usize, random: &mut Random) -> Vec<Command> {
    let Some(w) = &side.world else {
        return Vec::new();
    };
    if random.unit() > 2.0 * side.frame {
        return Vec::new();
    }
    let me = PlayerId(i as u8);
    let own = |unit: bool| {
        let own = w.entities.iter().filter(move |e| e.owner == me);
        own.filter(move |e| matches!(e.kind, Kind::Unit(_)) == unit)
    };
    let mut units: Vec<EntityId> = own(true).map(|e| e.id).collect();
    units.retain(|_| random.below(3) > 0);
    let homes: Vec<&Entity> = own(false).collect();
    if homes.is_empty() {
        return Vec::new();
    }
    let home = homes[random.below(homes.len())];
    let to = V2::new(random.below(96) as f32 + 0.3, random.below(96) as f32 + 0.7);
    let job = w.players[i].structure_job;
    if let Some(Production {
        kind: Kind::Structure(kind),
        ready: true,
        ..
    }) = job
    {
        let near = |random: &mut Random, v: f32| v as i32 + random.below(15) as i32 - 7;
        for _ in 0..200 {
            let at = Tile::new(near(random, home.pos.x), near(random, home.pos.y));
            if w.can_place(me, kind, at).is_ok() {
                return vec![Command::Place { kind, at }];
            }
        }
    }
    use StructureKind::{Foundry, Kiln, Lance, Spire, Vane};
    let structures = [Vane, Kiln, Foundry, Spire, Lance];
    let soldiers = [UnitKind::Jackal, UnitKind::Mastiff, UnitKind::Heron];
    let command = match random.below(12) {
        0..=2 => Command::Build(Kind::Structure(structures[random.below(5)])),
        3..=5 => Command::Build(Kind::Unit(soldiers[random.below(3)])),
        6 => Command::Move { units, to },
        7 => Command::AttackMove { units, to },
        8 => Command::Harvest {
            units,
            at: Tile::containing(to),
        },
        9 => Command::Stop { units },
        10 => Command::SetRally {
            structure: home.id,
            to,
        },
        _ => {
            let enemy = w.entities.iter().find(|e| e.owner != me);
            Command::Attack {
                units,
                target: enemy.map_or(EntityId(0), |e| e.id),
            }
        }
    };
    vec![command]
}

#[test]
fn both_sides_play_the_same_match_over_a_bad_link() {
    std::thread::scope(|s| {
        for seed in 11..15 {
            s.spawn(move || bad_link(seed));
        }
    });
}

/// Lost packets hold up everything behind them. That may cost a moment now and then, but
/// not the match.
#[test]
fn lost_packets_cost_little() {
    for lost in [0.002, 0.01, 0.03] {
        let mut m = Match::new(0.03, 0.01, [60.0, 60.0]);
        for wire in &mut m.wires {
            (wire.lost, wire.again) = (lost, 0.2);
        }
        m.idle(300.0);
        m.assert_same_match();
        // A wait shows as one entry per frame.
        let still = m.sides[0].starved.len() as f64 / 60.0;
        let mean = m.sides[0].delays.iter().sum::<u32>() as f64 / m.sides[0].delays.len() as f64;
        println!("LOST {lost}: {still:.1} of 300 s spent waiting, delay {mean:.1} on average");
        assert!(still < 15.0 && m.sides[0].tick > 5700);
    }
}

fn bad_link(seed: u64) {
    let mut m = Match::new(0.05, 0.06, [60.0, 144.0]).with_worlds(seed);
    m.random = Random(seed);
    m.sides[1].pace = 1.0002;
    for round in 0..12 {
        m.run(25.0, some_orders);
        // The link drops out, or one of the programs hangs.
        match round % 3 {
            0 => m.wires[round % 2].blocked_until = m.time + 0.8,
            1 => m.sides[0].hangs_until = m.time + 1.0,
            _ => m.sides[1].hangs_until = m.time + 2.5,
        }
    }
    m.run(5.0, some_orders);
    m.assert_same_match();
    let [a, b] = &m.sides;
    let w = a.world.as_ref().unwrap();
    println!(
        "MATCH ticks {} and {}, orders {} and {}, {} entities, {} digests, delays {:?}",
        a.tick,
        b.tick,
        a.given.len(),
        b.given.len(),
        w.entities.len(),
        a.digests.len(),
        (a.delays.iter().min(), a.delays.iter().max()),
    );
    assert!(a.tick > 5700 && a.given.len() > 300 && b.given.len() > 300);
}

#[test]
fn a_tampered_world_is_noticed_by_both() {
    let mut m = Match::new(0.03, 0.01, [60.0, 60.0]).with_worlds(4);
    m.run(20.0, some_orders);
    let cheat = &mut m.sides[1];
    let tick = cheat.tick;
    cheat.world.as_mut().unwrap().players[1].credits += 1;
    m.run(3.0, some_orders);
    let found = Some(Fault::Diverged {
        tick: (tick + 1).next_multiple_of(COMPARED_EVERY),
    });
    for side in &mut m.sides {
        assert_eq!(side.duel.fault(), found);
        assert!(side.duel.advance().is_none());
    }
}

#[test]
fn garbage_is_a_fault_and_never_a_crash() {
    let mut random = Random(9);
    // Plain noise.
    for _ in 0..20_000 {
        let mut duel = Duel::new(PlayerId(0));
        let noise: Vec<u8> = (0..random.below(30)).map(|_| random.next() as u8).collect();
        duel.receive(&noise, 1.0);
        duel.advance();
        duel.outgoing(1.0);
    }
    // An honest conversation with a few bytes spoilt.
    let mut faults = 0;
    for _ in 0..3_000 {
        let mut pair = [Duel::new(PlayerId(0)), Duel::new(PlayerId(1))];
        for step in 0..30 {
            let now = f64::from(step) * 0.05;
            for i in 0..2 {
                pair[i].order(vec![Command::Stop {
                    units: vec![EntityId(step as u32); 3],
                }]);
                for mut p in pair[i].outgoing(now) {
                    if random.below(100) == 0 {
                        let at = random.below(p.len());
                        p[at] = random.next() as u8;
                    }
                    pair[1 - i].receive(&p, now);
                }
                if pair[i].advance().is_some() {
                    pair[i].stepped(step as u64 + 1, || 1);
                }
            }
        }
        faults += pair.iter().filter(|d| d.fault().is_some()).count();
    }
    println!("GARBAGE {faults} faults in 6000 spoilt conversations");
    assert!(faults > 1000);

    let honest = || Duel::new(PlayerId(1)).outgoing(0.0);
    let after = |packets: &[&[u8]]| {
        let mut duel = Duel::new(PlayerId(0));
        packets.iter().for_each(|p| duel.receive(p, 0.0));
        duel
    };
    let sent = honest();
    assert_eq!(after(&[&sent[0], &sent[1]]).fault(), None);
    let too_long = vec![0; MAX_PACKET + 1];
    let bad: [&[&[u8]]; 7] = [
        &[&[]],
        &[&[9, 9, 9]],
        // A turn left out, a turn repeated, an answer to nothing, a longer packet than allowed.
        &[&sent[1]],
        &[&sent[0], &sent[0]],
        &[&[PONG, 0, 0]],
        &[&too_long],
        // Turns further ahead than anybody may be.
        &[&[TURN, 0, 0], &[TURN, 1, 1], &[TURN, 2, 0], &[TURN, 3, 0]],
    ];
    for packets in bad {
        let mut duel = after(packets);
        assert_eq!(duel.fault(), Some(Fault::BadPacket), "{packets:?}");
        assert!(duel.advance().is_none() && duel.outgoing(9.0).is_empty());
    }
}

#[test]
fn a_silent_peer_only_makes_us_wait() {
    let mut m = Match::new(0.03, 0.0, [60.0, 60.0]);
    m.idle(10.0);
    let before = m.sides[0].tick;
    assert_eq!(m.sides[0].duel.waiting(m.time), 0.0);
    m.sides[1].hangs_until = f64::MAX;
    let mut last = -1.0;
    for _ in 0..30 {
        m.idle(1.0);
        let me = &m.sides[0];
        let waited = me.duel.waiting(m.time);
        assert!(waited > last, "{waited}");
        last = waited;
        assert_eq!(me.duel.fault(), None);
        assert!(me.tick <= before + u64::from(*DELAY.end()));
    }
    assert!((29.0..30.0).contains(&last), "{last}");
    // Nor does it make us talk without end.
    let packets: usize = m.wires[0].on_the_way.len();
    assert!(packets < 30, "{packets}");
    // And if the other side comes back after all, the match goes on.
    m.sides[1].hangs_until = 0.0;
    m.idle(5.0);
    assert_eq!(m.sides[0].duel.waiting(m.time), 0.0);
    assert!(m.sides[0].tick > before + 60);
    m.assert_same_match();
}

#[test]
fn nobody_has_to_be_there_first() {
    let mut late = Duel::new(PlayerId(0));
    assert!(late.advance().is_none());
    assert_eq!(late.waiting(50.0), 0.0);
    late.outgoing(50.0);
    assert_eq!(late.waiting(52.0), 2.0);
}

/// After one side has hung for a second both must run smoothly again, at any distance,
/// frame rate and difference between the clocks.
#[test]
fn a_hiccup_is_made_up_for() {
    println!("  way  jitter        fps    clocks | waits after | delay | apart | ticks in 30 s");
    let mut failed = 0;
    for (latency, jitter) in [
        (0.001, 0.001),
        (0.02, 0.01),
        (0.05, 0.03),
        (0.12, 0.04),
        (0.25, 0.06),
    ] {
        for fps in [[60.0, 60.0], [144.0, 60.0], [60.0, 30.0]] {
            for pace in [1.0, 1.0005, 0.9995] {
                for victim in 0..2 {
                    let mut m = Match::new(latency, jitter, fps);
                    m.sides[1].pace = pace;
                    m.idle(15.0);
                    m.sides[victim].hangs_until = m.time + 1.0;
                    m.idle(1.0 + 3.0);
                    let (from, ticks) = (m.time, [m.sides[0].tick, m.sides[1].tick]);
                    m.idle(30.0);
                    let waits = [0, 1].map(|i| m.sides[i].starved_between(from, m.time));
                    let apart = m.sides[0].tick as i64 - m.sides[1].tick as i64;
                    let played = [0, 1].map(|i| m.sides[i].tick - ticks[i]);
                    let delays = [0, 1].map(|i| m.sides[i].duel.delay());
                    let bad = waits != [0, 0] || apart.abs() > 2;
                    failed += u32::from(bad);
                    if bad || (pace == 1.0 && victim == 0) {
                        println!(
                            "{latency:5.3} {jitter:5.3} {fps:?} {pace:6.4} {victim} | {waits:?} | {delays:?} | {apart} | {played:?}"
                        );
                    }
                    // Catching up must not turn into a race.
                    assert!(played.iter().all(|t| (596..=604).contains(t)), "{played:?}");
                    m.assert_same_match();
                }
            }
        }
    }
    assert_eq!(failed, 0);
}

#[test]
fn the_delay_follows_the_link() {
    let mut m = Match::new(0.005, 0.0, [60.0, 60.0]);
    let mut seen = Vec::new();
    let mut orders = |side: &Side, i: usize, random: &mut Random| {
        let units = vec![EntityId(side.given.len() as u32), EntityId(i as u32)];
        let now = random.below(20) == 0;
        now.then_some(Command::Stop { units }).into_iter().collect()
    };
    for latency in [0.005, 0.15, 0.9, 0.02] {
        m.wires.iter_mut().for_each(|w| w.latency = latency);
        m.run(60.0, &mut orders);
        m.assert_same_match();
        let side = &m.sides[0].duel;
        seen.push((side.delay(), (side.ping().unwrap() * 1000.0) as u32));
    }
    println!("DELAY and ping in ms for 5, 150, 900 and 20 ms one way: {seen:?}");
    assert!(seen[0].0 <= 3 && (5..=7).contains(&seen[1].0), "{seen:?}");
    assert!(seen[2].0 == *DELAY.end() && seen[3].0 <= 4, "{seen:?}");
}

#[test]
fn a_rematch_starts_afresh() {
    let mut m = Match::new(0.03, 0.01, [60.0, 60.0]).with_worlds(4);
    m.run(10.0, some_orders);
    let mut again = Match::new(0.03, 0.01, [60.0, 60.0]).with_worlds(5);
    again.time = m.time;
    again.wires.iter_mut().for_each(|w| w.last = m.time);
    for side in &mut again.sides {
        (side.next_frame, side.last_frame) = (m.time, m.time);
        assert_eq!((side.duel.delay(), side.duel.surplus()), (FIRST_DELAY, 0));
        assert_eq!((side.duel.ping(), side.duel.fault()), (None, None));
    }
    again.run(10.0, some_orders);
    again.assert_same_match();
    assert!(again.sides[0].tick > 180);
    // A turn of the old match does not pass for one of the new.
    let old = m.sides[1].duel.outgoing(m.time);
    m.sides[1].duel.receive(&[], 0.0);
    let mut fresh = Duel::new(PlayerId(0));
    m.wires[1]
        .on_the_way
        .iter()
        .for_each(|p| fresh.receive(&p.1, 0.0));
    old.iter().for_each(|p| fresh.receive(p, 0.0));
    assert!(fresh.advance().is_none());
}

#[test]
fn unsound_orders_stay_at_home_and_big_ones_are_spread() {
    let mut pair = [Duel::new(PlayerId(0)), Duel::new(PlayerId(1))];
    let stop = |n: usize| Command::Stop {
        units: (0..n as u32).map(|i| EntityId(i * 70_000)).collect(),
    };
    let nowhere = Command::Move {
        units: vec![EntityId(1)],
        to: V2::new(f32::NAN, 0.0),
    };
    pair[0].order(vec![nowhere, stop(5000)]);
    let sound: Vec<Command> = (0..200).map(|i| stop(i * 5)).collect();
    pair[0].order(sound.clone());
    let mut played = [Vec::new(), Vec::new()];
    for step in 0..400 {
        let now = f64::from(step) * 0.05;
        for i in 0..2 {
            for p in pair[i].outgoing(now) {
                assert!(p.len() <= MAX_PACKET);
                pair[1 - i].receive(&p, now);
            }
            played[i].extend(pair[i].advance().unwrap_or_default());
        }
    }
    assert_eq!(pair.map(|d| d.fault()), [None, None]);
    let wanted: Vec<_> = sound.into_iter().map(|c| (PlayerId(0), c)).collect();
    assert!(played[0] == wanted && played[1] == wanted);
}
