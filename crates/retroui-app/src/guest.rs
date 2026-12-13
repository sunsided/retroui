//! The side of the module, see [`abi`](crate::abi). Use it through [`export!`](crate::export).

use std::cell::RefCell;

use crate::{
    Host,
    abi::{Programs, Start},
    request::{Answer, Request},
};

/// Turns a crate of the type `cdylib` into a program that retroui can load.
///
/// It takes a function like the ones in the program groups of retroui, from [`System`] to a
/// boxed [`Application`]. The crate must not forbid unsafe code, which is needed for exports.
///
/// ```ignore
/// retroui_app::export!(|system| Box::new(Chess::new(system.seed())));
/// ```
///
/// [`System`]: crate::System
/// [`Application`]: crate::Application
#[macro_export]
macro_rules! export {
    ($start:expr) => {
        /// The version of the interface.
        #[expect(unsafe_code, reason = "the desktop finds this by name")]
        #[unsafe(no_mangle)]
        extern "C" fn retroui_version() -> u32 {
            $crate::abi::VERSION
        }

        /// Makes room for a call.
        #[expect(unsafe_code, reason = "the desktop finds this by name")]
        #[unsafe(no_mangle)]
        extern "C" fn retroui_buffer(length: u32) -> u32 {
            $crate::guest::buffer(length)
        }

        /// Carries out a call.
        #[expect(unsafe_code, reason = "the desktop finds this by name")]
        #[unsafe(no_mangle)]
        extern "C" fn retroui_handle() -> u64 {
            $crate::guest::handle($start)
        }
    };
}

#[expect(unsafe_code, reason = "the desktop provides these functions")]
#[link(wasm_import_module = "retroui")]
unsafe extern "C" {
    /// Carries out the request at this address. Returns the length of the answer.
    fn request(address: *const u8, length: usize) -> usize;

    /// Writes the last answer to this address, where there has to be enough room.
    fn answer(address: *mut u8);
}

thread_local! {
    /// The running programs. Modules only have one thread.
    static PROGRAMS: RefCell<Programs> = RefCell::default();
    /// Holds the current call, and then its outcome.
    static BUFFER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The desktop outside of the module.
struct Desktop;

impl Host for Desktop {
    fn call(&mut self, message: Request<'_>) -> Answer {
        let message = postcard::to_stdvec(&message).expect("requests can be encoded");

        // SAFETY: the desktop only reads the bytes of `message`.
        #[expect(unsafe_code, reason = "a call to the desktop")]
        let length = unsafe { request(message.as_ptr(), message.len()) };

        if length == 0 {
            return Answer::Done;
        }

        let mut bytes = vec![0; length];
        // SAFETY: the desktop writes exactly the number of bytes it has announced.
        #[expect(unsafe_code, reason = "a call to the desktop")]
        unsafe {
            answer(bytes.as_mut_ptr());
        }

        postcard::from_bytes(&bytes).unwrap_or(Answer::Done)
    }
}

/// Addresses and lengths, which have 32 bits in a module.
fn small(number: usize) -> u32 {
    u32::try_from(number).expect("the memory has 32 bits")
}

/// Makes room for a call and returns its address.
#[must_use]
pub fn buffer(length: u32) -> u32 {
    BUFFER.with_borrow_mut(|buffer| {
        buffer.clear();
        buffer.resize(usize::try_from(length).unwrap_or(0), 0);

        small(buffer.as_ptr().addr())
    })
}

/// Carries out the call in the buffer. Returns address and length of the outcome.
///
/// # Panics
/// If the call is damaged.
#[must_use]
pub fn handle(start: Start) -> u64 {
    let call = BUFFER.with_borrow(|buffer| postcard::from_bytes(buffer));
    let call = call.expect("the desktop speaks the same version");
    let outcome = PROGRAMS.with_borrow_mut(|programs| programs.handle(call, start, &mut Desktop));

    BUFFER.with_borrow_mut(|buffer| {
        *buffer = postcard::to_stdvec(&outcome).expect("outcomes can be encoded");

        u64::from(small(buffer.as_ptr().addr())) << 32 | u64::from(small(buffer.len()))
    })
}
