//! The little of SDP that a browser needs: it describes itself in this format
//! and wants the other side described the same way.

use std::fmt::Write;
use std::net::{IpAddr, SocketAddr};

use crate::Role;
use crate::code::{Card, Place, host_name};

/// Reads what a browser says about itself.
pub fn read(sdp: &str) -> Option<Card> {
    let value = |name: &str| sdp.lines().find_map(|line| line.trim().strip_prefix(name));

    let mut fingerprint = [0; 32];
    let text = value("a=fingerprint:sha-256 ")?;
    let mut pairs = text.split(':');
    for byte in &mut fingerprint {
        *byte = u8::from_str_radix(pairs.next()?, 16).ok()?;
    }

    let places = sdp
        .lines()
        .filter_map(|line| line.trim().strip_prefix("a=candidate:"))
        .filter_map(place);
    Card::new(
        fingerprint,
        value("a=ice-ufrag:")?,
        value("a=ice-pwd:")?,
        Place::best(places),
    )
}

/// Reads `foundation component protocol priority address port typ kind ...`.
fn place(candidate: &str) -> Option<Place> {
    let mut words = candidate.split_whitespace().skip(1);
    let component = words.next()?;
    let protocol = words.next()?;
    let address = words.nth(1)?;
    let port = words.next()?.parse().ok()?;
    let kind = words.nth(1)?;
    if component != "1" || !protocol.eq_ignore_ascii_case("udp") {
        return None;
    }
    if let Some(name) = address.strip_suffix(".local") {
        let digits: String = name.chars().filter(|&c| c != '-').collect();
        let known = name.len() == 36 && digits.len() == 32;
        let name = u128::from_str_radix(&digits, 16).ok().filter(|_| known)?;
        return Some(Place::Named(name, port));
    }
    let at = SocketAddr::new(address.parse::<IpAddr>().ok()?, port);
    match kind {
        "host" => Some(Place::Local(at)),
        "srflx" => Some(Place::Public(at)),
        _ => None,
    }
}

/// Describes the other side to a browser; `role` is the other side's.
pub fn describe(card: &Card, role: Role) -> String {
    // The guest starts the encryption, the host waits for it.
    let setup = match role {
        Role::Host => "actpass",
        Role::Guest => "active",
    };
    let mut fingerprint = String::new();
    for (index, byte) in card.fingerprint.iter().enumerate() {
        let colon = if index == 0 { "" } else { ":" };
        let _ = write!(fingerprint, "{colon}{byte:02X}");
    }
    let mut sdp = String::new();
    for line in [
        "v=0",
        "o=- 1 1 IN IP4 127.0.0.1",
        "s=-",
        "t=0 0",
        "a=group:BUNDLE 0",
        "m=application 9 UDP/DTLS/SCTP webrtc-datachannel",
        "c=IN IP4 0.0.0.0",
        &format!("a=ice-ufrag:{}", card.name),
        &format!("a=ice-pwd:{}", card.password),
        &format!("a=fingerprint:sha-256 {fingerprint}"),
        &format!("a=setup:{setup}"),
        "a=mid:0",
        "a=sctp-port:5000",
        "a=max-message-size:262144",
    ] {
        sdp.push_str(line);
        sdp.push_str("\r\n");
    }
    for candidate in candidates(card, 0) {
        let _ = write!(sdp, "a={candidate}\r\n");
    }
    sdp
}

/// The other side's addresses as candidate lines.
///
/// Told an address again, a browser tries it anew only if it takes it for a
/// later one, so repeats carry the number of their `round`: as the generation,
/// which Chrome and its relatives go by, and in the preference for the others.
pub fn candidates(card: &Card, round: u32) -> Vec<String> {
    let line = |(index, place): (usize, &Place)| {
        // Preferences as WebRTC recommends them: local before public.
        let (address, port, kind, preference) = match place {
            Place::Local(at) => (at.ip().to_string(), at.port(), "typ host", 126_u32),
            Place::Public(at) => (
                at.ip().to_string(),
                at.port(),
                "typ srflx raddr 0.0.0.0 rport 0",
                100,
            ),
            Place::Named(name, port) => (host_name(*name), *port, "typ host", 126),
        };
        let order = 65535 - index as u32 * 256 - round % 256;
        let priority = preference << 24 | order << 8 | 255;
        let number = index + 1;
        format!("candidate:{number} 1 udp {priority} {address} {port} {kind} generation {round}")
    };
    card.places.iter().enumerate().map(line).collect()
}
