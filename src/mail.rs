//! Carries messages from window to window.

use std::collections::{BTreeMap, VecDeque};

use retroui_app::{Message, Peer};

use crate::service::DESKTOP;

/// How many messages a window gets per frame. The others have to wait.
const PER_FRAME: usize = 16;
/// How many messages can wait for a window. More are lost.
const MAX_WAITING: usize = 256;

/// The messages on their way, and who has written to whom.
#[derive(Default)]
pub struct Mail {
    /// The messages with their receivers, in order.
    waiting: VecDeque<(u64, Message)>,
    /// Pairs of windows that have exchanged messages.
    contacts: Vec<[Peer; 2]>,
}

impl Mail {
    /// Takes a message for a window. It is lost if too many wait already.
    pub fn post(&mut self, to: &Peer, message: Message) {
        self.connect(&message.from, to);
        let to = to.window;
        let waiting = self.waiting.iter().filter(|(other, _)| *other == to);

        if waiting.count() < MAX_WAITING {
            self.waiting.push_back((to, message));
        }
    }

    /// Whether there is something to deliver.
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// The messages to deliver in this frame. Answers to them are for the next one, so windows
    /// that answer each other forever do not block the desktop.
    pub fn take(&mut self) -> Vec<(u64, Message)> {
        let mut counts = BTreeMap::new();
        let (now, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|(to, _)| {
                let count: &mut usize = counts.entry(*to).or_default();
                *count += 1;
                *count <= PER_FRAME
            });
        self.waiting = later.into();

        now
    }

    /// Remembers that two windows know each other. The desktop never goes away.
    pub fn connect(&mut self, from: &Peer, to: &Peer) {
        let is_known = self
            .contacts
            .iter()
            .any(|pair| is_between(pair, from.window, to.window));

        if !is_known && from.window != DESKTOP && to.window != DESKTOP {
            self.contacts.push([from.clone(), to.clone()]);
        }
    }

    /// Forgets windows that are gone, once their last messages are delivered. Returns who has to
    /// know about whom.
    pub fn disconnect(&mut self, exists: impl Fn(u64) -> bool) -> Vec<(u64, Peer)> {
        let waiting = &self.waiting;
        let gone = self.contacts.extract_if(.., |pair| {
            let is_waiting =
                |(to, message): &(u64, Message)| is_between(pair, message.from.window, *to);

            !pair.iter().all(|peer| exists(peer.window)) && !waiting.iter().any(is_waiting)
        });

        gone.flat_map(|[a, b]| [(a.window, b.clone()), (b.window, a)])
            .filter(|(to, peer)| exists(*to) && !exists(peer.window))
            .collect()
    }
}

/// Whether a contact is the one between two windows, in any direction.
fn is_between(contact: &[Peer; 2], a: u64, b: u64) -> bool {
    let [first, second] = contact.each_ref().map(|peer| peer.window);

    (first, second) == (a, b) || (first, second) == (b, a)
}

#[cfg(test)]
mod tests {
    use retroui_app::Topic;

    use super::*;

    /// A window with this number.
    fn peer(window: u64) -> Peer {
        Peer {
            window,
            module: None,
        }
    }

    /// A message without contents.
    fn message(from: u64, data: Vec<u8>) -> Message {
        Message {
            from: peer(from),
            topic: Topic::Custom(0),
            data,
        }
    }

    /// A busy window neither loses the order nor holds up others, but only so many can wait.
    #[test]
    fn busy_receivers() {
        let mut mail = Mail::default();
        for number in 0..300_u16 {
            mail.post(&peer(1), message(0, number.to_be_bytes().into()));
        }
        mail.post(&peer(2), message(0, Vec::new()));

        let first = mail.take();
        assert_eq!(first.len(), PER_FRAME + 1);
        assert_eq!(first[PER_FRAME].0, 2);

        let rest = std::iter::repeat_with(|| mail.take()).take_while(|batch| !batch.is_empty());
        let all = first.into_iter().chain(rest.flatten());
        let numbers: Vec<_> = all
            .filter(|(to, _)| *to == 1)
            .map(|(_, message)| message.data)
            .collect();
        assert_eq!(numbers.len(), MAX_WAITING);
        assert!(numbers.is_sorted());
    }

    /// Only those who are left hear of a closed window, once, and after its last message.
    #[test]
    fn closed_windows() {
        let mut mail = Mail::default();
        for (from, to) in [(1, 2), (2, 1), (1, 3), (2, 3), (1, DESKTOP)] {
            mail.post(&peer(to), message(from, Vec::new()));
        }
        for _ in 0..PER_FRAME {
            mail.post(&peer(3), message(1, Vec::new()));
        }
        let is_left = |window| window != 1;

        assert_eq!(mail.disconnect(is_left), []);
        mail.take();
        assert_eq!(mail.disconnect(is_left), [(2, peer(1))]);
        mail.take();
        assert_eq!(mail.disconnect(|_| true), []);
        assert_eq!(mail.disconnect(is_left), [(3, peer(1))]);
        assert_eq!(mail.disconnect(is_left), []);
    }
}
