//! Plays the sounds of programs, one at a time.

#[cfg(all(not(test), not(target_arch = "wasm32")))]
#[path = "sound/native.rs"]
mod backend;
#[cfg(test)]
#[path = "sound/silent.rs"]
mod backend;
#[cfg(all(not(test), target_arch = "wasm32"))]
#[path = "sound/web.rs"]
mod backend;

/// Plays a sound with one channel instead of the current one, or only stops that if there are no
/// samples. Does nothing if sounds cannot be played here.
pub fn play(rate: u32, samples: &[u8]) {
    let waves = samples.iter().copied().map(wave).collect();

    backend::play(rate, waves);
}

/// Turns a sample, where 128 is silence, into one between -1 and 1.
fn wave(sample: u8) -> f32 {
    (f32::from(sample) - 128.0) / 128.0
}

#[cfg(test)]
pub use backend::played;
