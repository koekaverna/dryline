//! A direct connection on a PC: `str0m` speaks WebRTC, a thread of its own
//! moves the datagrams, and [`Peer`] only passes notes to that thread.

mod stun;

#[cfg(test)]
pub use stun::reply as stun_reply;

use std::collections::VecDeque;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use str0m::channel::{ChannelConfig, ChannelId};
use str0m::crypto::{CryptoProvider, Fingerprint, dtls::DtlsCert, from_feature_flags};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceCreds, Input, Output, Rtc, RtcConfig};

use crate::code::{Card, Kind, Place, host_name};
use crate::{
    BYE, CHANNEL, CHANNEL_NAME, GATHERING_REST, MAX_WAITING, Reason, Role, Setup, State, View,
    message,
};

/// Routers forget an unused address after half a minute or more.
const REFRESH: Duration = Duration::from_secs(15);

/// The guest knocks this often while the host has not used the reply yet. Each
/// knock also keeps the guest's router ready to let the host in.
const KNOCKING: Duration = Duration::from_secs(5);

/// Knocks before `str0m` gives an address up: ten minutes of them. It doubles a
/// 128-bit number of milliseconds that many times, so no more than 119.
const KNOCKS: usize = 119;

/// How long the last packets may take to arrive after the link was dropped.
const FAREWELL: Duration = Duration::from_millis(500);

/// How long a reading thread takes to notice that it is no longer needed.
const NOTICE: Duration = Duration::from_secs(1);

/// The longest datagram expected; the protocols keep to about 1200 bytes.
const DATAGRAM: usize = 2048;

/// Two, for a machine with a second network such as a VPN.
const MAX_ADDRESSES: usize = 2;

pub struct Peer {
    role: Role,
    view: Arc<Mutex<View>>,
    worker: Sender<Note>,
}

/// What wakes the thread that runs a connection.
enum Note {
    Datagram {
        socket: usize,
        from: SocketAddr,
        data: Vec<u8>,
    },
    /// A STUN server's address was looked up.
    Server(SocketAddr),
    /// One more address of the other side.
    Found(SocketAddr),
    Accept(Card),
    Send(Vec<u8>),
    Leave,
}

impl Peer {
    pub fn host(setup: Setup) -> Peer {
        Self::start(Role::Host, setup, None)
    }

    pub fn join(setup: Setup, host: Card) -> Peer {
        Self::start(Role::Guest, setup, Some(host))
    }

    fn start(role: Role, setup: Setup, other: Option<Card>) -> Peer {
        let view = Arc::new(Mutex::new(View::new()));
        let (worker, notes) = mpsc::channel();
        let peer = Peer {
            role,
            view: Arc::clone(&view),
            worker: worker.clone(),
        };
        let started = thread::Builder::new()
            .name("player link".to_owned())
            .spawn(move || {
                let guard = Guard(view);
                let reason = Worker::new(role, setup, other, &guard.0, worker, notes)
                    .map_or(Reason::Unavailable, Worker::run);
                look(&guard.0).close(reason);
            });
        if started.is_err() {
            look(&peer.view).close(Reason::Unavailable);
        }
        peer
    }

    pub fn state(&self) -> State {
        look(&self.view).state
    }

    pub fn card(&self) -> Option<(Kind, Card)> {
        let card = look(&self.view).card.clone()?;
        Some((self.role.kind(), card))
    }

    pub fn accept(&self, card: Card) {
        look(&self.view).state = State::Connecting;
        let _ = self.worker.send(Note::Accept(card));
    }

    pub fn send(&self, packet: &[u8]) {
        let mut view = look(&self.view);
        if view.state != State::Open {
            return;
        }
        let note = message(packet).map_or(Note::Leave, Note::Send);
        if matches!(note, Note::Leave) {
            view.close(Reason::Broken);
        }
        let _ = self.worker.send(note);
    }

    pub fn receive(&self) -> Option<Vec<u8>> {
        look(&self.view).take()
    }
}

impl Drop for Peer {
    fn drop(&mut self) {
        let _ = self.worker.send(Note::Leave);
    }
}

fn look(view: &Mutex<View>) -> MutexGuard<'_, View> {
    view.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Lets the game know even if the thread dies.
struct Guard(Arc<Mutex<View>>);

impl Drop for Guard {
    fn drop(&mut self) {
        look(&self.0).close(Reason::Broken);
    }
}

struct Socket {
    socket: Arc<UdpSocket>,
    local: SocketAddr,
    /// Its address as the internet sees it.
    public: Option<SocketAddr>,
}

impl Socket {
    /// Whether a STUN server could still tell us something about it. An address
    /// of the sixth version is public as it is.
    fn is_unknown(&self) -> bool {
        self.local.is_ipv4() && self.public.is_none()
    }
}

struct Worker {
    role: Role,
    setup: Setup,
    view: Arc<Mutex<View>>,
    notes: Receiver<Note>,
    /// For the threads that read and look up names.
    back: Sender<Note>,
    /// Tells the reading threads to stop.
    over: Arc<AtomicBool>,

    sockets: Vec<Socket>,
    servers: Vec<SocketAddr>,
    question: stun::Question,
    next_question: Instant,
    questions: u32,
    /// When the code goes out with what is known by then.
    card_due: Instant,

    crypto: Arc<CryptoProvider>,
    certificate: DtlsCert,
    card: Option<Card>,
    /// The other side, from its code.
    other: Option<Card>,
    /// Where the other side may be: from its code, and names looked up.
    addresses: Vec<SocketAddr>,
    rtc: Rtc,
    /// Whether the other side is known to try as well.
    is_met: bool,
    /// Set once the other side is known and `rtc` runs.
    deadline: Option<(Instant, Reason)>,
    /// Set once encryption has started.
    channel: Option<ChannelId>,
    outbox: VecDeque<Vec<u8>>,
    /// When the other side was last heard from.
    heard: Instant,
}

impl Worker {
    fn new(
        role: Role,
        setup: Setup,
        other: Option<Card>,
        view: &Arc<Mutex<View>>,
        back: Sender<Note>,
        notes: Receiver<Note>,
    ) -> Option<Worker> {
        let now = Instant::now();
        let over = Arc::new(AtomicBool::new(false));
        let sockets = open_sockets(setup.addresses.clone().unwrap_or_else(own_addresses));
        for (index, socket) in sockets.iter().enumerate() {
            let (socket, back, over) =
                (Arc::clone(&socket.socket), back.clone(), Arc::clone(&over));
            in_background(move || read(&socket, index, &back, &over));
        }
        for server in setup.servers.clone() {
            let back = back.clone();
            in_background(move || {
                let found = server.to_socket_addrs().into_iter().flatten();
                for address in found.filter(SocketAddr::is_ipv4).take(1) {
                    let _ = back.send(Note::Server(address));
                }
            });
        }

        let crypto = Arc::new(from_feature_flags());
        let certificate = crypto.dtls_provider.generate_certificate()?;
        let rtc = connection(&crypto, &certificate);

        (!sockets.is_empty()).then_some(Worker {
            role,
            view: Arc::clone(view),
            notes,
            back,
            over,
            sockets,
            servers: Vec::new(),
            question: stun::Question::new(),
            next_question: now,
            questions: 0,
            card_due: now + setup.gathering,
            setup,
            crypto,
            certificate,
            card: None,
            other,
            addresses: Vec::new(),
            rtc,
            is_met: false,
            deadline: None,
            channel: None,
            outbox: VecDeque::new(),
            heard: now,
        })
    }

    fn state(&self) -> State {
        look(&self.view).state
    }

    fn run(mut self) -> Reason {
        let reason = loop {
            if let Err(reason) = self.step() {
                break reason;
            }
        };
        let _ = self.rtc.close();
        let _ = self.pump();
        reason
    }

    /// Does what is due and waits for the next thing to happen.
    fn step(&mut self) -> Result<(), Reason> {
        let now = Instant::now();
        self.finish_card(now);
        let state = self.state();
        let mut next = now + REFRESH;

        if state != State::Open {
            next = next.min(self.ask_servers(now));
            if state == State::Preparing {
                next = next.min(self.card_due);
            }
            if let Some((at, reason)) = self.deadline {
                if now >= at {
                    return Err(reason);
                }
                next = next.min(at);
            }
        } else {
            let lost = self.heard + self.setup.silence;
            if now >= lost {
                return Err(Reason::Lost);
            }
            next = next.min(lost);
        }

        if self.deadline.is_some() {
            self.input(Input::Timeout(now))?;
            self.flush()?;
            next = next.min(self.pump()?);
        }

        let wait = next.saturating_duration_since(Instant::now());
        if let Ok(note) = self.notes.recv_timeout(wait) {
            self.read_note(note)?;
            // Whatever else is there, so that a burst is one round of work.
            while let Ok(note) = self.notes.try_recv() {
                self.read_note(note)?;
            }
        }
        Ok(())
    }

    fn read_note(&mut self, note: Note) -> Result<(), Reason> {
        match note {
            Note::Datagram { socket, from, data } => self.datagram(socket, from, &data)?,
            Note::Server(server) => {
                self.servers.push(server);
                self.next_question = Instant::now();
            }
            Note::Found(address) => {
                self.addresses.push(address);
                add_address(&mut self.rtc, address);
            }
            Note::Accept(card) => {
                if self.other.is_none() {
                    self.other = Some(card);
                    self.is_met = true;
                    self.set_out();
                }
            }
            Note::Send(message) => self.outbox.push_back(message),
            Note::Leave => {
                self.say_goodbye()?;
                return Err(Reason::Left);
            }
        }
        Ok(())
    }

    /// Asks the STUN servers for our address, often at first and then just to
    /// keep it. Returns when to ask again.
    fn ask_servers(&mut self, now: Instant) -> Instant {
        if self.servers.is_empty() {
            return now + REFRESH;
        }
        if now >= self.next_question {
            for socket in self.sockets.iter().filter(|socket| socket.local.is_ipv4()) {
                for server in &self.servers {
                    let _ = socket.socket.send_to(self.question.bytes(), server);
                }
            }
            let hurry = self.state() == State::Preparing;
            let pause = Duration::from_millis(250 << self.questions.min(3));
            self.next_question = now + if hurry { pause } else { REFRESH };
            self.questions += 1;
        }
        self.next_question
    }

    /// Makes our card once our addresses are known, or time is up.
    fn finish_card(&mut self, now: Instant) {
        if self.state() != State::Preparing {
            return;
        }
        let hopeful = !self.setup.servers.is_empty() && self.sockets.iter().any(Socket::is_unknown);
        if hopeful && now < self.card_due {
            return;
        }

        let places = self.sockets.iter().flat_map(|socket| {
            let public = socket.public.map(Place::Public);
            [Some(Place::Local(socket.local)), public]
        });
        let print = self.rtc.direct_api().local_dtls_fingerprint().bytes.clone();
        // It is a SHA-256, always this long.
        let print = print.try_into().unwrap_or_default();
        let card = Card::derived(print, Place::best(places.flatten()));
        self.card = Some(card.clone());

        let mut view = look(&self.view);
        view.card = Some(card);
        view.state = self.role.prepared();
        drop(view);
        self.next_question = now + REFRESH;
        if self.other.is_some() {
            self.set_out();
        }
    }

    /// Starts reaching for the other side, whose card is known by now.
    fn set_out(&mut self) {
        let Some(other) = &self.other else {
            return;
        };
        for place in &other.places {
            match *place {
                Place::Local(address) | Place::Public(address) => self.addresses.push(address),
                Place::Named(name, port) => {
                    let back = self.back.clone();
                    in_background(move || {
                        let found = (host_name(name), port).to_socket_addrs();
                        for address in found.into_iter().flatten() {
                            let _ = back.send(Note::Found(address));
                        }
                    });
                }
            }
        }
        let (patience, reason) = self.role.patience(&self.setup);
        self.deadline = Some((Instant::now() + patience, reason));
        self.reach();
    }

    /// The host has the reply: its first knock says so.
    ///
    /// Until then the guest only kept knocking. The rest of the handshake has
    /// to be done within seconds of making a connection, so a new one takes
    /// over, with the same card.
    fn meet(&mut self) {
        self.is_met = true;
        let (patience, reason) = Role::Host.patience(&self.setup);
        self.deadline = Some((Instant::now() + patience, reason));
        self.reach();
    }

    /// Makes a new connection between the two cards.
    fn reach(&mut self) {
        let (Some(card), Some(other)) = (&self.card, &self.other) else {
            return;
        };
        let mut rtc = connection(&self.crypto, &self.certificate);
        let mut api = rtc.direct_api();
        api.set_local_ice_credentials(credentials(card));
        api.set_remote_ice_credentials(credentials(other));
        api.set_remote_fingerprint(Fingerprint {
            hash_func: "sha-256".to_owned(),
            bytes: other.fingerprint.to_vec(),
        });
        api.set_ice_controlling(self.role == Role::Host);
        for socket in &self.sockets {
            if let Ok(candidate) = Candidate::host(socket.local, Protocol::Udp) {
                rtc.add_local_candidate(candidate);
            }
        }
        for address in &self.addresses {
            add_address(&mut rtc, *address);
        }
        self.rtc = rtc;
        // The host listens from the start; the guest speaks first, as soon as
        // there is a way through.
        if self.role == Role::Host {
            self.start_channel();
        }
    }

    fn start_channel(&mut self) {
        if self.channel.is_some() {
            return;
        }
        let client = self.role == Role::Guest;
        let mut api = self.rtc.direct_api();
        if api.start_dtls(client).is_err() {
            return;
        }
        api.start_sctp(client);
        self.channel = Some(api.create_data_channel(ChannelConfig {
            label: CHANNEL_NAME.to_owned(),
            negotiated: Some(CHANNEL),
            ..Default::default()
        }));
    }

    fn datagram(&mut self, socket: usize, from: SocketAddr, data: &[u8]) -> Result<(), Reason> {
        let now = Instant::now();
        if self.servers.contains(&from) {
            let socket = &mut self.sockets[socket];
            if let Some(public) = self.question.answer(data) {
                if socket.public.is_none() {
                    self.card_due = self.card_due.min(now + GATHERING_REST);
                }
                socket.public.get_or_insert(public);
            }
            return Ok(());
        }
        if self.deadline.is_none() {
            return Ok(());
        }
        let local = self.sockets[socket].local;
        let Ok(received) = Receive::new(Protocol::Udp, from, local, data) else {
            return Ok(());
        };
        let input = Input::Receive(now, received);
        // Anyone can send us anything; only the other side's datagrams count.
        if !self.rtc.accepts(&input) {
            return Ok(());
        }
        self.heard = now;
        if !self.is_met && data.starts_with(&stun::REQUEST) {
            // `accepts` has checked that it knows our password.
            self.meet();
        }
        self.input(input)?;
        self.pump().map(drop)
    }

    fn input(&mut self, input: Input) -> Result<(), Reason> {
        self.rtc.handle_input(input).map_err(|_| Reason::Broken)
    }

    /// Sends what `str0m` has to send and reads what it has to say. Returns
    /// when it wants to be woken.
    fn pump(&mut self) -> Result<Instant, Reason> {
        loop {
            match self.rtc.poll_output().map_err(|_| Reason::Broken)? {
                Output::Timeout(at) => return Ok(at),
                Output::Transmit(datagram) => {
                    let from = |socket: &&Socket| socket.local == datagram.source;
                    if let Some(socket) = self.sockets.iter().find(from) {
                        // Datagrams get lost anyway; the protocols repeat them.
                        let _ = socket
                            .socket
                            .send_to(&datagram.contents, datagram.destination);
                    }
                }
                Output::Event(event) => self.event(event)?,
            }
        }
    }

    fn event(&mut self, event: Event) -> Result<(), Reason> {
        match event {
            Event::IceConnectionStateChange(state) if state.is_connected() => {
                self.start_channel();
            }
            Event::ChannelOpen(..) => {
                self.heard = Instant::now();
                let mut view = look(&self.view);
                if !view.is_closed() {
                    view.state = State::Open;
                }
            }
            Event::ChannelData(data) => {
                let mut view = look(&self.view);
                view.arrived(&data.data);
                if let State::Closed(reason) = view.state {
                    return Err(reason);
                }
            }
            Event::ChannelClose(_) | Event::Closed => return Err(Reason::Left),
            _ => {}
        }
        Ok(())
    }

    /// Hands waiting messages to the channel, as many as it takes.
    fn flush(&mut self) -> Result<(), Reason> {
        let Some(mut channel) = self.channel.and_then(|id| self.rtc.channel(id)) else {
            return Ok(());
        };
        while let Some(message) = self.outbox.front() {
            if !channel.write(true, message).map_err(|_| Reason::Broken)? {
                break;
            }
            self.outbox.pop_front();
        }
        let waiting: usize = self.outbox.iter().map(Vec::len).sum();
        if waiting > MAX_WAITING {
            return Err(Reason::Broken);
        }
        Ok(())
    }

    /// Gives the last messages a moment to arrive, with a goodbye after them.
    fn say_goodbye(&mut self) -> Result<(), Reason> {
        // The game may have dropped the link in any state, even a closed one.
        let Some(id) = self.channel else {
            return Ok(());
        };
        self.outbox.push_back(vec![BYE]);
        let end = Instant::now() + FAREWELL;
        loop {
            let now = Instant::now();
            self.input(Input::Timeout(now))?;
            self.flush()?;
            let next = self.pump()?;
            let left = self.rtc.channel(id).map(|mut it| it.buffered_amount());
            let done = self.outbox.is_empty() && left.unwrap_or(0) == 0;
            if done || now >= end {
                return Ok(());
            }
            let wait = next.min(end).saturating_duration_since(now);
            if let Ok(Note::Datagram { socket, from, data }) = self.notes.recv_timeout(wait) {
                self.datagram(socket, from, &data)?;
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.over.store(true, Ordering::Relaxed);
    }
}

fn connection(crypto: &Arc<CryptoProvider>, certificate: &DtlsCert) -> Rtc {
    let mut config = RtcConfig::new()
        .set_crypto_provider(Arc::clone(crypto))
        .set_dtls_cert(certificate.clone())
        .clear_codecs();
    config.set_max_stun_rto(KNOCKING);
    config.set_max_stun_retransmits(KNOCKS);
    config.build(Instant::now())
}

fn credentials(card: &Card) -> IceCreds {
    IceCreds {
        ufrag: card.name.clone(),
        pass: card.password.clone(),
    }
}

fn add_address(rtc: &mut Rtc, address: SocketAddr) {
    if let Ok(candidate) = Candidate::host(address, Protocol::Udp) {
        rtc.add_remote_candidate(candidate);
    }
}

fn in_background(work: impl FnOnce() + Send + 'static) {
    let _ = thread::Builder::new()
        .name("player link helper".to_owned())
        .spawn(work);
}

/// Passes on every datagram that arrives at a socket.
fn read(socket: &UdpSocket, index: usize, back: &Sender<Note>, over: &AtomicBool) {
    let mut buffer = [0; DATAGRAM];
    while !over.load(Ordering::Relaxed) {
        match socket.recv_from(&mut buffer) {
            Ok((size, from)) => {
                let data = buffer[..size].to_vec();
                let note = Note::Datagram {
                    socket: index,
                    from,
                    data,
                };
                if back.send(note).is_err() {
                    return;
                }
            }
            // Windows reports here that an earlier datagram was not delivered,
            // which says nothing about the next one.
            Err(_) => thread::sleep(Duration::from_millis(1)),
        }
    }
}

fn open_sockets(addresses: Vec<IpAddr>) -> Vec<Socket> {
    let mut sockets: Vec<Socket> = Vec::new();
    for address in addresses {
        // One port for all of them makes a shorter code.
        let shared = sockets.first().map_or(0, |first| first.local.port());
        let opened = UdpSocket::bind((address, shared))
            .or_else(|_| UdpSocket::bind((address, 0)))
            .and_then(|socket| {
                socket.set_read_timeout(Some(NOTICE))?;
                Ok((socket.local_addr()?, socket))
            });
        if let Ok((local, socket)) = opened {
            sockets.push(Socket {
                socket: Arc::new(socket),
                local,
                public: None,
            });
        }
    }
    sockets
}

/// The addresses of this machine that others can use.
///
/// Aiming a UDP socket somewhere sends nothing, but shows which of our addresses
/// the system would use for it. The first target stands for the internet at
/// large; the others find a home network that is hidden behind a VPN or has no
/// way out.
fn own_addresses() -> Vec<IpAddr> {
    const TARGETS: [&str; 7] = [
        "192.0.2.1",
        "192.168.0.1",
        "192.168.1.1",
        "10.0.0.1",
        "172.16.0.1",
        "224.0.0.251",
        "2001:db8::1",
    ];
    let mut found: Vec<IpAddr> = Vec::new();
    for target in TARGETS {
        let sixth = target.contains(':');
        let any = if sixth { "::" } else { "0.0.0.0" };
        let address = UdpSocket::bind((any, 0)).and_then(|socket| {
            socket.connect((target, 9))?;
            socket.local_addr()
        });
        let Ok(address) = address.map(|address| address.ip()) else {
            continue;
        };
        let useful = match address {
            IpAddr::V4(ip) => !ip.is_loopback() && !ip.is_link_local() && !ip.is_unspecified(),
            // Only addresses that work across the internet.
            IpAddr::V6(ip) => ip.segments()[0] & 0xe000 == 0x2000,
        };
        if useful && !found.contains(&address) && (sixth || found.len() < MAX_ADDRESSES) {
            found.push(address);
        }
    }
    if found.is_empty() {
        // No network at all: two games on one machine can still meet.
        found.push(Ipv4Addr::LOCALHOST.into());
    }
    found
}
