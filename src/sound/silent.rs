//! Only remembers sounds, so that tests make no noise and need no loudspeakers.

use std::cell::RefCell;

thread_local! {
    /// How many samples each sound had.
    static PLAYED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Remembers a sound.
#[expect(
    clippy::needless_pass_by_value,
    reason = "the others need it like this"
)]
pub fn play(_rate: u32, samples: Vec<f32>) {
    PLAYED.with_borrow_mut(|played| played.push(samples.len()));
}

/// How many samples each sound had since the last call.
pub fn played() -> Vec<usize> {
    PLAYED.take()
}
