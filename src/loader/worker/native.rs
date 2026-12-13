//! Runs a worker in a thread.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread,
};

use eframe::egui::Context;

use super::Crash;
use crate::loader::{Instance, Origin};

/// How much a worker computes before it looks whether it has to stop, some hundredths of a second.
const SLICE: u64 = 10_000_000;

/// A thread with a module. Stops when this is dropped.
pub struct Thread {
    /// Takes encoded calls.
    calls: Sender<Vec<u8>>,
    /// Gives the encoded outcome of each call, or that it has crashed.
    outcomes: Receiver<Result<Vec<u8>, Crash>>,
    /// Tells the thread to stop in the middle of a call.
    stopped: Arc<AtomicBool>,
}

impl Thread {
    /// Starts the thread. Returns `None` if the system does not allow that.
    pub fn start(origin: Origin, code: &Arc<[u8]>, ctx: Context) -> Option<Self> {
        let (calls, incoming) = mpsc::channel();
        let (outgoing, outcomes) = mpsc::channel();
        let stopped = Arc::new(AtomicBool::new(false));

        let (code, is_stopped) = (code.clone(), stopped.clone());
        let work = move || {
            let go_on = || !is_stopped.load(Ordering::Relaxed);
            work(origin, code, &incoming, go_on, |outcome| {
                let is_wanted = outgoing.send(outcome).is_ok();
                ctx.request_repaint();

                is_wanted
            });
        };
        thread::Builder::new()
            .name("worker".into())
            .spawn(work)
            .ok()?;

        Some(Self {
            calls,
            outcomes,
            stopped,
        })
    }

    /// Passes on an encoded call. After a crash it is lost.
    pub fn send(&self, call: &[u8]) {
        let _ = self.calls.send(call.into());
    }

    /// The next encoded outcome, unless nothing is new.
    pub fn receive(&self) -> Option<Result<Vec<u8>, Crash>> {
        match self.outcomes.try_recv() {
            Ok(outcome) => Some(outcome),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err(Crash)),
        }
    }
}

impl Drop for Thread {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

/// Carries out all calls, until the module crashes or nobody wants the outcomes any more. `done`
/// takes them, or that it has crashed, and tells whether to go on.
fn work(
    origin: Origin,
    code: Arc<[u8]>,
    calls: &Receiver<Vec<u8>>,
    go_on: impl Fn() -> bool,
    done: impl Fn(Result<Vec<u8>, Crash>) -> bool,
) {
    let Ok(mut instance) = Instance::new("", origin, code, true) else {
        done(Err(Crash));
        return;
    };

    for call in calls {
        let outcome = instance.run(&call, SLICE, &go_on);
        let outcome = outcome.map(<[u8]>::to_vec).map_err(|_| Crash);
        let has_crashed = outcome.is_err();

        if !done(outcome) || has_crashed {
            return;
        }
    }
}
