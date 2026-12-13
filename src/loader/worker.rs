//! Copies of modules that compute in the background, see [`System::fork`](retroui_app::System::fork).
//!
//! A worker has no window and can do nothing but compute and answer the window that has made it.
//! Natively it is a thread with an interpreter. In the browser it is a Web Worker, where the
//! browser runs the module by itself, which is much faster. Either way only encoded calls and
//! outcomes go back and forth, and everything that comes out is checked here.
//!
//! ```mermaid
//! flowchart LR
//!     window["window"] -->|post| mail["Mail"]
//!     mail -->|Worker::send| thread["Thread: the copy"]
//!     thread -->|"Worker::receive: checks"| mail
//!     mail -->|on_message| window
//! ```
//!
//! There is no limit for computing time, as a worker does not hold up anybody. It ends with its
//! window at the latest.

#[cfg(any(test, target_arch = "wasm32"))]
mod memory;
#[cfg(not(target_arch = "wasm32"))]
mod native;
#[cfg(target_arch = "wasm32")]
mod web;

use std::sync::Arc;

use eframe::egui::Context;
use retroui_app::{
    Invocation, MAX_EFFECTS, Message, Peer, Response,
    abi::{Call, Effect, MAIN, Outcome},
};

use super::{Origin, check};
use crate::mail::Letter;

#[cfg(not(target_arch = "wasm32"))]
use native::Thread;
#[cfg(target_arch = "wasm32")]
use web::Thread;

/// How many workers a window can have at the same time.
pub const MAX_WORKERS: usize = 8;
/// How many calls can wait for a worker. More are lost.
const MAX_WAITING: usize = 256;

/// The wish of a window to have a worker.
pub struct Fork {
    /// The window.
    pub owner: Peer,
    /// The worker, with a number that was never used before.
    pub peer: Peer,
    /// Who has provided the module.
    pub origin: Origin,
    /// The contents of the module.
    pub code: Arc<[u8]>,
}

/// A worker has crashed, or could not start. Nothing follows after that.
struct Crash;

/// A running worker. Ends when it is dropped, whatever it is doing.
pub struct Worker {
    /// Number of the window that has made it.
    owner: u64,
    /// How others see it.
    peer: Peer,
    /// Where it runs.
    thread: Thread,
    /// How many calls have no outcome yet.
    waiting: usize,
}

impl Worker {
    /// Starts a worker, which wakes the desktop whenever it has done something. Returns `None` if
    /// that is not possible.
    pub fn start(fork: Fork, ctx: &Context) -> Option<Self> {
        let mut worker = Self {
            owner: fork.owner.window,
            peer: fork.peer,
            thread: Thread::start(fork.origin, &fork.code, ctx.clone())?,
            waiting: 0,
        };
        worker.call(&Call::Start(Some(fork.owner)));

        Some(worker)
    }

    /// Number of the window that has made it.
    pub const fn owner(&self) -> u64 {
        self.owner
    }

    /// How others see it.
    pub const fn peer(&self) -> &Peer {
        &self.peer
    }

    /// Whether it has something to do.
    pub const fn is_busy(&self) -> bool {
        self.waiting > 0
    }

    /// Gives it work. That is lost if too much waits already.
    pub fn send(&mut self, message: Message) {
        self.call(&Call::Message(MAIN, message));
    }

    /// Lets it answer a call. Returns `false` if too much waits already.
    pub fn invoke(&mut self, call: Invocation) -> bool {
        self.call(&Call::Invoke(MAIN, call))
    }

    /// Passes a call on. Returns `false` if too many wait already.
    fn call(&mut self, call: &Call) -> bool {
        let has_room = self.waiting < MAX_WAITING;

        if has_room {
            self.waiting += 1;
            self.thread
                .send(&postcard::to_stdvec(call).expect("calls can be encoded"));
        }

        has_room
    }

    /// Hands all messages and answers for its window to `post`. Returns `false` once it has crashed or closed
    /// itself.
    pub fn receive(&mut self, mut post: impl FnMut(Letter)) -> bool {
        while let Some(result) = self.thread.receive() {
            let decode = |bytes: Vec<u8>| postcard::from_bytes::<Outcome>(&bytes).ok();
            let Some(outcome) = result.ok().and_then(decode) else {
                return false;
            };
            self.waiting = self.waiting.saturating_sub(1);

            for effect in outcome.effects.into_iter().take(1 + MAX_EFFECTS) {
                match effect {
                    Effect::Post { to, topic, data }
                        if to.window == self.owner && check::message(&data) =>
                    {
                        let from = self.peer.clone();
                        post(Letter::Message(Message { from, topic, data }));
                    }
                    // `Mail::respond` ignores answers to calls that this worker did not get.
                    Effect::Respond { id, data } => {
                        let data = check::result(data);
                        post(Letter::Response(Response { id, data }));
                    }
                    Effect::Close => return false,
                    _ => {}
                }
            }
        }

        true
    }
}

#[cfg(test)]
mod tests;
