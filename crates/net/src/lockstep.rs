//! Keeps two machines on the same match by exchanging nothing but orders.
//!
//! Time is cut into turns, one per tick. A turn holds everything its player ordered
//! for that tick, mostly nothing, and a tick is played once the turns of both players
//! are there. Each side sends its turns a few ticks early, so that they arrive in time.
//! How early is its own business: turns are numbered without gaps, so sending more or
//! fewer of them in advance never loses or repeats one.

use std::collections::VecDeque;

use dryline_sim::wire::{self, MAX_COMMANDS, Reader};
use dryline_sim::{Command, PlayerId, TICK_HZ};

/// The world is compared every so many ticks.
pub const COMPARED_EVERY: u64 = TICK_HZ as u64;
/// Longest packet either side sends or accepts, in bytes.
pub const MAX_PACKET: usize = 8 * 1024;
/// How many ticks ahead orders are given.
const DELAY: std::ops::RangeInclusive<u32> = 2..=20;
/// Until the link has been measured.
const FIRST_DELAY: u32 = 4;
/// Ticks to spare beyond the time a packet takes.
const SPARE: u32 = 2;
/// Seconds between a reply and the next measurement.
const PING_EVERY: f64 = 0.25;
/// Measurements that count, some eight seconds' worth.
const SAMPLES: usize = 32;
/// Seconds a shorter delay has to look sufficient before it is tried.
const EASE: f64 = 2.0;
/// Room for everything in a packet but the orders.
const HEADER: usize = 16;

const TURN: u8 = 0;
const DIGEST: u8 = 1;
const PING: u8 = 2;
const PONG: u8 = 3;

/// Why a match cannot go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The two worlds were no longer the same at this tick.
    Diverged { tick: u64 },
    /// The other side sent something no honest copy of the game would.
    BadPacket,
}

/// One side of a match. It has no clock: `now` is in seconds from any fixed moment.
#[derive(Debug)]
pub struct Duel {
    local: PlayerId,
    /// The next tick to play.
    tick: u64,
    delay: u32,
    /// Orders that have not found a turn yet.
    orders: VecDeque<Command>,
    /// Own turns from `tick` on, and the number of the next one to make.
    ours: VecDeque<Vec<Command>>,
    made: u64,
    /// The other side's turns from `tick` on, and the number of the next one to come.
    theirs: VecDeque<Vec<Command>>,
    received: u64,
    /// The tick the other side was about to play, as of its last turn to arrive.
    their_tick: u64,
    outbox: Vec<Vec<u8>>,
    our_digests: VecDeque<(u64, u64)>,
    their_digests: VecDeque<(u64, u64)>,
    link: Link,
    now: Option<f64>,
    stuck: bool,
    stuck_since: Option<f64>,
    fault: Option<Fault>,
}

/// Round trips, measured one at a time.
#[derive(Debug, Default)]
struct Link {
    trips: VecDeque<f64>,
    /// The number of the latest ping, and when it left if the reply is still out.
    number: u64,
    sent: Option<f64>,
    next: f64,
    /// A ping to be answered, and when it came.
    asked: Option<(u64, f64)>,
    /// Since when a shorter delay would have done.
    easy_since: Option<f64>,
}

impl Link {
    fn sorted(&self) -> Vec<f64> {
        let mut trips: Vec<f64> = self.trips.iter().copied().collect();
        trips.sort_by(f64::total_cmp);
        trips
    }

    fn quickest(&self) -> f64 {
        self.trips.iter().copied().reduce(f64::min).unwrap_or(0.0)
    }

    /// The delay that gets turns across in time, all but the odd hiccup.
    fn wanted(&self) -> u32 {
        let trips = self.sorted();
        let Some(slow) = trips.get(trips.len() * 9 / 10) else {
            return FIRST_DELAY;
        };
        // Whatever comes on top of the quickest trip may all have been on our way.
        let way = slow - trips[0] / 2.0;
        let ticks = (way * f64::from(TICK_HZ)).ceil() as u32;
        ticks
            .saturating_add(SPARE)
            .clamp(*DELAY.start(), *DELAY.end())
    }
}

impl Duel {
    /// A new match at tick 0, with nothing left over from an earlier one.
    pub fn new(local: PlayerId) -> Self {
        Self {
            local,
            tick: 0,
            delay: FIRST_DELAY,
            orders: VecDeque::new(),
            ours: VecDeque::new(),
            made: 0,
            theirs: VecDeque::new(),
            received: 0,
            their_tick: 0,
            outbox: Vec::new(),
            our_digests: VecDeque::new(),
            their_digests: VecDeque::new(),
            link: Link::default(),
            now: None,
            stuck: false,
            stuck_since: None,
            fault: None,
        }
    }

    /// Queues orders of the local player for the earliest free turn. They come back out
    /// of `advance` when their tick has come. Anything the other side would refuse to
    /// read is dropped here, so that both play the same.
    pub fn order(&mut self, commands: Vec<Command>) {
        let sound = |c: &Command| wire::decode(&wire::encode(std::slice::from_ref(c))).is_some();
        self.orders.extend(commands.into_iter().filter(sound));
    }

    /// Takes in a packet from the other side, in the order they were sent.
    pub fn receive(&mut self, packet: &[u8], now: f64) {
        self.hear(now);
        if self.fault.is_none() && self.read(packet, now).is_none() {
            self.fault = Some(Fault::BadPacket);
        }
    }

    /// Packets for the other side, to be sent reliably and in order. Call it every frame,
    /// also while waiting.
    pub fn outgoing(&mut self, now: f64) -> Vec<Vec<u8>> {
        self.hear(now);
        if self.fault.is_none() {
            self.make_turns();
            if let Some((number, came)) = self.link.asked.take() {
                let held = ((now - came).max(0.0) * 1000.0).round() as u64;
                self.send(PONG, &[number, held]);
            }
            if self.link.sent.is_none() && now >= self.link.next {
                self.link.number += 1;
                self.link.sent = Some(now);
                self.send(PING, &[self.link.number]);
            }
        }
        std::mem::take(&mut self.outbox)
    }

    /// The orders of the next tick, the same on both sides, to be given to the world.
    /// `None` while the other side's are not here, or after a fault.
    pub fn advance(&mut self) -> Option<Vec<(PlayerId, Command)>> {
        if self.fault.is_some() {
            return None;
        }
        self.make_turns();
        let Some(theirs) = self.theirs.pop_front() else {
            self.stuck = true;
            self.stuck_since = self.stuck_since.or(self.now);
            return None;
        };
        self.stuck = false;
        self.stuck_since = None;
        let ours = self.ours.pop_front().unwrap_or_default();
        self.tick += 1;
        self.make_turns();
        let other = PlayerId(1 - self.local.0);
        let mut all: Vec<_> = ours.into_iter().map(|c| (self.local, c)).collect();
        all.extend(theirs.into_iter().map(|c| (other, c)));
        all.sort_by_key(|&(player, _)| player);
        Some(all)
    }

    /// To be called after every tick with the world's new tick number and its digest.
    pub fn stepped(&mut self, tick: u64, digest: impl FnOnce() -> u64) {
        if self.fault.is_some() || !tick.is_multiple_of(COMPARED_EVERY) {
            return;
        }
        let digest = digest();
        self.our_digests.push_back((tick, digest));
        self.send(DIGEST, &[tick, digest]);
        self.compare();
    }

    /// Seconds the match has been standing still for want of the other side.
    pub fn waiting(&self, now: f64) -> f64 {
        self.stuck_since.map_or(0.0, |since| (now - since).max(0.0))
    }

    /// How many ticks ahead the local player's orders are given at the moment.
    pub fn delay(&self) -> u32 {
        self.delay
    }

    /// The usual round trip in seconds.
    pub fn ping(&self) -> Option<f64> {
        let trips = self.link.sorted();
        trips.get(trips.len() / 2).copied()
    }

    /// Ticks this side has fallen behind the other and can make up for at once. Run an
    /// extra tick now and then while it is not zero, or the other side has to wait.
    pub fn surplus(&self) -> u32 {
        // Never overrate the lead, or the two sides chase each other: count the quickest
        // trip only, and our current tick as if it were over.
        let way = self.link.quickest() / 2.0 * f64::from(TICK_HZ);
        let lead = self.their_tick as f64 + way - (self.tick + 1) as f64;
        let ready = self.theirs.len().saturating_sub(1);
        (lead.max(0.0) as u32).min(ready as u32)
    }

    pub fn fault(&self) -> Option<Fault> {
        self.fault
    }

    fn hear(&mut self, now: f64) {
        self.now = Some(now);
        if self.stuck && self.stuck_since.is_none() {
            self.stuck_since = Some(now);
        }
    }

    /// Makes own turns up to the current delay. A longer delay means several at once, a
    /// shorter one a pause.
    fn make_turns(&mut self) {
        while self.made < self.tick + u64::from(self.delay) {
            let mut turn = Vec::new();
            let mut bytes = Vec::new();
            while let Some(next) = self.orders.front()
                && turn.len() < MAX_COMMANDS
            {
                let more = wire::encode(std::slice::from_ref(next));
                if !turn.is_empty() && bytes.len() + more.len() > MAX_PACKET - HEADER {
                    break;
                }
                bytes.extend(more);
                turn.extend(self.orders.pop_front());
            }
            self.send(TURN, &[self.made, self.made - self.tick]);
            if let Some(packet) = self.outbox.last_mut() {
                packet.extend(bytes);
            }
            self.ours.push_back(turn);
            self.made += 1;
        }
    }

    fn send(&mut self, tag: u8, numbers: &[u64]) {
        let mut packet = vec![tag];
        for &n in numbers {
            wire::put(&mut packet, n);
        }
        self.outbox.push(packet);
    }

    /// `None` if there is anything wrong with the packet.
    fn read(&mut self, packet: &[u8], now: f64) -> Option<()> {
        if packet.len() > MAX_PACKET {
            return None;
        }
        let from = &mut Reader::new(packet);
        match from.byte()? {
            TURN => {
                let (number, ahead) = (from.number()?, from.number()?);
                let tick = number.checked_sub(ahead)?;
                // Nobody can have played a tick before our turn for it was made.
                let possible = number == self.received
                    && ahead < u64::from(*DELAY.end())
                    && (self.their_tick..=self.made).contains(&tick);
                if !possible {
                    return None;
                }
                self.theirs.push_back(wire::decode(from.rest())?);
                self.received += 1;
                self.their_tick = tick;
                return Some(());
            }
            DIGEST => {
                let (tick, digest) = (from.number()?, from.number()?);
                self.their_digests.push_back((tick, digest));
                self.compare();
                // They cannot be many comparisons ahead of us.
                if self.their_digests.len() > 2 + *DELAY.end() as usize {
                    return None;
                }
            }
            PING => {
                let number = from.number()?;
                if self.link.asked.replace((number, now)).is_some() {
                    return None;
                }
            }
            PONG => {
                let (number, held) = (from.number()?, from.number()?);
                let sent = self.link.sent.take()?;
                if number != self.link.number {
                    return None;
                }
                self.measured((now - sent - held as f64 / 1000.0).max(0.0), now);
            }
            _ => return None,
        }
        from.is_empty().then_some(())
    }

    fn measured(&mut self, trip: f64, now: f64) {
        let link = &mut self.link;
        link.next = now + PING_EVERY;
        if link.trips.len() == SAMPLES {
            link.trips.pop_front();
        }
        link.trips.push_back(trip);
        // Longer at once, shorter only step by step.
        let wanted = link.wanted();
        if wanted >= self.delay {
            self.delay = wanted;
            link.easy_since = None;
        } else if now - *link.easy_since.get_or_insert(now) >= EASE {
            self.delay -= 1;
            link.easy_since = Some(now);
        }
    }

    fn compare(&mut self) {
        while let (Some(&ours), Some(&theirs)) =
            (self.our_digests.front(), self.their_digests.front())
        {
            if ours != theirs {
                self.fault = Some(if ours.0 == theirs.0 {
                    Fault::Diverged { tick: ours.0 }
                } else {
                    Fault::BadPacket
                });
                return;
            }
            self.our_digests.pop_front();
            self.their_digests.pop_front();
        }
    }
}

#[cfg(test)]
#[path = "tests/lockstep.rs"]
mod tests;
