//! Carries messages and calls from window to window.
//!
//! A message may get lost, but every call gets an answer: from its receiver, or from here if that is
//! gone or has too much to do.

use std::collections::{BTreeMap, VecDeque, btree_map::Entry};

use retroui_app::{CallError, CallId, Invocation, Message, Peer, Response};

use crate::service::DESKTOP;

/// How many messages a window gets per frame. The others have to wait.
const PER_FRAME: usize = 16;
/// How many messages and calls can wait for a window. More messages are lost.
const MAX_WAITING: usize = 256;

/// Something for a window.
#[derive(Debug, PartialEq, Eq)]
pub enum Letter {
    /// A message.
    Message(Message),
    /// A call that needs an answer.
    Call(Invocation),
    /// The answer to a call.
    Response(Response),
}

/// The two sides of a call that has no answer yet.
struct Open {
    /// The window that wants the answer.
    caller: u64,
    /// The window that has to answer.
    owing: u64,
}

/// What is on its way, and who has written to whom.
#[derive(Default)]
pub struct Mail {
    /// The letters with their receivers, in order.
    waiting: VecDeque<(u64, Letter)>,
    /// The calls without an answer.
    open: BTreeMap<CallId, Open>,
    /// Pairs of windows that have exchanged messages.
    contacts: Vec<[Peer; 2]>,
}

impl Mail {
    /// Takes a message for a window. It is lost if too many wait already.
    pub fn post(&mut self, to: &Peer, message: Message) {
        self.connect(&message.from, to);

        if self.has_room(to.window) {
            self.waiting
                .push_back((to.window, Letter::Message(message)));
        }
    }

    /// Takes a call for a window, or for nobody if that does not exist. Its number must be new.
    pub fn call(&mut self, to: Option<u64>, call: Invocation) {
        let (id, caller) = (call.id, call.from.window);

        let problem = match to {
            None => CallError::Gone,
            Some(to) if self.has_room(to) => {
                self.open.insert(id, Open { caller, owing: to });
                self.waiting.push_back((to, Letter::Call(call)));
                return;
            }
            Some(_) => CallError::Busy,
        };
        let data = Err(problem);
        self.waiting
            .push_back((caller, Letter::Response(Response { id, data })));
    }

    /// Takes the answer of the window `from`. Ignored if nobody waits for that.
    pub fn respond(&mut self, from: u64, response: Response) {
        if let Entry::Occupied(open) = self.open.entry(response.id)
            && open.get().owing == from
        {
            let Open { caller, .. } = open.remove();
            self.waiting.push_back((caller, Letter::Response(response)));
        }
    }

    /// Answers a call in place of its receiver.
    pub fn fail(&mut self, id: CallId, error: CallError) {
        if let Some(Open { owing, .. }) = self.open.get(&id) {
            let data = Err(error);
            self.respond(*owing, Response { id, data });
        }
    }

    /// Whether another message or call can wait for a window. Answers do not count, as their number
    /// is limited by that of the calls.
    fn has_room(&self, to: u64) -> bool {
        let waiting = self.waiting.iter();
        let counts = |(other, letter): &&(u64, Letter)| {
            *other == to && !matches!(letter, Letter::Response(_))
        };

        waiting.filter(counts).count() < MAX_WAITING
    }

    /// Whether there is something to deliver.
    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty()
    }

    /// What to deliver in this frame. Answers to them are for the next one, so windows
    /// that answer each other forever do not block the desktop.
    pub fn take(&mut self) -> Vec<(u64, Letter)> {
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
    ///
    /// Calls to them fail, and their own calls need no answer any more.
    pub fn disconnect(&mut self, exists: impl Fn(u64) -> bool) -> Vec<(u64, Peer)> {
        self.open.retain(|_, open| exists(open.caller));
        let is_gone = |open: &Open| open.owing != DESKTOP && !exists(open.owing);
        let lost: Vec<_> = self
            .open
            .iter()
            .filter(|(_, open)| is_gone(open))
            .map(|(id, _)| *id)
            .collect();
        for id in lost {
            self.fail(id, CallError::Gone);
        }

        let waiting = &self.waiting;
        let gone = self.contacts.extract_if(.., |pair| {
            let is_waiting = |(to, letter): &(u64, Letter)| {
                matches!(letter, Letter::Message(message)
                    if is_between(pair, message.from.window, *to))
            };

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
            .filter_map(|(_, letter)| match letter {
                Letter::Message(message) => Some(message.data),
                _ => None,
            })
            .collect();
        assert_eq!(numbers.len(), MAX_WAITING);
        assert!(numbers.is_sorted());
    }

    /// A call of the first window.
    fn call(id: u64) -> Invocation {
        Invocation {
            from: peer(1),
            id: CallId(id),
            method: String::new(),
            data: Vec::new(),
        }
    }

    /// The answer to a call.
    fn response(id: u64, data: Result<Vec<u8>, CallError>) -> Response {
        Response {
            id: CallId(id),
            data,
        }
    }

    /// The answers that are delivered next. They are all for the first window.
    fn responses(mail: &mut Mail) -> Vec<Response> {
        let answer = |(to, letter)| match letter {
            Letter::Response(response) => {
                assert_eq!(to, 1);
                Some(response)
            }
            _ => None,
        };

        mail.take().into_iter().filter_map(answer).collect()
    }

    /// Only the window that was called can answer, and only once.
    #[test]
    fn one_answer_per_call() {
        let mut mail = Mail::default();
        mail.call(Some(2), call(10));
        mail.respond(3, response(10, Ok(vec![3])));
        mail.respond(2, response(11, Ok(vec![3])));
        assert_eq!(responses(&mut mail), []);

        mail.respond(2, response(10, Ok(vec![2])));
        mail.respond(2, response(10, Ok(vec![4])));
        mail.fail(CallId(10), CallError::Gone);
        assert_eq!(responses(&mut mail), [response(10, Ok(vec![2]))]);
        assert!(mail.is_empty());
    }

    /// Calls that nobody can answer fail, and those of closed windows are forgotten.
    #[test]
    fn calls_fail() {
        let mut mail = Mail::default();
        mail.call(None, call(10));
        assert_eq!(responses(&mut mail), [response(10, Err(CallError::Gone))]);

        let last = u64::try_from(MAX_WAITING).expect("it is small");
        for id in 0..=last {
            mail.call(Some(2), call(id));
        }
        mail.call(Some(DESKTOP), call(last + 1));
        assert_eq!(responses(&mut mail), [response(last, Err(CallError::Busy))]);

        assert_eq!(mail.disconnect(|window| window == 1), []);
        assert_eq!(mail.open.len(), 1, "the desktop is always there");
        mail.disconnect(|_| false);
        assert!(mail.open.is_empty());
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
