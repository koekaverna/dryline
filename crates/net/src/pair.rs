//! Two ends of a connection in memory.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{MAX_PACKET, Reason, State};

#[derive(Default)]
struct Wire {
    /// Packets on their way to each end.
    inboxes: [VecDeque<Vec<u8>>; 2],
    closed: Option<(usize, Reason)>,
}

pub struct End {
    wire: Arc<Mutex<Wire>>,
    side: usize,
}

impl End {
    pub fn pair() -> (End, End) {
        let wire = Arc::new(Mutex::new(Wire::default()));
        let end = |side| End {
            wire: Arc::clone(&wire),
            side,
        };
        (end(0), end(1))
    }

    fn wire(&self) -> MutexGuard<'_, Wire> {
        self.wire.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn state(&self) -> State {
        match self.wire().closed {
            None => State::Open,
            Some((by, reason)) if by == self.side => State::Closed(reason),
            Some(_) => State::Closed(Reason::Left),
        }
    }

    pub fn send(&self, packet: &[u8]) {
        let mut wire = self.wire();
        if wire.closed.is_some() {
            return;
        }
        if packet.len() > MAX_PACKET {
            wire.closed = Some((self.side, Reason::Broken));
            return;
        }
        wire.inboxes[1 - self.side].push_back(packet.to_vec());
    }

    pub fn receive(&self) -> Option<Vec<u8>> {
        self.wire().inboxes[self.side].pop_front()
    }
}

impl Drop for End {
    fn drop(&mut self) {
        let side = self.side;
        self.wire().closed.get_or_insert((side, Reason::Left));
    }
}
