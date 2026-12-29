//! The one question we ask a STUN server: what is my address?

use std::hash::{BuildHasher, RandomState};
use std::net::{Ipv4Addr, SocketAddr};

const COOKIE: u32 = 0x2112_a442;
const HEADER: usize = 20;
/// How a binding request begins.
pub const REQUEST: [u8; 2] = [0, 1];
const BINDING_SUCCESS: u16 = 0x0101;
const XOR_MAPPED_ADDRESS: u16 = 0x0020;

/// A binding request; repeats of it are the same question.
pub struct Question([u8; HEADER]);

impl Question {
    pub fn new() -> Question {
        let mut bytes = [0; HEADER];
        bytes[..2].copy_from_slice(&REQUEST);
        bytes[4..8].copy_from_slice(&COOKIE.to_be_bytes());
        // The number only has to be hard to guess, so that nobody else can
        // answer; the system's seed for hash tables is random enough.
        for (index, part) in bytes[8..].chunks_mut(8).enumerate() {
            let number = RandomState::new().hash_one(index).to_be_bytes();
            part.copy_from_slice(&number[..part.len()]);
        }
        Question(bytes)
    }

    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// Our address, if this is the answer to this question.
    pub fn answer(&self, data: &[u8]) -> Option<SocketAddr> {
        let (header, mut attributes) = data.split_at_checked(HEADER)?;
        if number(header, 0)? != BINDING_SUCCESS || header[4..] != self.0[4..] {
            return None;
        }
        loop {
            let kind = number(attributes, 0)?;
            let size = usize::from(number(attributes, 2)?);
            let value = attributes.get(4..4 + size)?;
            if kind == XOR_MAPPED_ADDRESS && size == 8 && value[1] == 1 {
                let port = number(value, 2)? ^ (COOKIE >> 16) as u16;
                let address = u32::from_be_bytes(*value.last_chunk()?) ^ COOKIE;
                return Some((Ipv4Addr::from_bits(address), port).into());
            }
            attributes = attributes.get(4 + size.next_multiple_of(4)..)?;
        }
    }
}

fn number(bytes: &[u8], at: usize) -> Option<u16> {
    let bytes = bytes.get(at..at + 2)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

/// The answer a server would give, for tests.
#[cfg(test)]
pub fn reply(question: &[u8], address: SocketAddr) -> Vec<u8> {
    let SocketAddr::V4(address) = address else {
        return Vec::new();
    };
    let mut reply = question.to_vec();
    reply[..4].copy_from_slice(&[1, 1, 0, 20]);
    // Another attribute first, of a length that needs padding.
    reply.extend([0x80, 0x22, 0, 3, b'l', b'a', b'b', 0]);
    reply.extend([0, 0x20, 0, 8, 0, 1]);
    reply.extend((address.port() ^ (COOKIE >> 16) as u16).to_be_bytes());
    reply.extend((address.ip().to_bits() ^ COOKIE).to_be_bytes());
    reply
}
