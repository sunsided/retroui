//! Sequences of calls, written with `async` and `await`.
//!
//! A single call is easy to do with [`System::call`] and [`Application::on_response`]. When one call
//! needs the result of another one, the program would have to keep track of where it is. A task does
//! that by itself:
//!
//! ```
//! use retroui_app::{Application, CallError, Method, Peer, Response, System, shell, tasks::Tasks};
//!
//! /// The total of a year.
//! const TOTAL: Method<u16, i64> = Method::new("example:ledger/totals#total");
//!
//! /// Compares years.
//! #[derive(Default)]
//! struct Report {
//!     /// Everything that is going on.
//!     tasks: Tasks<Result<i64, CallError>>,
//!     /// The last result.
//!     growth: i64,
//! }
//!
//! impl Report {
//!     /// Starts the program with this number and asks it two things.
//!     fn compare(&mut self, program: u32, system: &mut System) {
//!         let done = self.tasks.spawn(system, async move |link| {
//!             let ledger = link.call(&Peer::DESKTOP, shell::RUN, program).await?;
//!             let before = link.call(&ledger, TOTAL, 2025).await?;
//!             let now = link.call(&ledger, TOTAL, 2026).await?;
//!
//!             Ok(now - before)
//!         });
//!         self.finish(done);
//!     }
//!
//!     /// Belongs into `Application::on_response`.
//!     fn on_response(&mut self, response: &Response, system: &mut System) {
//!         let done = self.tasks.on_response(response, system);
//!         self.finish(done);
//!     }
//!
//!     /// Takes the result of a task.
//!     fn finish(&mut self, done: Option<Result<i64, CallError>>) {
//!         if let Some(Ok(growth)) = done {
//!             self.growth = growth;
//!         }
//!     }
//! }
//! ```
//!
//! A task cannot reach the program, which goes on in the meantime. It owns what it needs, and ends
//! with a value that the program takes, like the actions from [`Ui::show`](crate::Ui::show). The only
//! thing to wait for is a [`Link::call`]. Futures of other crates never get woken up, unless they only
//! combine several calls.
//!
//! [`Application::on_response`]: crate::Application::on_response

use std::{
    cell::RefCell,
    collections::BTreeMap,
    future::poll_fn,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

use serde::{Serialize, de::DeserializeOwned};

use crate::{CallError, CallId, Method, Peer, Response, System};

/// The place for the answer to a call, which the task and its runner share.
type Slot = Rc<RefCell<Option<Result<Response, CallError>>>>;

/// Makes a call as soon as there is a [`System`].
type Start = Box<dyn FnOnce(&mut System) -> Result<CallId, CallError>>;

/// A call that a task wants to make.
struct Outgoing {
    /// Makes the call.
    start: Start,
    /// Where its answer belongs.
    slot: Slot,
}

/// Makes calls for a task.
#[derive(Clone, Default)]
pub struct Link {
    /// The calls since the task was resumed.
    outgoing: Rc<RefCell<Vec<Outgoing>>>,
}

impl Link {
    /// Calls a method of another window and waits for the result.
    ///
    /// # Errors
    /// Why there is no result, also if the call could not be sent, see [`System::call`]. That is
    /// known at once, so do not try again in a loop.
    pub async fn call<A: Serialize + 'static, R: DeserializeOwned + 'static>(
        &self,
        to: &Peer,
        method: Method<A, R>,
        arguments: A,
    ) -> Result<R, CallError> {
        let slot = Slot::default();
        let to = to.clone();
        self.outgoing.borrow_mut().push(Outgoing {
            start: Box::new(move |system| system.call(&to, method, &arguments)),
            slot: slot.clone(),
        });

        let answer = poll_fn(|_| slot.take().map_or(Poll::Pending, Poll::Ready));

        answer.await?.result(method)
    }
}

/// A task that is not done.
struct Task<T> {
    /// What is left to do.
    future: Pin<Box<dyn Future<Output = T>>>,
    /// Gets its calls.
    link: Link,
    /// The calls it waits for. Each of them leaves with its only answer, which also comes if the call
    /// fails.
    waiting: BTreeMap<CallId, Slot>,
}

impl<T> Task<T> {
    /// Goes on until the task waits for an answer. Returns its value if it is done.
    fn resume(&mut self, system: &mut System) -> Option<T> {
        loop {
            let mut context = Context::from_waker(Waker::noop());
            if let Poll::Ready(value) = self.future.as_mut().poll(&mut context) {
                return Some(value);
            }

            if !self.send(system) {
                return None;
            }
        }
    }

    /// Makes the calls that the task wants. Returns whether one of them has failed already, so that
    /// the task can go on.
    fn send(&mut self, system: &mut System) -> bool {
        let mut has_failed = false;

        for Outgoing { start, slot } in self.link.outgoing.take() {
            match start(system) {
                Ok(id) => {
                    self.waiting.insert(id, slot);
                }
                Err(error) => {
                    slot.replace(Some(Err(error)));
                    has_failed = true;
                }
            }
        }

        has_failed
    }
}

/// The running tasks of a program, which all end with a `T`. Dropping this ends them.
pub struct Tasks<T> {
    /// Those that wait for an answer.
    running: Vec<Task<T>>,
}

impl<T> Default for Tasks<T> {
    fn default() -> Self {
        Self {
            running: Vec::new(),
        }
    }
}

impl<T: 'static> Tasks<T> {
    /// Starts a task. Returns its value if it is done already, which is so if it waits for nothing
    /// or no call can be sent.
    #[must_use]
    pub fn spawn(
        &mut self,
        system: &mut System,
        task: impl AsyncFnOnce(Link) -> T + 'static,
    ) -> Option<T> {
        let link = Link::default();
        let own = link.clone();
        let mut task = Task {
            future: Box::pin(async move { task(own).await }),
            link,
            waiting: BTreeMap::new(),
        };

        let value = task.resume(system);
        if value.is_none() {
            self.running.push(task);
        }

        value
    }

    /// Goes on with the task that waits for this answer, if there is one. Returns its value if it is
    /// done then.
    #[must_use]
    pub fn on_response(&mut self, response: &Response, system: &mut System) -> Option<T> {
        let mut tasks = self.running.iter_mut().enumerate();
        let (index, slot) =
            tasks.find_map(|(index, task)| Some((index, task.waiting.remove(&response.id)?)))?;
        slot.replace(Some(Ok(response.clone())));

        // A task that still waits for something stays.
        let value = self.running[index].resume(system)?;
        self.running.remove(index);

        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Effect, Handled, Host,
        request::{Answer, Request},
    };

    /// Adds one.
    const NEXT: Method<u8, u8> = Method::new("test:tasks/numbers#next");

    /// Has a number for this many calls.
    struct Numbers(u64);

    impl Host for Numbers {
        fn call(&mut self, request: Request<'_>) -> Answer {
            match request {
                Request::ReserveCall if self.0 > 0 => {
                    self.0 -= 1;
                    Answer::Call(Some(CallId(self.0)))
                }
                _ => Answer::Done,
            }
        }
    }

    /// The calls that were made.
    fn calls(system: System) -> Vec<(CallId, Vec<u8>)> {
        let effects = system.finish().into_iter();
        let call = |effect| match effect {
            Effect::Call { id, data, .. } => Some((id, data)),
            _ => None,
        };

        effects.filter_map(call).collect()
    }

    /// An answer to a call.
    fn answer(id: CallId, handled: Handled) -> Response {
        let data = handled.into_result().expect("it is an answer");

        Response { id, data }
    }

    /// Adds one twice.
    async fn twice(link: Link, number: u8) -> Result<u8, CallError> {
        let next = link.call(&Peer::DESKTOP, NEXT, number).await?;

        link.call(&Peer::DESKTOP, NEXT, next).await
    }

    /// Two tasks take turns, whatever the order of the answers. The second call of each one has the
    /// result of the first.
    #[test]
    fn tasks_take_turns() {
        let mut host = Numbers(4);
        let mut tasks = Tasks::default();
        let mut system = System::new(&mut host);
        for start in [10, 20] {
            let done = tasks.spawn(&mut system, async move |link| twice(link, start).await);
            assert_eq!(done, None);
        }
        let first = calls(system);
        assert_eq!(first, [(CallId(3), vec![10]), (CallId(2), vec![20])]);

        let mut system = System::new(&mut host);
        for id in [2_u8, 3, 3, 99] {
            let response = answer(CallId(id.into()), NEXT.answer(&(id + 100)));
            assert_eq!(tasks.on_response(&response, &mut system), None);
        }
        let second = calls(system);
        assert_eq!(second, [(CallId(1), vec![102]), (CallId(0), vec![103])]);

        let mut system = System::new(&mut host);
        let response = answer(CallId(0), NEXT.answer(&50));
        assert_eq!(tasks.on_response(&response, &mut system), Some(Ok(50)));
        let response = answer(CallId(1), Handled::Unknown);
        assert_eq!(
            tasks.on_response(&response, &mut system),
            Some(Err(CallError::Unknown))
        );
        assert!(tasks.running.is_empty());
    }

    /// Without room for a call, a task is done at once.
    #[test]
    fn busy_tasks_end() {
        let mut host = Numbers(0);
        let mut tasks = Tasks::default();
        let mut system = System::new(&mut host);

        let done = tasks.spawn(&mut system, async |link| twice(link, 1).await);
        assert_eq!(done, Some(Err(CallError::Busy)));
    }

    /// The same goes for a later call: the task stays until then, and ends with the error.
    #[test]
    fn later_calls_can_be_busy() {
        let mut host = Numbers(1);
        let mut tasks = Tasks::default();
        let mut system = System::new(&mut host);

        let done = tasks.spawn(&mut system, async |link| twice(link, 1).await);
        assert_eq!(done, None);
        let response = answer(CallId(0), NEXT.answer(&2));
        let done = tasks.on_response(&response, &mut system);
        assert_eq!(done, Some(Err(CallError::Busy)));
        assert!(tasks.running.is_empty());
    }
}
