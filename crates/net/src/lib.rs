//! Playing against another person: one direct connection between two players, with no
//! server of ours, and [`lockstep`], which keeps both on the same match over it.
//!
//! The host's [`Link`] makes an invitation, a short text code. The guest pastes
//! it and gets a reply code to send back. Once the host has pasted the reply,
//! the two machines talk to each other directly. A PC and a browser can meet:
//! both speak WebRTC, on a PC through `str0m`, in a browser through its own
//! `RTCPeerConnection`.
//!
//! The only outside help is a public STUN server, which tells a machine its own
//! address as the internet sees it. Without one a local network still works.

mod code;
pub mod lockstep;
#[cfg(not(target_arch = "wasm32"))]
mod native;
mod pair;
#[cfg(any(test, target_arch = "wasm32"))]
mod sdp;
#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(not(target_arch = "wasm32"))]
use native as direct;
#[cfg(target_arch = "wasm32")]
use web as direct;

use std::collections::VecDeque;
use std::fmt;
use std::time::Duration;

pub use code::CodeError;
pub use lockstep::{Duel, Fault};
use code::{Card, Kind};

/// Public servers asked for our own address; any one of them is enough.
pub const STUN_SERVERS: [&str; 2] = ["stun.l.google.com:19302", "stun.cloudflare.com:3478"];

/// The longest packet [`Link::send`] takes, in bytes. WebRTC guarantees no more
/// than 64 KiB for a message, and ours carry a byte of their own.
pub const MAX_PACKET: usize = 60 * 1024;

/// How long a code may take to prepare before it goes out with whatever
/// addresses are known.
const GATHERING: Duration = Duration::from_secs(4);

/// How much longer to look for more addresses once a public one is known.
const GATHERING_REST: Duration = Duration::from_millis(400);

/// How long a reply code stays good: the guest keeps its router's door open
/// for the host this long.
pub const REPLY_LASTS: Duration = Duration::from_mins(9);

/// How long both sides try once the host has the reply. The guest is knocking
/// already, so a connection that can work at all takes a second or two.
pub const CONNECTING: Duration = Duration::from_secs(40);

/// Silence after which an open connection counts as lost. A browser takes up to
/// ten seconds longer, the time it needs to call it silence.
pub const SILENCE: Duration = Duration::from_secs(15);

/// Received data that the game has not collected yet; more than this is abuse.
const MAX_WAITING: usize = 32 * 1024 * 1024;

/// The data channel's number, agreed in advance by both sides.
const CHANNEL: u16 = 1;
const CHANNEL_NAME: &str = "dryline";

/// First byte of every message on the channel.
const DATA: u8 = 0;
const BYE: u8 = 1;

/// Where a connection stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Finding out our own addresses; there is no code yet.
    Preparing,
    /// The invitation is ready and the host waits for [`Link::accept`].
    WaitingForReply,
    /// Trying to reach the other player. A guest stays here from the moment its
    /// reply is ready until the host has pasted it.
    Connecting,
    /// Packets flow both ways.
    Open,
    /// Over for good; packets that arrived earlier can still be received.
    Closed(Reason),
}

/// Why a connection ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The other player closed the connection.
    Left,
    /// An open connection fell silent for [`SILENCE`].
    Lost,
    /// The two machines could not reach each other: a network that does not
    /// allow direct connections, or a player who is no longer there.
    Unreachable,
    /// The host did not use the reply within [`REPLY_LASTS`].
    Expired,
    /// This machine or browser cannot make direct connections at all.
    Unavailable,
    /// Something that should not happen: a packet over [`MAX_PACKET`], a flood
    /// of data, or an error in the connection itself.
    Broken,
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Reason::Left => "the other player left",
            Reason::Lost => "the connection was lost",
            Reason::Unreachable => "the other player could not be reached",
            Reason::Expired => "the reply was not used in time",
            Reason::Unavailable => "direct connections are not available here",
            Reason::Broken => "the connection broke",
        })
    }
}

/// One direct connection to another player.
///
/// No call ever blocks; poll it once a frame. Dropping it ends the connection
/// and the other side sees [`Reason::Left`].
pub struct Link(Inner);

enum Inner {
    Direct(direct::Peer),
    Memory(pair::End),
}

impl Link {
    /// Starts preparing an invitation; [`Link::code`] returns it when ready.
    pub fn host() -> Link {
        Link(Inner::Direct(direct::Peer::host(Setup::default())))
    }

    /// Answers an invitation; [`Link::code`] returns the reply when ready.
    pub fn join(invitation: &str) -> Result<Link, CodeError> {
        Self::join_with(Setup::default(), invitation)
    }

    fn join_with(setup: Setup, invitation: &str) -> Result<Link, CodeError> {
        let host = Card::read(invitation, Kind::Invitation)?;
        Ok(Link(Inner::Direct(direct::Peer::join(setup, host))))
    }

    /// Two connected ends in memory, for tests of the layers above.
    pub fn pair() -> (Link, Link) {
        let (a, b) = pair::End::pair();
        (Link(Inner::Memory(a)), Link(Inner::Memory(b)))
    }

    /// The code to send to the other player, or `None` while it is prepared.
    pub fn code(&self) -> Option<String> {
        match &self.0 {
            Inner::Direct(peer) => peer.card().map(|(kind, card)| card.write(kind)),
            Inner::Memory(_) => None,
        }
    }

    /// Gives the host the guest's reply. After an error the link is unchanged
    /// and still waits for the right one.
    pub fn accept(&mut self, reply: &str) -> Result<(), CodeError> {
        let Inner::Direct(peer) = &self.0 else {
            return Err(CodeError::NotWaiting);
        };
        if peer.state() != State::WaitingForReply {
            return Err(CodeError::NotWaiting);
        }
        let own = peer.card().map(|(_, card)| card.fingerprint);
        if own.is_some() && Card::fingerprint_in(reply) == own {
            return Err(CodeError::OwnCode);
        }
        peer.accept(Card::read(reply, Kind::Reply)?);
        Ok(())
    }

    pub fn state(&self) -> State {
        match &self.0 {
            Inner::Direct(peer) => peer.state(),
            Inner::Memory(end) => end.state(),
        }
    }

    /// Sends one packet of at most [`MAX_PACKET`] bytes. Packets arrive whole
    /// and in order. Does nothing unless the link is [`State::Open`].
    pub fn send(&mut self, packet: &[u8]) {
        match &self.0 {
            Inner::Direct(peer) => peer.send(packet),
            Inner::Memory(end) => end.send(packet),
        }
    }

    /// The next packet from the other player, if one has arrived.
    pub fn receive(&mut self) -> Option<Vec<u8>> {
        match &self.0 {
            Inner::Direct(peer) => peer.receive(),
            Inner::Memory(end) => end.receive(),
        }
    }
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The code lets anyone who reads it join, so it stays out of logs.
        f.debug_struct("Link")
            .field("state", &self.state())
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    Host,
    Guest,
}

impl Role {
    fn kind(self) -> Kind {
        match self {
            Role::Host => Kind::Invitation,
            Role::Guest => Kind::Reply,
        }
    }

    /// The state that follows [`State::Preparing`].
    fn prepared(self) -> State {
        match self {
            Role::Host => State::WaitingForReply,
            Role::Guest => State::Connecting,
        }
    }

    /// How long this side may stay in [`State::Connecting`], and what it means
    /// when nothing came of it.
    fn patience(self, setup: &Setup) -> (Duration, Reason) {
        match self {
            Role::Host => (setup.connecting, Reason::Unreachable),
            Role::Guest => (setup.reply_lasts, Reason::Expired),
        }
    }
}

/// What a connection depends on; tests change it.
#[derive(Clone)]
struct Setup {
    /// STUN servers as `host:port`.
    servers: Vec<String>,
    /// Our own addresses, or `None` to look them up.
    #[cfg(not(target_arch = "wasm32"))]
    addresses: Option<Vec<std::net::IpAddr>>,
    gathering: Duration,
    connecting: Duration,
    reply_lasts: Duration,
    silence: Duration,
}

impl Default for Setup {
    fn default() -> Setup {
        Setup {
            servers: STUN_SERVERS.map(str::to_owned).to_vec(),
            #[cfg(not(target_arch = "wasm32"))]
            addresses: None,
            gathering: GATHERING,
            connecting: CONNECTING,
            reply_lasts: REPLY_LASTS,
            silence: SILENCE,
        }
    }
}

/// What the game sees of a direct connection.
struct View {
    state: State,
    card: Option<Card>,
    inbox: VecDeque<Vec<u8>>,
    waiting: usize,
}

impl View {
    fn new() -> View {
        View {
            state: State::Preparing,
            card: None,
            inbox: VecDeque::new(),
            waiting: 0,
        }
    }

    fn is_closed(&self) -> bool {
        matches!(self.state, State::Closed(_))
    }

    /// The first reason stays.
    fn close(&mut self, reason: Reason) {
        if !self.is_closed() {
            self.state = State::Closed(reason);
        }
    }

    /// Takes one message off the channel.
    fn arrived(&mut self, message: &[u8]) {
        match message.split_first() {
            Some((&DATA, packet)) if self.state == State::Open => {
                self.waiting += packet.len();
                self.inbox.push_back(packet.to_vec());
                if packet.len() > MAX_PACKET || self.waiting > MAX_WAITING {
                    self.close(Reason::Broken);
                }
            }
            Some((&BYE, _)) => self.close(Reason::Left),
            _ => {}
        }
    }

    fn take(&mut self) -> Option<Vec<u8>> {
        let packet = self.inbox.pop_front()?;
        self.waiting -= packet.len();
        Some(packet)
    }
}

/// A packet as it goes on the channel, or `None` if it is too long.
fn message(packet: &[u8]) -> Option<Vec<u8>> {
    if packet.len() > MAX_PACKET {
        return None;
    }
    let mut message = Vec::with_capacity(packet.len() + 1);
    message.push(DATA);
    message.extend_from_slice(packet);
    Some(message)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests;
