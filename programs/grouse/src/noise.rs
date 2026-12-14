//! The sounds, which are made of noise and tones.

use std::{f32::consts::TAU, ops::Range};

use retroui_app::Random;

/// Samples per second.
pub const RATE: u16 = 11_025;

/// All sounds, as samples for [`System::play`](retroui_app::System::play).
pub struct Noises {
    /// A shot that hits nothing.
    pub shot: Vec<u8>,
    /// A shot, and what the bird has to say about it.
    pub hit: Vec<u8>,
    /// The trigger of an empty gun.
    pub click: Vec<u8>,
    /// Shells go into the gun.
    pub reload: Vec<u8>,
    /// The time is up.
    pub gong: Vec<u8>,
}

impl Noises {
    /// Makes all sounds.
    pub fn new() -> Self {
        let mut click = Track::new(0.06);
        click.knock(0.0, 0.5);
        let mut reload = Track::new(0.42);
        for (start, loudness) in [(0.0, 0.6), (0.06, 0.4), (0.26, 0.7), (0.31, 0.9)] {
            reload.knock(start, loudness);
        }
        let mut gong = Track::new(1.4);
        for (pitch, loudness) in [(196.0, 0.4), (294.0, 0.25), (523.0, 0.15), (811.0, 0.1)] {
            gong.tone(0.0..1.4, [pitch, pitch], loudness);
        }

        Self {
            shot: Track::with_shot(0.6).encode(),
            hit: Self::hit(),
            click: click.encode(),
            reload: reload.encode(),
            gong: gong.encode(),
        }
    }

    /// A shot with a squawk that falls.
    fn hit() -> Vec<u8> {
        let mut track = Track::with_shot(0.85);
        for (start, pitches) in [(0.14, [900.0, 1250.0]), (0.28, [1300.0, 420.0])] {
            let end = if start < 0.2 { 0.26 } else { 0.8 };
            for harmonic in [1.0, 2.0, 3.0] {
                let pitches = pitches.map(|pitch| pitch * harmonic);
                track.tone(start..end, pitches, 0.3 / harmonic);
            }
        }

        track.encode()
    }
}

/// A sound while it is made.
struct Track {
    /// The samples, from -1 to 1 or a little more.
    waves: Vec<f32>,
    /// Makes noise.
    random: Random,
}

impl Track {
    /// Silence for some seconds.
    fn new(seconds: f32) -> Self {
        Self {
            waves: vec![0.0; sample(seconds)],
            random: Random::new(1),
        }
    }

    /// A shot at the beginning of some seconds.
    fn with_shot(seconds: f32) -> Self {
        let mut track = Self::new(seconds);
        track.noise(0.0, 0.05, 1.3, 0.9);
        track.noise(0.0, 0.2, 2.2, 0.15);

        track
    }

    /// Adds noise that fades by about two thirds in each `fading` seconds. Less of `sharpness` makes
    /// it deeper.
    fn noise(&mut self, start: f32, fading: f32, loudness: f32, sharpness: f32) {
        let mut wave = 0.0;
        for (time, sum) in times().zip(&mut self.waves[sample(start)..]) {
            let part = u16::try_from(self.random.below(2001)).unwrap_or(0);
            wave += sharpness * (f32::from(part) / 1000.0 - 1.0 - wave);
            *sum += wave * loudness * (-time / fading).exp();
        }
    }

    /// Adds the sound of metal on metal.
    fn knock(&mut self, start: f32, loudness: f32) {
        self.noise(start, 0.008, loudness, 0.9);
        self.tone(start..start + 0.05, [2100.0, 1900.0], loudness * 0.4);
    }

    /// Adds a tone that fades, and goes from one pitch to another.
    fn tone(&mut self, range: Range<f32>, [from, to]: [f32; 2], loudness: f32) {
        let length = range.end - range.start;
        let waves = &mut self.waves[sample(range.start)..];
        let mut period = 0.0_f32;

        for (time, sum) in times().take_while(|time| *time < length).zip(waves) {
            let part = time / length;
            period = (period + (from + (to - from) * part) / f32::from(RATE)).fract();
            // Without a short beginning there would be a crack.
            let fading = (1.0 - part) * (time / 0.005).min(1.0);
            *sum += (period * TAU).sin() * loudness * fading;
        }
    }

    /// Turns the samples into bytes.
    fn encode(self) -> Vec<u8> {
        let byte = |wave: f32| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the result is between 8 and 248"
            )]
            let byte = (128.0 + 120.0 * wave.clamp(-1.0, 1.0)).round() as u8;

            byte
        };

        self.waves.into_iter().map(byte).collect()
    }
}

/// The times of all samples in seconds.
fn times() -> impl Iterator<Item = f32> {
    (0..u16::MAX).map(|index| f32::from(index) / f32::from(RATE))
}

/// The sample at a time in seconds.
fn sample(time: f32) -> usize {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "sounds are short, and no time is negative"
    )]
    let sample = (time * f32::from(RATE)) as usize;

    sample
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All sounds can be heard, and end in silence.
    #[test]
    fn sounds() {
        let Noises {
            shot,
            hit,
            click,
            reload,
            gong,
        } = Noises::new();

        for sound in [&shot, &hit, &click, &reload, &gong] {
            let loudest = sound.iter().map(|sample| sample.abs_diff(128)).max();
            assert!(loudest > Some(40), "{loudest:?}");
            assert!(sound[sound.len() - 1].abs_diff(128) < 8);
        }
        assert_ne!(shot, hit);
    }
}
