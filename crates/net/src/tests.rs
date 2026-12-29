use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use super::code::{Card, CodeError, Kind, Place};
use super::*;

const LOOPBACK: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// A small repeatable source of numbers.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut value = self.0;
        value = (value ^ value >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        value = (value ^ value >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
        value ^ value >> 31
    }

    fn fingerprint(&mut self) -> [u8; 32] {
        std::array::from_fn(|_| self.roll() as u8)
    }
}

fn at(text: &str) -> SocketAddr {
    text.parse().unwrap()
}

fn pc() -> Card {
    let places = vec![
        Place::Local(at("192.168.1.23:51234")),
        Place::Public(at("203.0.113.77:51234")),
    ];
    Card::derived(Dice(1).fingerprint(), places)
}

fn browser() -> Card {
    let places = vec![
        Place::Named(0x1234_5678_9abc_4def_8123_4567_89ab_cdef, 50000),
        Place::Public(at("203.0.113.77:50000")),
        Place::Public(at("[2001:4860::1234]:50001")),
    ];
    Card::new(
        Dice(2).fingerprint(),
        "aB3+",
        "0123456789abcdefABCDEF/+",
        places,
    )
    .unwrap()
}

#[test]
fn codes_survive_the_trip() {
    let firefox = Card::new(
        [0xff; 32],
        "12345678",
        "0123456789abcdef0123456789abcdef",
        vec![],
    );
    for card in [
        pc(),
        browser(),
        firefox.unwrap(),
        Card::derived([0; 32], vec![]),
    ] {
        for kind in [Kind::Invitation, Kind::Reply] {
            let code = card.write(kind);
            assert!(code.bytes().all(|byte| byte.is_ascii_alphanumeric()));
            assert_eq!(Card::read(&code, kind).as_ref(), Ok(&card));
        }
    }
    println!("PC code: {}", pc().write(Kind::Invitation));
    println!("browser code: {}", browser().write(Kind::Invitation));
    assert_eq!(pc().write(Kind::Invitation).len(), 68);
    assert!(browser().write(Kind::Invitation).len() <= 160);
}

#[test]
fn chat_programs_do_no_harm() {
    let card = pc();
    let code = card.write(Kind::Invitation);
    let (start, end) = code.split_at(30);
    for text in [
        format!("  {code}\n"),
        format!("«{code}»"),
        format!("\"{code}\"."),
        format!("`{code}`"),
        format!("\u{feff}{start}\r\n{end}\u{200b}"),
        format!("{start} {end}"),
        format!("Вот приглашение: {code} жду!"),
        format!("[12:03] Friend: {code}\nJoin me"),
    ] {
        assert_eq!(
            Card::read(&text, Kind::Invitation).as_ref(),
            Ok(&card),
            "{text}"
        );
    }
}

#[test]
fn every_wrong_code_has_its_error() {
    let invitation = pc().write(Kind::Invitation);
    let reply = browser().write(Kind::Reply);
    let read = |text: &str| Card::read(text, Kind::Invitation).unwrap_err();

    assert_eq!(read(""), CodeError::Empty);
    assert_eq!(read(" \n\u{200b}\"\""), CodeError::Empty);
    assert_eq!(read("hello"), CodeError::Foreign);
    assert_eq!(read("https://example.com/Dr/Ab"), CodeError::Foreign);
    assert_eq!(read("Drive to the shop"), CodeError::Foreign);
    assert_eq!(read(&invitation[1..]), CodeError::Foreign);
    for length in 3..invitation.len() {
        assert_eq!(
            read(&invitation[..length]),
            CodeError::Truncated,
            "{length}"
        );
    }
    assert_eq!(read(&format!("{invitation}x")), CodeError::Damaged);
    assert_eq!(read(&reply), CodeError::NotAnInvitation);
    assert_eq!(
        Card::read(&invitation, Kind::Reply),
        Err(CodeError::NotAReply)
    );
    let later = invitation.replacen("DrA", "DrC", 1);
    assert_eq!(read(&later), CodeError::OtherVersion);
    // The letter alone does not turn an invitation into a reply.
    let forged = invitation.replacen("DrA", "DrB", 1);
    assert_eq!(read(&forged), CodeError::Damaged);
}

#[test]
fn one_wrong_character_is_noticed() {
    let code = browser().write(Kind::Invitation);
    for index in 0..code.len() {
        for letter in ["2", "x", "Z", "0"] {
            let mut other = code.clone();
            other.replace_range(index..=index, letter);
            if other != code {
                assert!(Card::read(&other, Kind::Invitation).is_err(), "{other}");
            }
        }
    }
}

#[test]
fn garbage_never_panics() {
    let mut dice = Dice(3);
    let letters: Vec<char> = "DrAB123456789CEFGHabcdefz0OIl .\n\"«я€\u{200b}😀"
        .chars()
        .collect();
    let good = browser().write(Kind::Invitation);
    for _ in 0..20_000 {
        let length = dice.roll() as usize % 200;
        let mut text: String = (0..length)
            .map(|_| letters[dice.roll() as usize % letters.len()])
            .collect();
        text.insert_str(0, ["", "DrA", "DrB", "DrZ"][dice.roll() as usize % 4]);
        let _ = Card::read(&text, Kind::Invitation);

        let mut text: Vec<char> = good.chars().collect();
        for _ in 0..1 + dice.roll() % 4 {
            let index = dice.roll() as usize % text.len();
            text[index] = letters[dice.roll() as usize % letters.len()];
        }
        let _ = Card::read(&text.iter().collect::<String>(), Kind::Reply);
    }
    // Right checksums around contents that make no sense.
    for _ in 0..20_000 {
        let size = dice.roll() as usize % 120;
        let bytes: Vec<u8> = (0..size).map(|_| dice.roll() as u8).collect();
        let _ = Card::read(&code::sealed(&bytes), Kind::Invitation);
    }
}

#[test]
fn useless_addresses_are_left_out() {
    let sent = Card::derived(
        [7; 32],
        vec![
            Place::Local(at("0.0.0.0:5000")),
            Place::Local(at("224.0.0.1:5000")),
            Place::Local(at("169.254.3.4:5000")),
            Place::Local(at("10.0.0.5:0")),
            Place::Local(at("[fe80::1]:5000")),
            Place::Local(at("10.0.0.5:5000")),
        ],
    );
    let read = Card::read(&sent.write(Kind::Reply), Kind::Reply).unwrap();
    assert_eq!(read.places, [Place::Local(at("10.0.0.5:5000"))]);

    let many = [
        Place::Named(1, 1000),
        Place::Named(1, 1000),
        Place::Local(at("10.0.0.5:5000")),
        Place::Local(at("10.0.0.6:5000")),
        Place::Public(at("10.0.0.5:5000")),
        Place::Public(at("203.0.113.1:5000")),
        Place::Public(at("203.0.113.1:5001")),
        Place::Local(at("[2001:4860::1]:5000")),
        Place::Public(at("[2001:4860::2]:5000")),
    ];
    assert_eq!(Place::best(many), [many[0], many[2], many[5], many[7]]);
}

#[test]
fn browsers_describe_themselves() {
    let chrome = "v=0\r\no=- 46117317 2 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\n\
        a=group:BUNDLE 0\r\nm=application 50000 UDP/DTLS/SCTP webrtc-datachannel\r\n\
        c=IN IP4 203.0.113.77\r\n\
        a=candidate:1 1 udp 2113937151 12345678-9abc-4def-8123-456789abcdef.local 50000 typ host generation 0 network-cost 999\r\n\
        a=candidate:2 1 udp 1677729535 203.0.113.77 50000 typ srflx raddr 0.0.0.0 rport 0 generation 0\r\n\
        a=candidate:3 1 tcp 1518280447 192.168.1.5 9 typ host tcptype active\r\n\
        a=candidate:4 2 udp 1518280447 192.168.1.5 9 typ host\r\n\
        a=ice-ufrag:aB3+\r\na=ice-pwd:0123456789abcdefABCDEF/+\r\na=ice-options:trickle\r\n\
        a=fingerprint:sha-256 00:01:02:03:04:05:06:07:08:09:0A:0B:0C:0D:0E:0F:10:11:12:13:14:15:16:17:18:19:1A:1B:1C:1D:1E:1F\r\n\
        a=setup:actpass\r\na=mid:0\r\na=sctp-port:5000\r\na=max-message-size:262144\r\n";
    let card = sdp::read(chrome).unwrap();
    assert_eq!(card.fingerprint, std::array::from_fn(|index| index as u8));
    assert_eq!(card.name, "aB3+");
    assert_eq!(card.places, browser().places[..2]);

    // What we tell a browser is what it would say itself.
    for card in [card, pc(), browser()] {
        let again = sdp::read(&sdp::describe(&card, Role::Host)).unwrap();
        assert_eq!(again, card);
    }
    assert_eq!(sdp::read(""), None);
    assert_eq!(sdp::read("a=fingerprint:sha-256 00:zz"), None);
    let (first, second) = (sdp::candidates(&pc(), 0), sdp::candidates(&pc(), 1));
    assert!(first.iter().zip(&second).all(|(a, b)| a != b));
}

#[test]
fn a_pair_in_memory() {
    let (mut a, mut b) = Link::pair();
    assert_eq!((a.state(), b.state()), (State::Open, State::Open));
    assert_eq!(a.code(), None);
    assert_eq!(a.accept("x"), Err(CodeError::NotWaiting));
    a.send(b"one");
    a.send(b"");
    b.send(b"back");
    assert_eq!(a.receive().as_deref(), Some(&b"back"[..]));
    drop(a);
    assert_eq!(b.state(), State::Closed(Reason::Left));
    b.send(b"nobody hears");
    assert_eq!(b.receive().as_deref(), Some(&b"one"[..]));
    assert_eq!(b.receive().as_deref(), Some(&b""[..]));
    assert_eq!(b.receive(), None);

    let (mut a, b) = Link::pair();
    a.send(&vec![0; MAX_PACKET + 1]);
    assert_eq!(a.state(), State::Closed(Reason::Broken));
    assert_eq!(b.state(), State::Closed(Reason::Left));
}

fn alone() -> Setup {
    Setup {
        servers: Vec::new(),
        addresses: Some(vec![LOOPBACK.into()]),
        ..Setup::default()
    }
}

fn host(setup: Setup) -> Link {
    Link(Inner::Direct(direct::Peer::host(setup)))
}

fn wait<T>(what: &str, seconds: u64, mut check: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(found) = check() {
            return found;
        }
        assert!(Instant::now() < end, "waited too long for {what}");
        thread::sleep(Duration::from_millis(2));
    }
}

fn code(link: &Link) -> String {
    wait("a code", 20, || link.code())
}

fn wait_for(link: &Link, state: State, seconds: u64) {
    wait(&format!("{state:?}"), seconds, || {
        let now = link.state();
        let over = matches!(now, State::Closed(_)) && now != state;
        assert!(!over, "{now:?} instead of {state:?}");
        (now == state).then_some(())
    });
}

fn receive(link: &mut Link) -> Vec<u8> {
    wait("a packet", 20, || link.receive())
}

fn connect(setup: Setup) -> (Link, Link) {
    let mut a = host(setup.clone());
    let b = Link::join_with(setup, &code(&a)).unwrap();
    a.accept(&code(&b)).unwrap();
    wait_for(&a, State::Open, 20);
    wait_for(&b, State::Open, 20);
    (a, b)
}

#[test]
fn links_can_live_in_the_engine() {
    fn check<T: Send + Sync + 'static>() {}
    check::<Link>();
}

#[test]
fn two_machines_meet() {
    let mut a = host(alone());
    assert_eq!(a.state(), State::Preparing);
    let invitation = code(&a);
    assert_eq!(a.state(), State::WaitingForReply);

    let b = Link::join_with(alone(), &invitation).unwrap();
    let reply = code(&b);
    assert_eq!(b.state(), State::Connecting);
    println!("invitation {invitation}, reply {reply}");

    assert_eq!(a.accept(&invitation), Err(CodeError::OwnCode));
    let stranger = pc().write(Kind::Invitation);
    assert_eq!(a.accept(&stranger), Err(CodeError::NotAReply));
    assert_eq!(a.accept(&reply[..20]), Err(CodeError::Truncated));
    assert_eq!(a.state(), State::WaitingForReply);

    let start = Instant::now();
    a.accept(&reply).unwrap();
    assert_eq!(a.state(), State::Connecting);
    wait_for(&a, State::Open, 20);
    wait_for(&b, State::Open, 20);
    println!("open after {:?}", start.elapsed());
    assert_eq!(a.accept(&reply), Err(CodeError::NotWaiting));
    let (mut a, mut b) = (a, b);

    // Whole, in order, both ways at once, of every size.
    let packet = |index: usize| vec![index as u8; index * 37 % 3000];
    for index in 0..500 {
        a.send(&packet(index));
        b.send(&packet(index + 1));
    }
    let big: Vec<u8> = (0..MAX_PACKET).map(|index| (index * 7) as u8).collect();
    for _ in 0..8 {
        a.send(&big);
    }
    for index in 0..500 {
        assert_eq!(receive(&mut b), packet(index));
        assert_eq!(receive(&mut a), packet(index + 1));
    }
    for _ in 0..8 {
        assert!(receive(&mut b) == big);
    }

    // The way a game uses it: a small packet each way and back.
    let mut trips = Vec::new();
    for _ in 0..50 {
        let start = Instant::now();
        a.send(b"tick");
        wait("a tick", 5, || b.receive());
        b.send(b"tock");
        wait("a tock", 5, || a.receive());
        trips.push(start.elapsed());
        thread::sleep(Duration::from_millis(5));
    }
    trips.sort();
    println!(
        "there and back: median {:?}, worst {:?}",
        trips[25], trips[49]
    );

    // The last words arrive before the goodbye.
    a.send(b"last words");
    drop(a);
    wait_for(&b, State::Closed(Reason::Left), 5);
    assert_eq!(b.receive().as_deref(), Some(&b"last words"[..]));
    assert_eq!(b.receive(), None);
}

#[test]
fn the_guest_can_leave_too() {
    let (a, b) = connect(alone());
    drop(b);
    wait_for(&a, State::Closed(Reason::Left), 5);
}

#[test]
fn a_packet_too_long_ends_the_link() {
    let (mut a, b) = connect(alone());
    a.send(&vec![0; MAX_PACKET + 1]);
    assert_eq!(a.state(), State::Closed(Reason::Broken));
    wait_for(&b, State::Closed(Reason::Left), 5);
}

#[test]
fn a_server_tells_the_public_address() {
    let server = UdpSocket::bind((LOOPBACK, 0)).unwrap();
    let address = server.local_addr().unwrap();
    let public = at("203.0.113.9:40000");
    thread::spawn(move || {
        let mut buffer = [0; 100];
        // The first question gets lost.
        let _ = server.recv_from(&mut buffer);
        while let Ok((size, from)) = server.recv_from(&mut buffer) {
            let _ = server.send_to(&direct::stun_reply(&buffer[..size], public), from);
        }
    });
    let a = host(Setup {
        servers: vec![address.to_string()],
        ..alone()
    });
    let card = Card::read(&code(&a), Kind::Invitation).unwrap();
    assert!(card.places.contains(&Place::Public(public)));
    assert_eq!(card.places.len(), 2);
}

#[test]
fn no_server_is_no_obstacle() {
    // Nobody answers at the first address, and the second is no address.
    let silent = UdpSocket::bind((LOOPBACK, 0)).unwrap();
    let setup = Setup {
        servers: vec![
            silent.local_addr().unwrap().to_string(),
            "nowhere.invalid:3478".to_owned(),
        ],
        gathering: Duration::from_millis(500),
        ..alone()
    };
    let start = Instant::now();
    connect(setup);
    println!("without servers: {:?}", start.elapsed());
}

#[test]
fn nobody_answers() {
    let brief = Setup {
        connecting: Duration::from_secs(1),
        reply_lasts: Duration::from_secs(1),
        ..alone()
    };
    let b = Link::join_with(brief.clone(), &pc().write(Kind::Invitation)).unwrap();
    wait_for(&b, State::Closed(Reason::Expired), 10);
    let mut a = host(brief);
    code(&a);
    a.accept(&pc().write(Kind::Reply)).unwrap();
    wait_for(&a, State::Closed(Reason::Unreachable), 10);
}

#[test]
fn an_impostor_does_not_get_in() {
    let mut a = host(alone());
    let b = Link::join_with(alone(), &code(&a)).unwrap();
    // The right addresses and passwords, but another certificate.
    let mut card = Card::read(&code(&b), Kind::Reply).unwrap();
    card.fingerprint[5] ^= 1;
    a.accept(&card.write(Kind::Reply)).unwrap();
    wait("the end", 30, || {
        assert_ne!(a.state(), State::Open);
        assert_ne!(b.state(), State::Open);
        matches!(a.state(), State::Closed(_)).then_some(())
    });
    println!("impostor: {:?}", a.state());
}

/// Passes datagrams between a host and whoever writes, like a router that maps
/// the guest to an address no code mentions.
struct Router {
    address: SocketAddr,
    is_cut: Arc<AtomicBool>,
    passed: Arc<AtomicU32>,
}

impl Router {
    fn before(host: SocketAddr) -> Router {
        let socket = UdpSocket::bind((LOOPBACK, 0)).unwrap();
        let router = Router {
            address: socket.local_addr().unwrap(),
            is_cut: Arc::default(),
            passed: Arc::default(),
        };
        let (is_cut, passed) = (Arc::clone(&router.is_cut), Arc::clone(&router.passed));
        thread::spawn(move || {
            let mut guest = None;
            let mut buffer = [0; 2048];
            loop {
                let Ok((size, from)) = socket.recv_from(&mut buffer) else {
                    continue;
                };
                let to = if from == host { guest } else { Some(host) };
                if from != host {
                    guest = Some(from);
                }
                passed.fetch_add(1, Ordering::Relaxed);
                if let (Some(to), false) = (to, is_cut.load(Ordering::Relaxed)) {
                    let _ = socket.send_to(&buffer[..size], to);
                }
            }
        });
        router
    }
}

/// A host and a guest that know each other only through a router.
fn through_router(setup: Setup, pause: Duration) -> (Link, Link, Router) {
    let mut a = host(setup.clone());
    let mut card = Card::read(&code(&a), Kind::Invitation).unwrap();
    let Place::Local(address) = card.places[0] else {
        panic!("no address");
    };
    let router = Router::before(address);
    card.places = vec![Place::Public(router.address)];
    let b = Link::join_with(setup, &card.write(Kind::Invitation)).unwrap();
    let mut card = Card::read(&code(&b), Kind::Reply).unwrap();
    card.places.clear();
    thread::sleep(pause);
    assert_eq!(b.state(), State::Connecting);
    a.accept(&card.write(Kind::Reply)).unwrap();
    wait_for(&a, State::Open, 20);
    wait_for(&b, State::Open, 20);
    (a, b, router)
}

#[test]
fn silence_is_noticed() {
    let setup = Setup {
        silence: Duration::from_secs(7),
        ..alone()
    };
    let (mut a, mut b, router) = through_router(setup, Duration::ZERO);
    a.send(b"still here");
    assert_eq!(receive(&mut b), b"still here");
    // Saying nothing is fine as long as the other side is there.
    thread::sleep(Duration::from_secs(9));
    assert_eq!((a.state(), b.state()), (State::Open, State::Open));
    router.is_cut.store(true, Ordering::Relaxed);
    wait_for(&a, State::Closed(Reason::Lost), 12);
    wait_for(&b, State::Closed(Reason::Lost), 12);
}

/// The host takes its time with the reply; run it with `--ignored`.
#[test]
#[ignore = "takes two minutes"]
fn a_late_reply_still_works() {
    let start = Instant::now();
    let (mut a, mut b, router) = through_router(alone(), Duration::from_secs(120));
    println!(
        "open after {:?}, {} datagrams",
        start.elapsed(),
        router.passed.load(Ordering::Relaxed)
    );
    a.send(b"at last");
    assert_eq!(receive(&mut b), b"at last");
}

/// With the real servers; run it with `--ignored`.
#[test]
#[ignore = "needs the internet"]
fn the_real_servers_answer() {
    let start = Instant::now();
    let a = Link::host();
    let code = code(&a);
    let card = Card::read(&code, Kind::Invitation).unwrap();
    let kinds: Vec<_> = card
        .places
        .iter()
        .map(|place| match place {
            Place::Local(at) if at.is_ipv4() => "local",
            Place::Public(at) if at.is_ipv4() => "public",
            _ => "sixth",
        })
        .collect();
    println!(
        "{} characters, {kinds:?}, {:?}",
        code.len(),
        start.elapsed()
    );
    assert!(kinds.contains(&"public"));
}
