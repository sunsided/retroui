//! Counts the calls of a program that have no answer yet, so that there cannot be too many.

use std::collections::BTreeMap;

use retroui_app::CallId;
use retroui_wm::WindowId;

/// How many calls of a window can wait for an answer.
pub const MAX_OPEN: usize = 256;

/// The open calls of a program with all its windows.
#[derive(Default)]
pub struct Calls {
    /// The window that is doing something at the moment. `None` while the program starts.
    window: Option<u64>,
    /// The open calls.
    open: BTreeMap<CallId, Open>,
}

/// A call without an answer.
struct Open {
    /// The window that makes it.
    window: u64,
    /// Whether it is on its way, or only has its number.
    is_sent: bool,
}

impl Calls {
    /// Takes the next calls for those of `window`.
    pub const fn enter(&mut self, window: u64) {
        self.window = Some(window);
    }

    /// The number for a call of the current window, unless it has too many.
    pub fn reserve(&mut self) -> Option<CallId> {
        let window = self.window?;
        let open = self.open.values().filter(|call| call.window == window);

        (open.count() < MAX_OPEN).then(|| {
            let id = CallId(WindowId::next().number());
            self.open.insert(
                id,
                Open {
                    window,
                    is_sent: false,
                },
            );

            id
        })
    }

    /// Uses a number. Returns `false` if the current window has not reserved it, or has used it
    /// before. Modules can try both.
    pub fn send(&mut self, id: CallId) -> bool {
        let call = self.open.get_mut(&id);

        call.filter(|call| Some(call.window) == self.window)
            .is_some_and(|call| !std::mem::replace(&mut call.is_sent, true))
    }

    /// Notes that a call has got its answer.
    pub fn finish(&mut self, id: CallId) {
        self.open.remove(&id);
    }

    /// Forgets a window that is gone, as nobody answers it any more.
    pub fn forget(&mut self, window: u64) {
        self.open.retain(|_, call| call.window != window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every window has its own limit, and answers make room again.
    #[test]
    fn calls_have_a_limit() {
        let mut calls = Calls::default();
        assert_eq!(calls.reserve(), None, "there is no window yet");

        calls.enter(1);
        let ids: Vec<_> = std::iter::from_fn(|| calls.reserve()).collect();
        assert_eq!(ids.len(), MAX_OPEN);

        calls.enter(2);
        assert!(!calls.send(ids[0]), "it belongs to another window");
        assert!(calls.reserve().is_some());

        calls.enter(1);
        assert!(calls.send(ids[0]));
        assert!(!calls.send(ids[0]), "it was used before");
        calls.finish(ids[0]);
        assert!(!calls.send(ids[0]));
        assert!(calls.reserve().is_some());
        assert_eq!(calls.reserve(), None);

        calls.forget(1);
        assert!(calls.reserve().is_some());
    }
}
