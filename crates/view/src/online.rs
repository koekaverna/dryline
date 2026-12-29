//! A match against another player: the connection, the terms of each round, turns in step.

use std::fmt::Write;

use bevy::prelude::*;
use dryline_net::{CodeError, Duel, Fault, Link, Reason, State};
use dryline_sim::{Command, Difficulty, Faction, Kind, PlayerId, Rules, StructureKind, UnitKind, World, stats};

use crate::Setup;

const HOST: PlayerId = PlayerId(0);
const GUEST: PlayerId = PlayerId(1);
const FACTIONS: [Faction; 3] = [Faction::Meridian, Faction::Cinder, Faction::Windward];

/// First byte of every packet.
const HELLO: u8 = 0;
const TURN: u8 = 1;

/// The other player, if there is one. Not `Send`: browsers keep connections on their thread.
#[derive(Default)]
pub struct Table(pub Option<Online>);

/// Why a match with another player cannot go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parting {
    /// The other player left or the connection was lost.
    Gone,
    /// No way was found between the two computers.
    NoWay,
    /// The reply came too late: the way that was held open for it is closed.
    Expired,
    /// This browser or computer cannot make direct connections.
    Unable,
    /// The other player runs different rules.
    OtherVersion,
    /// The two worlds no longer agree.
    Diverged,
}

/// What each side wants for the next round. The host's map and rules are played.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Hello {
    round: u8,
    rules: u64,
    seed: u64,
    faction: Faction,
    small_sun: bool,
}

impl Hello {
    fn pack(self) -> Vec<u8> {
        let faction = FACTIONS.iter().position(|&f| f == self.faction).unwrap_or(0) as u8;
        let mut out = vec![HELLO, self.round, faction, u8::from(self.small_sun)];
        out.extend(self.rules.to_le_bytes());
        out.extend(self.seed.to_le_bytes());
        out
    }

    fn unpack(bytes: &[u8]) -> Option<Self> {
        let (&[round, faction, sun], rest) = bytes.split_first_chunk::<3>()?;
        let (rules, rest) = rest.split_first_chunk::<8>()?;
        let (seed, []) = rest.split_first_chunk::<8>()? else { return None };
        Some(Self {
            round,
            rules: u64::from_le_bytes(*rules),
            seed: u64::from_le_bytes(*seed),
            faction: *FACTIONS.get(usize::from(faction))?,
            small_sun: sun != 0,
        })
    }
}

/// A connection to another player and the round being played over it.
pub struct Online {
    link: Link,
    seat: PlayerId,
    rules: u64,
    /// Rounds agreed on so far.
    round: u8,
    mine: Option<Hello>,
    /// The player's own setting, untouched by a match without a computer.
    difficulty: Difficulty,
    /// Whether `mine` has been sent.
    greeted: bool,
    theirs: Option<Hello>,
    duel: Option<Duel>,
    /// Agreed on, but not yet on screen.
    fresh: Option<Setup>,
    stalled: bool,
    /// Nothing more to say after a fault.
    silent: bool,
    parting: Option<Parting>,
    now: f64,
}

impl Online {
    /// Opens a table. `wish` holds the map, the rules and the host's faction.
    pub fn host(wish: Setup) -> Self {
        Self::over(Link::host(), HOST, wish)
    }

    pub fn join(invitation: &str, wish: Setup) -> Result<Self, CodeError> {
        Ok(Self::over(Link::join(invitation)?, GUEST, wish))
    }

    /// Two players in one process, for tests and previews.
    pub fn pair(host: Setup, guest: Setup) -> [Self; 2] {
        let (a, b) = Link::pair();
        [Self::over(a, HOST, host), Self::over(b, GUEST, guest)]
    }

    fn over(link: Link, seat: PlayerId, wish: Setup) -> Self {
        let mut online = Self {
            link,
            seat,
            rules: rules(),
            round: 0,
            mine: None,
            difficulty: wish.difficulty,
            greeted: false,
            theirs: None,
            duel: None,
            fresh: None,
            stalled: false,
            silent: false,
            parting: None,
            now: 0.0,
        };
        online.ready(wish);
        online
    }

    pub fn is_host(&self) -> bool {
        self.seat == HOST
    }

    /// The code to hand to the other player, once it is known.
    pub fn code(&self) -> Option<String> {
        self.link.code()
    }

    /// The host takes the reply of the guest.
    pub fn accept(&mut self, reply: &str) -> Result<(), CodeError> {
        self.link.accept(reply)
    }

    pub fn state(&self) -> State {
        self.link.state()
    }

    pub fn parting(&self) -> Option<Parting> {
        self.parting
    }

    /// Asks for the next round. It starts once both have asked.
    pub fn ready(&mut self, wish: Setup) {
        self.mine = Some(Hello {
            round: self.round.wrapping_add(1),
            rules: self.rules,
            seed: wish.seed,
            faction: wish.human,
            small_sun: wish.small_sun,
        });
        self.greeted = false;
    }

    pub fn asked(&self) -> bool {
        self.mine.is_some()
    }

    /// Whether the other player wants another round.
    pub fn invited(&self) -> bool {
        self.theirs.is_some()
    }

    /// The round both have agreed on, handed out once.
    pub fn take_start(&mut self) -> Option<Setup> {
        self.fresh.take()
    }

    /// Seconds without word from the other player, 0 while the match runs.
    pub fn waiting(&self) -> f64 {
        self.duel.as_ref().map_or(0.0, |d| d.waiting(self.now))
    }

    pub fn ping(&self) -> Option<f64> {
        self.duel.as_ref().and_then(Duel::ping)
    }

    /// Whether the last tick had to be skipped, so that nothing on screen may move on.
    pub fn stalled(&self) -> bool {
        self.stalled
    }

    fn greet(&mut self) {
        if let Some(hello) = self.mine
            && !self.greeted
            && self.link.state() == State::Open
        {
            self.link.send(&hello.pack());
            self.greeted = true;
        }
    }

    /// Settles the next round when both have said what they want.
    fn agree(&mut self) {
        let (Some(mine), Some(theirs)) = (self.mine, self.theirs) else { return };
        if !self.greeted || mine.round != theirs.round {
            return;
        }
        let (host, guest) = if self.is_host() { (mine, theirs) } else { (theirs, mine) };
        let factions = settle(host.faction, guest.faction);
        let me = usize::from(self.seat.0);
        self.fresh = Some(Setup {
            seed: host.seed,
            human: factions[me],
            ai: factions[1 - me],
            difficulty: self.difficulty,
            small_sun: host.small_sun,
            seat: Some(self.seat),
        });
        self.round = mine.round;
        self.duel = Some(Duel::new(self.seat));
        self.stalled = false;
        (self.mine, self.theirs) = (None, None);
    }

    /// Takes in what has arrived. Once a frame, before the ticks.
    pub fn hear(&mut self, now: f64) {
        self.now = now;
        if self.parting.is_some() {
            return;
        }
        // Not before the game is really running: a browser tab out of sight stays silent.
        self.greet();
        self.agree();
        while let Some(packet) = self.link.receive() {
            match packet.split_first() {
                Some((&HELLO, rest)) => match Hello::unpack(rest).filter(|h| h.rules == self.rules) {
                    Some(hello) => {
                        self.theirs = Some(hello);
                        self.agree();
                    }
                    None => self.parting = Some(Parting::OtherVersion),
                },
                // Turns of a round that is over may still be under way.
                Some((&TURN, [round, turn @ ..])) => {
                    if let Some(duel) = self.duel.as_mut().filter(|_| *round == self.round) {
                        duel.receive(turn, now);
                    }
                }
                _ => self.parting = Some(Parting::OtherVersion),
            }
        }
        if let Some(fault) = self.duel.as_ref().and_then(Duel::fault) {
            self.parting = Some(match fault {
                Fault::Diverged { .. } => Parting::Diverged,
                Fault::BadPacket => Parting::OtherVersion,
            });
        }
        if let State::Closed(reason) = self.link.state() {
            self.parting.get_or_insert(match reason {
                Reason::Left | Reason::Lost | Reason::Broken => Parting::Gone,
                Reason::Unreachable => Parting::NoWay,
                Reason::Expired => Parting::Expired,
                Reason::Unavailable => Parting::Unable,
            });
        }
    }

    /// Runs the next tick if the other side's orders for it are in, and one more to catch up.
    pub fn play(&mut self, world: &mut World, orders: Vec<Command>) {
        let Some(duel) = &mut self.duel else { return };
        duel.order(orders);
        self.stalled = !step(duel, world);
        if !self.stalled && duel.surplus() > 0 {
            step(duel, world);
        }
    }

    /// Sends what the ticks of this frame have produced. After a fault once more, so
    /// that the other side learns of it too.
    pub fn speak(&mut self, now: f64) {
        let Some(duel) = self.duel.as_mut().filter(|_| !self.silent) else { return };
        for turn in duel.outgoing(now) {
            let mut packet = vec![TURN, self.round];
            packet.extend(turn);
            self.link.send(&packet);
        }
        self.silent = duel.fault().is_some();
    }
}

fn step(duel: &mut Duel, world: &mut World) -> bool {
    let Some(commands) = duel.advance() else { return false };
    world.step(&commands);
    duel.stepped(world.tick, || world.digest());
    true
}

/// Two of a kind could not be told apart, so the guest gives way.
fn settle(host: Faction, guest: Faction) -> [Faction; 2] {
    let free = FACTIONS.into_iter().find(|&f| f != host).unwrap_or(host);
    [host, if guest == host { free } else { guest }]
}

/// A number that changes with the numbers and the behaviour of the game: two players
/// must share it, or their worlds would drift apart.
fn rules() -> u64 {
    let units = [UnitKind::Gleaner, UnitKind::Jackal, UnitKind::Mastiff, UnitKind::Heron].map(Kind::Unit);
    use StructureKind::*;
    let structures = [Anchor, Vane, Kiln, Foundry, Spire, Lance, Crucible].map(Kind::Structure);
    let mut table = String::new();
    for kind in units.into_iter().chain(structures) {
        let _ = write!(table, "{:?}", stats(kind));
    }
    let mut world = World::skirmish_by(Rules::default(), 1, Faction::Meridian, Faction::Cinder);
    for player in &mut world.players {
        player.is_ai = true;
    }
    for _ in 0..200 {
        world.step(&[]);
    }
    table.bytes().fold(world.digest(), |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01B3))
}

#[cfg(test)]
mod tests {
    use dryline_sim::V2;

    use super::*;

    fn wish(faction: Faction, seed: u64) -> Setup {
        Setup { seed, human: faction, ai: Faction::Cinder, difficulty: Difficulty::Easy, small_sun: seed.is_multiple_of(2), seat: None }
    }

    /// Two players who have found each other.
    fn pair(host: Faction, guest: Faction) -> [Online; 2] {
        Online::pair(wish(host, 4), wish(guest, 9))
    }

    fn talk(players: &mut [Online; 2], now: f64) {
        for p in players.iter_mut() {
            p.hear(now);
            p.speak(now);
        }
    }

    /// Plays `ticks` at 60 frames a second and returns both worlds.
    fn play(players: &mut [Online; 2], setups: [Setup; 2], ticks: u64, clock: &mut f64) -> [World; 2] {
        let mut worlds = setups.map(|s| s.world());
        for frame in 0..ticks * 6 {
            *clock += 1.0 / 60.0;
            for (p, w) in players.iter_mut().zip(&mut worlds) {
                p.hear(*clock);
                if frame % 3 == 0 && w.tick < ticks {
                    p.play(w, wander(w, p.seat));
                }
                p.speak(*clock);
            }
        }
        worlds
    }

    /// Sends one of the player's machines somewhere now and then.
    fn wander(world: &World, player: PlayerId) -> Vec<Command> {
        if !world.tick.is_multiple_of(15) {
            return Vec::new();
        }
        let own: Vec<_> = world.entities.iter().filter(|e| e.owner == player && matches!(e.kind, Kind::Unit(_))).collect();
        let Some(unit) = own.get(world.tick as usize / 15 % own.len().max(1)) else { return Vec::new() };
        let step = if world.tick.is_multiple_of(2) { V2::new(3.0, 2.0) } else { V2::new(-2.0, 3.0) };
        vec![Command::Move { units: vec![unit.id], to: unit.pos + step }]
    }

    #[test]
    fn worlds_that_drift_apart_end_the_match_for_both() {
        let mut players = pair(Faction::Meridian, Faction::Windward);
        talk(&mut players, 0.1);
        talk(&mut players, 0.2);
        let setups = players.each_mut().map(|p| p.take_start().expect("agreed"));
        let mut worlds = setups.map(|s| s.world());
        worlds[1].players[0].credits += 1;
        for frame in 0..300 {
            let now = 0.2 + f64::from(frame) / 60.0;
            for (p, w) in players.iter_mut().zip(&mut worlds) {
                p.hear(now);
                p.play(w, Vec::new());
                p.speak(now);
            }
        }
        assert_eq!(players.each_ref().map(Online::parting), [Some(Parting::Diverged); 2]);
    }

    #[test]
    fn a_hello_survives_the_trip_and_rubbish_does_not() {
        let hello = Hello { round: 3, rules: 77, seed: 123_456, faction: Faction::Windward, small_sun: true };
        assert_eq!(Hello::unpack(&hello.pack()[1..]), Some(hello));
        for cut in 0..hello.pack().len() - 1 {
            assert_eq!(Hello::unpack(&hello.pack()[1..=cut]), None);
        }
    }

    #[test]
    fn both_play_the_hosts_map_from_their_own_seat() {
        let mut players = pair(Faction::Meridian, Faction::Windward);
        talk(&mut players, 0.1);
        talk(&mut players, 0.2);
        let [a, b] = players.each_mut().map(|p| p.take_start().expect("agreed"));
        assert_eq!((a.seed, b.seed, a.small_sun, b.small_sun), (4, 4, true, true));
        assert_eq!((a.seat, b.seat), (Some(HOST), Some(GUEST)));
        assert_eq!((a.human, a.ai), (Faction::Meridian, Faction::Windward));
        assert_eq!((b.human, b.ai), (Faction::Windward, Faction::Meridian));
        let mut clock = 0.2;
        let [a, b] = play(&mut players, [a, b], 200, &mut clock);
        assert!(a.tick > 150, "{}", a.tick);
        assert_eq!((a.tick, a.digest()), (b.tick, b.digest()));
    }

    #[test]
    fn the_guest_gives_way_when_both_want_the_same_faction() {
        for host in FACTIONS {
            for guest in FACTIONS {
                let [a, b] = settle(host, guest);
                assert!(a == host && a != b && (guest == host || b == guest));
            }
        }
    }

    #[test]
    fn a_rematch_needs_both_and_starts_afresh() {
        let mut players = pair(Faction::Meridian, Faction::Windward);
        talk(&mut players, 0.1);
        talk(&mut players, 0.2);
        let first = players.each_mut().map(|p| p.take_start().expect("agreed"));
        let mut clock = 0.2;
        play(&mut players, first, 60, &mut clock);
        players[1].ready(wish(Faction::Windward, 1));
        talk(&mut players, clock);
        talk(&mut players, clock);
        assert!(players[0].invited() && players[0].take_start().is_none());
        players[0].ready(wish(Faction::Meridian, 8));
        talk(&mut players, clock);
        talk(&mut players, clock);
        let second = players.each_mut().map(|p| p.take_start().expect("agreed again"));
        assert_eq!(second.map(|s| s.seed), [8, 8]);
        let [a, b] = play(&mut players, second, 100, &mut clock);
        assert!(a.tick > 50);
        assert_eq!(a.digest(), b.digest());
        assert_eq!(players.each_ref().map(Online::parting), [None, None]);
    }

    #[test]
    fn leaving_and_other_rules_are_noticed() {
        let [mut host, guest] = pair(Faction::Meridian, Faction::Windward);
        host.hear(0.1);
        drop(guest);
        host.hear(0.2);
        assert_eq!(host.parting(), Some(Parting::Gone));

        let mut players = pair(Faction::Meridian, Faction::Windward);
        players[1].rules ^= 1;
        players[1].ready(wish(Faction::Windward, 1));
        talk(&mut players, 0.1);
        talk(&mut players, 0.2);
        assert_eq!(players[0].parting(), Some(Parting::OtherVersion));
    }
}
