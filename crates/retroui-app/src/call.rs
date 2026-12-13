//! Calls: functions that programs offer to each other.
//!
//! A [`Method`] names such a function and its types. Both sides share it, usually as a constant in
//! a crate of its own. One program calls it with [`System::call`], the other one answers in
//! [`Application::on_call`]:
//!
//! ```mermaid
//! sequenceDiagram
//!     participant A as Program A
//!     participant D as Desktop
//!     participant B as Program B
//!     A->>D: call(peer, TOTAL, 2026)
//!     D->>B: on_call
//!     alt it answers
//!         B->>D: TOTAL.answer(42)
//!         D->>A: on_response: Ok(42)
//!     else it closes or crashes
//!         D->>A: on_response: Err(Gone)
//!     end
//! ```
//!
//! Nothing waits for an answer, as the whole desktop would wait too. But every call gets exactly
//! one, unless the other side keeps it open with [`Handled::Later`].
//!
//! ```
//! use retroui_app::{Handled, Invocation, Method};
//!
//! /// The total of a year.
//! const TOTAL: Method<u16, i64> = Method::new("example:ledger/totals#total");
//!
//! /// What a ledger does in `on_call`.
//! fn on_call(call: &Invocation) -> Handled {
//!     match call.arguments(TOTAL) {
//!         Some(2026) => TOTAL.answer(&42),
//!         Some(year) => Handled::Refused(format!("There are no entries for {year}.")),
//!         None => Handled::Unknown,
//!     }
//! }
//! ```
//!
//! [`Application::on_call`]: crate::Application::on_call
//! [`System::call`]: crate::System::call

use std::marker::PhantomData;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{MAX_MESSAGE, Peer};

/// How many bytes the name of a method may have.
pub const MAX_METHOD: usize = 200;

/// A function of a program that others can call, with arguments `A` and the result `R`.
///
/// The name follows WIT, as in `example:ledger/totals#total`: who defines it, then the package, the
/// interface and the function. So it never means something else in another program. Only use types
/// that WIT can express, which excludes maps and recursion.
pub struct Method<A, R> {
    /// The full name.
    name: &'static str,
    /// The types that both sides agree on.
    types: PhantomData<fn(A) -> R>,
}

impl<A, R> Clone for Method<A, R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<A, R> Copy for Method<A, R> {}

impl<A, R> Method<A, R> {
    /// Names a method.
    ///
    /// # Panics
    /// If the name is longer than [`MAX_METHOD`], which the compiler notices for constants.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        assert!(name.len() <= MAX_METHOD, "the name is too long");

        Self {
            name,
            types: PhantomData,
        }
    }

    /// The full name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        self.name
    }
}

impl<A, R: Serialize> Method<A, R> {
    /// Answers a call of this method. A result longer than [`MAX_MESSAGE`] is refused.
    pub fn answer(self, result: &R) -> Handled {
        encode(result).map_or_else(
            || Handled::Refused("The answer is too long.".into()),
            Handled::Answer,
        )
    }
}

/// Encodes arguments or a result, unless that is longer than [`MAX_MESSAGE`].
pub(crate) fn encode(value: &impl Serialize) -> Option<Vec<u8>> {
    let bytes = postcard::to_stdvec(value).ok();

    bytes.filter(|bytes| bytes.len() <= MAX_MESSAGE)
}

/// Decodes arguments or a result, where nothing may be left over.
fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    match postcard::take_from_bytes(bytes) {
        Ok((value, [])) => Some(value),
        _ => None,
    }
}

/// Identifies a call. The desktop never uses a number again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CallId(pub u64);

/// Why a call has no result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CallError {
    /// The other window does not exist, or went away before it answered.
    Gone,
    /// There are too many calls at the moment.
    Busy,
    /// The other side does not know the method, or not with these types.
    Unknown,
    /// The other side or the user does not want it, with the reason.
    Refused(String),
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Gone => "The program is not running.",
            Self::Busy => "There is too much to do.",
            Self::Unknown => "The program does not know how to do that.",
            Self::Refused(reason) => reason,
        })
    }
}

impl std::error::Error for CallError {}

/// A call that has arrived.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invocation {
    /// Who calls. The desktop fills this in, so nobody can pose as someone else.
    pub from: Peer,
    /// Identifies the call, for [`System::respond`](crate::System::respond).
    pub id: CallId,
    /// The name of the method.
    pub method: String,
    /// The encoded arguments.
    pub data: Vec<u8>,
}

impl Invocation {
    /// The arguments if this is a call of `method`, and they have the right type.
    #[must_use]
    pub fn arguments<A: DeserializeOwned, R>(&self, method: Method<A, R>) -> Option<A> {
        (self.method == method.name)
            .then(|| decode(&self.data))
            .flatten()
    }
}

/// What a program does with a call.
#[derive(Clone, Debug, PartialEq, Eq)]
#[must_use]
pub enum Handled {
    /// It has an encoded result, see [`Method::answer`].
    Answer(Vec<u8>),
    /// It does not want to, for this reason.
    Refused(String),
    /// It answers with [`System::respond`](crate::System::respond) at another time. Until then the
    /// caller gets nothing.
    Later,
    /// It does not know the method or its arguments.
    Unknown,
}

impl Handled {
    /// Only for those who run programs: the result for the caller, if there is one already.
    #[must_use]
    pub fn into_result(self) -> Option<Result<Vec<u8>, CallError>> {
        match self {
            Self::Answer(data) => Some(Ok(data)),
            Self::Refused(reason) => Some(Err(CallError::Refused(reason))),
            Self::Later => None,
            Self::Unknown => Some(Err(CallError::Unknown)),
        }
    }
}

/// The answer to a call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Response {
    /// The call, as returned by [`System::call`](crate::System::call).
    pub id: CallId,
    /// The encoded result, see [`Response::result`].
    pub data: Result<Vec<u8>, CallError>,
}

impl Response {
    /// The result, if this is the answer to a call of `method`.
    ///
    /// # Errors
    /// Why there is none. If it has another type, that is [`CallError::Unknown`].
    pub fn result<A, R: DeserializeOwned>(&self, _method: Method<A, R>) -> Result<R, CallError> {
        let data = self.data.as_ref().map_err(Clone::clone)?;

        decode(data).ok_or(CallError::Unknown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Takes a number and a text.
    const REPEAT: Method<(u32, String), String> = Method::new("test:call/text#repeat");
    /// Has the same name, but other types.
    const OTHER: Method<String, u64> = Method::new(REPEAT.name());

    /// Values arrive as they were sent, and other types or names are noticed.
    #[test]
    fn values_have_types() {
        let arguments = (3, String::from("größe"));
        let mut call = Invocation {
            from: Peer {
                window: 1,
                module: None,
            },
            id: CallId(5),
            method: REPEAT.name().into(),
            data: encode(&arguments).expect("it is short"),
        };
        assert_eq!(call.arguments(REPEAT), Some(arguments));
        assert_eq!(call.arguments(OTHER), None);
        call.method.push('s');
        assert_eq!(call.arguments(REPEAT), None);

        let data = REPEAT.answer(&"abc".into()).into_result();
        let response = Response {
            id: CallId(5),
            data: data.expect("it has answered"),
        };
        assert_eq!(response.result(REPEAT).as_deref(), Ok("abc"));
        assert_eq!(response.result(OTHER), Err(CallError::Unknown));
    }

    /// What is too long is never sent.
    #[test]
    fn answers_have_a_limit() {
        let answer = REPEAT.answer(&"x".repeat(MAX_MESSAGE));

        assert!(matches!(answer, Handled::Refused(_)));
    }
}
