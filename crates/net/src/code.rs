//! The codes players send each other: everything a machine needs to reach and
//! recognise another one, packed into a short run of letters and digits.
//!
//! A code is a mark, a letter for the version and kind, and base 58 text. The
//! bytes behind the text are, in bits:
//!
//! | what                          | size                              |
//! |-------------------------------|-----------------------------------|
//! | number of bytes in all        | 8                                 |
//! | certificate fingerprint       | 256                               |
//! | length of the user name less 3| 5, 0 if derived from fingerprint  |
//! | length of the password        | 6, if not derived                 |
//! | user name and password        | 6 a character, if not derived     |
//! | number of addresses           | 3                                 |
//! | each address                  | 3 for its kind, 1 or 17 for the port, 32 or 128 |
//! | padding                       | up to a whole byte                |
//! | checksum                      | 16                                |
//!
//! Codes come from strangers, so reading one never trusts a length or a value.

use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// Every code starts with this.
const MARK: &str = "Dr";

/// Follows the mark: the letter of version 1 for an invitation and a reply.
/// Later versions take later letters.
const INVITATION: char = 'A';
const REPLY: char = 'B';

/// Letters and digits only, so no chat program turns part of a code into a
/// link or formatting; and none that look alike, in case one is typed in.
const ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

/// Text is made in blocks of eight bytes, so that the beginning of a code can
/// be read without its end. This is the length of the text for 0 to 8 bytes.
const TEXT_LENGTH: [usize; 9] = [0, 2, 3, 5, 6, 7, 9, 10, 11];

/// Characters that WebRTC allows in user names and passwords.
const ICE_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const DERIVED_NAME: usize = 4;
const DERIVED_PASSWORD: usize = 22;

/// The most addresses a code holds.
const MAX_PLACES: usize = 7;

/// Why a pasted text is not the code that was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeError {
    /// Nothing was pasted.
    Empty,
    /// Not one of our codes at all.
    Foreign,
    /// The end of the code is missing.
    Truncated,
    /// The code is complete but some of it is wrong.
    Damaged,
    /// A code from a newer or older version of the game.
    OtherVersion,
    /// A reply where an invitation is needed.
    NotAnInvitation,
    /// Somebody's invitation where a reply is needed.
    NotAReply,
    /// The host pasted its own invitation instead of the guest's reply.
    OwnCode,
    /// This link is not waiting for a reply.
    NotWaiting,
}

impl fmt::Display for CodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            CodeError::Empty => "no code was pasted",
            CodeError::Foreign => "this is not a game code",
            CodeError::Truncated => "the end of the code is missing",
            CodeError::Damaged => "the code is damaged",
            CodeError::OtherVersion => "the code is from another version of the game",
            CodeError::NotAnInvitation => "this is a reply, not an invitation",
            CodeError::NotAReply => "this is an invitation, not a reply",
            CodeError::OwnCode => "this is your own invitation",
            CodeError::NotWaiting => "no reply is expected now",
        })
    }
}

impl std::error::Error for CodeError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Invitation,
    Reply,
}

/// One address a machine may be reached at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// An address of the machine itself.
    Local(SocketAddr),
    /// The machine's address as the internet sees it.
    Public(SocketAddr),
    /// A made-up `<uuid>.local` name that a browser gives instead of the local
    /// address, to be asked about on the local network.
    Named(u128, u16),
}

impl Place {
    fn port(self) -> u16 {
        match self {
            Place::Local(at) | Place::Public(at) => at.port(),
            Place::Named(_, port) => port,
        }
    }

    /// Whether another machine could use this address at all.
    fn is_usable(self) -> bool {
        let address = match self {
            Place::Local(at) | Place::Public(at) => match at.ip() {
                IpAddr::V4(ip) => {
                    !ip.is_unspecified()
                        && !ip.is_broadcast()
                        && !ip.is_multicast()
                        && !ip.is_link_local()
                }
                IpAddr::V6(ip) => {
                    !ip.is_unspecified() && !ip.is_multicast() && !ip.is_unicast_link_local()
                }
            },
            Place::Named(..) => true,
        };
        address && self.port() != 0
    }

    /// The few addresses worth their length: two local ones, the public one,
    /// and one of the sixth version, which needs no translation.
    pub fn best(places: impl IntoIterator<Item = Place>) -> Vec<Place> {
        let (mut local, mut public, mut sixth) = (0, 0, 0);
        let mut best: Vec<Place> = Vec::new();
        for place in places {
            let (taken, limit) = match place {
                Place::Local(at) | Place::Public(at) if at.is_ipv6() => (&mut sixth, 1),
                Place::Local(_) | Place::Named(..) => (&mut local, 2),
                Place::Public(_) => (&mut public, 1),
            };
            let known = best.iter().any(|other| match (*other, place) {
                (Place::Local(a) | Place::Public(a), Place::Local(b) | Place::Public(b)) => a == b,
                (a, b) => a == b,
            });
            if place.is_usable() && !known && *taken < limit {
                *taken += 1;
                best.push(place);
            }
        }
        best
    }
}

/// The full form of a browser's made-up name.
pub fn host_name(name: u128) -> String {
    let digits = format!("{name:032x}");
    format!(
        "{}-{}-{}-{}-{}.local",
        &digits[..8],
        &digits[8..12],
        &digits[12..16],
        &digits[16..20],
        &digits[20..]
    )
}

/// What a code says about the machine that made it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    /// SHA-256 of the certificate the machine will show.
    pub fingerprint: [u8; 32],
    pub name: String,
    pub password: String,
    pub places: Vec<Place>,
}

impl Card {
    /// A card whose name and password follow from the fingerprint, so that the
    /// code need not carry them. Both are as secret as the code itself.
    pub fn derived(fingerprint: [u8; 32], places: Vec<Place>) -> Card {
        let mut bits = Reader::new(&fingerprint);
        let mut characters = |count| {
            (0..count)
                .filter_map(|_| bits.take(6))
                .map(|index| char::from(ICE_ALPHABET[index as usize]))
                .collect::<String>()
        };
        Card {
            name: characters(DERIVED_NAME),
            password: characters(DERIVED_PASSWORD),
            fingerprint,
            places,
        }
    }

    /// A card with a name and password from elsewhere, if a code can hold them.
    pub fn new(
        fingerprint: [u8; 32],
        name: &str,
        password: &str,
        places: Vec<Place>,
    ) -> Option<Card> {
        let fits = (4..=34).contains(&name.len())
            && (22..=63).contains(&password.len())
            && name
                .bytes()
                .chain(password.bytes())
                .all(|byte| ICE_ALPHABET.contains(&byte));
        fits.then(|| Card {
            fingerprint,
            name: name.to_owned(),
            password: password.to_owned(),
            places,
        })
    }

    pub fn write(&self, kind: Kind) -> String {
        let mut bits = Writer::default();
        bits.put(0, 8);
        for byte in self.fingerprint {
            bits.put(byte.into(), 8);
        }

        let derived = Card::derived(self.fingerprint, Vec::new());
        if (&self.name, &self.password) == (&derived.name, &derived.password) {
            bits.put(0, 5);
        } else {
            bits.put(self.name.len() as u128 - 3, 5);
            bits.put(self.password.len() as u128, 6);
            for byte in self.name.bytes().chain(self.password.bytes()) {
                let index = ICE_ALPHABET.iter().position(|&other| other == byte);
                bits.put(index.unwrap_or(0) as u128, 6);
            }
        }

        let places = &self.places[..self.places.len().min(MAX_PLACES)];
        bits.put(places.len() as u128, 3);
        let mut last_port = None;
        for place in places {
            let (kind, address, size) = match place {
                Place::Local(at) | Place::Public(at) => {
                    let public = u128::from(matches!(place, Place::Public(_)));
                    match at.ip() {
                        IpAddr::V4(ip) => (public, ip.to_bits().into(), 32),
                        IpAddr::V6(ip) => (2 + public, ip.to_bits(), 128),
                    }
                }
                Place::Named(name, _) => (4, *name, 128),
            };
            bits.put(kind, 3);
            if last_port == Some(place.port()) {
                bits.put(1, 1);
            } else {
                bits.put(0, 1);
                bits.put(place.port().into(), 16);
            }
            last_port = Some(place.port());
            bits.put(address, size);
        }

        seal(kind, bits.bytes)
    }

    /// Reads a code of the expected kind.
    pub fn read(text: &str, expected: Kind) -> Result<Card, CodeError> {
        let (kind, card) = find(text)?;
        if kind == expected {
            return Ok(card);
        }
        Err(match expected {
            Kind::Invitation => CodeError::NotAnInvitation,
            Kind::Reply => CodeError::NotAReply,
        })
    }

    /// Whose code this is, whatever its kind.
    pub fn fingerprint_in(text: &str) -> Option<[u8; 32]> {
        find(text).ok().map(|(_, card)| card.fingerprint)
    }
}

/// Finds a code in pasted text: on its own, broken into lines, or among the
/// words of a message that was copied whole.
fn find(text: &str) -> Result<(Kind, Card), CodeError> {
    let whole = tidy(text);
    if whole.is_empty() {
        return Err(CodeError::Empty);
    }
    let whole = parse(&whole);
    if whole.is_ok() {
        return whole;
    }
    let mut problem = whole;
    for word in text.split_whitespace() {
        match parse(&tidy(word)) {
            Ok(found) => return Ok(found),
            Err(CodeError::Foreign) => {}
            Err(other) if problem == Err(CodeError::Foreign) => problem = Err(other),
            Err(_) => {}
        }
    }
    problem
}

/// Drops what chat programs and people put in and around a code: spaces, line
/// breaks, invisible characters, and quotes or punctuation at the ends.
fn tidy(text: &str) -> String {
    let invisible = |c: char| {
        c.is_whitespace()
            || c.is_control()
            || matches!(
                c,
                '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}'
            )
    };
    let joined: String = text.chars().filter(|&c| !invisible(c)).collect();
    joined
        .trim_matches(|c: char| !c.is_ascii_alphanumeric())
        .to_owned()
}

fn parse(code: &str) -> Result<(Kind, Card), CodeError> {
    let rest = code.strip_prefix(MARK).ok_or(CodeError::Foreign)?;
    let letter = rest.chars().next().ok_or(CodeError::Foreign)?;
    let text = &rest[letter.len_utf8()..];
    let clean = text.bytes().all(|byte| ALPHABET.contains(&byte));
    let kind = match letter {
        INVITATION => Kind::Invitation,
        REPLY => Kind::Reply,
        _ if letter.is_ascii_alphanumeric() && clean && text.len() >= 40 => {
            return Err(CodeError::OtherVersion);
        }
        _ => return Err(CodeError::Foreign),
    };
    if !clean {
        return Err(CodeError::Damaged);
    }

    // The first block tells how long the whole must be.
    let first = text.as_bytes().get(..TEXT_LENGTH[8]);
    let first = first.ok_or(CodeError::Truncated)?;
    let size = usize::from(block(first, 8).ok_or(CodeError::Damaged)?[0]);
    let length = size / 8 * TEXT_LENGTH[8] + TEXT_LENGTH[size % 8];
    if text.len() < length {
        return Err(CodeError::Truncated);
    }
    if text.len() > length {
        return Err(CodeError::Damaged);
    }

    let bytes = from_text(text.as_bytes(), size).ok_or(CodeError::Damaged)?;
    let (bytes, sum) = bytes.split_last_chunk::<2>().ok_or(CodeError::Damaged)?;
    if checksum(letter, bytes).to_be_bytes() != *sum {
        return Err(CodeError::Damaged);
    }
    let card = contents(bytes).ok_or(CodeError::Damaged)?;
    Ok((kind, card))
}

fn contents(bytes: &[u8]) -> Option<Card> {
    let mut bits = Reader::new(bytes);
    bits.take(8)?;
    let mut fingerprint = [0; 32];
    for byte in &mut fingerprint {
        *byte = bits.take(8)? as u8;
    }

    let mut card = match bits.take(5)? as usize {
        0 => Card::derived(fingerprint, Vec::new()),
        length => {
            let password = bits.take(6)? as usize;
            let mut characters = |count| {
                (0..count)
                    .map(|_| Some(char::from(ICE_ALPHABET[bits.take(6)? as usize])))
                    .collect::<Option<String>>()
            };
            let (name, password) = (characters(length + 3)?, characters(password)?);
            Card::new(fingerprint, &name, &password, Vec::new())?
        }
    };

    let mut port = None;
    for _ in 0..bits.take(3)? {
        let kind = bits.take(3)?;
        if bits.take(1)? == 0 {
            port = Some(bits.take(16)? as u16);
        }
        let port = port?;
        let at = |ip: IpAddr| SocketAddr::new(ip, port);
        let place = match kind {
            0 | 1 => {
                let at = at(Ipv4Addr::from_bits(bits.take(32)? as u32).into());
                if kind == 0 {
                    Place::Local(at)
                } else {
                    Place::Public(at)
                }
            }
            2 | 3 => {
                let at = at(Ipv6Addr::from_bits(bits.take(128)?).into());
                if kind == 2 {
                    Place::Local(at)
                } else {
                    Place::Public(at)
                }
            }
            4 => Place::Named(bits.take(128)?, port),
            _ => return None,
        };
        if place.is_usable() {
            card.places.push(place);
        }
    }
    bits.is_done().then_some(card)
}

/// Adds the size and the checksum and turns it all into text.
fn seal(kind: Kind, mut bytes: Vec<u8>) -> String {
    let letter = match kind {
        Kind::Invitation => INVITATION,
        Kind::Reply => REPLY,
    };
    let size = (bytes.len() + 2) as u8;
    if let Some(first) = bytes.first_mut() {
        *first = size;
    }
    let sum = checksum(letter, &bytes);
    bytes.extend(sum.to_be_bytes());
    format!("{MARK}{letter}{}", to_text(&bytes))
}

/// An invitation that is right on the outside only.
#[cfg(test)]
pub fn sealed(bytes: &[u8]) -> String {
    seal(Kind::Invitation, bytes.to_vec())
}

/// CRC-16 (CCITT) over the kind letter and the bytes.
fn checksum(letter: char, bytes: &[u8]) -> u16 {
    let mut sum = 0xffff_u16;
    for byte in std::iter::once(letter as u8).chain(bytes.iter().copied()) {
        sum ^= u16::from(byte) << 8;
        for _ in 0..8 {
            let carry = sum & 0x8000 != 0;
            sum <<= 1;
            if carry {
                sum ^= 0x1021;
            }
        }
    }
    sum
}

fn to_text(bytes: &[u8]) -> String {
    let mut text = String::new();
    for block in bytes.chunks(8) {
        let mut value = block
            .iter()
            .fold(0, |value, &byte| value << 8 | u64::from(byte));
        let mut digits = [0; TEXT_LENGTH[8]];
        let digits = &mut digits[..TEXT_LENGTH[block.len()]];
        for digit in digits.iter_mut().rev() {
            *digit = ALPHABET[(value % 58) as usize];
            value /= 58;
        }
        text.extend(digits.iter().map(|&digit| char::from(digit)));
    }
    text
}

/// Turns text back into `size` bytes; the text must have the right length.
fn from_text(text: &[u8], size: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(size);
    for chunk in text.chunks(TEXT_LENGTH[8]) {
        let count = (size - bytes.len()).min(8);
        bytes.extend_from_slice(&block(chunk, count)?[8 - count..]);
    }
    (bytes.len() == size).then_some(bytes)
}

/// One block of text as the last `size` of eight bytes, or `None` if it does
/// not stand for that many.
fn block(text: &[u8], size: usize) -> Option<[u8; 8]> {
    let mut value = 0_u128;
    for &digit in text {
        let digit = ALPHABET.iter().position(|&other| other == digit)?;
        value = value * 58 + digit as u128;
    }
    let fits = value < 1 << (8 * size);
    fits.then(|| (value as u64).to_be_bytes())
}

#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    /// Unused bits at the end of the last byte.
    room: u32,
}

impl Writer {
    fn put(&mut self, value: u128, size: u32) {
        for bit in (0..size).rev() {
            if self.room == 0 {
                self.bytes.push(0);
                self.room = 8;
            }
            self.room -= 1;
            if let Some(last) = self.bytes.last_mut() {
                *last |= ((value >> bit & 1) as u8) << self.room;
            }
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { bytes, at: 0 }
    }

    fn take(&mut self, size: usize) -> Option<u128> {
        let mut value = 0;
        for _ in 0..size {
            let byte = self.bytes.get(self.at / 8)?;
            value = value << 1 | u128::from(byte >> (7 - self.at % 8) & 1);
            self.at += 1;
        }
        Some(value)
    }

    /// Whether only the padding of the last byte is left.
    fn is_done(&self) -> bool {
        self.at.div_ceil(8) == self.bytes.len()
    }
}
