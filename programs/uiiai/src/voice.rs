//! The song of the cat, made of vowels.
//!
//! A voice is a buzz from the throat that the mouth changes: it makes some frequencies louder, which
//! are the _formants_. Where they are decides about the vowel.

use std::{f32::consts::TAU, iter};

/// Samples per second.
pub const RATE: u16 = 11_025;
/// How long a vowel is.
const VOWEL: u16 = 1500;
/// How often the mouth moves, in samples.
const MOVE: u16 = 50;
/// How many samples the voice takes to become loud, or quiet.
const FADE: f32 = 180.0;
/// How quickly the mouth gets to the next vowel: the part of the way with each movement.
const GLIDE: f32 = 0.35;
/// The widths of the formants in Hertz.
const WIDTHS: [f32; 3] = [180.0, 150.0, 200.0];
/// How much the buzz loses of its low frequencies. Without this, every vowel sounds like "u".
const SHARPNESS: f32 = 0.95;

/// The formants of the vowels in Hertz, for a small head.
const U: [f32; 3] = [400.0, 950.0, 2700.0];
/// See [`U`].
const I: [f32; 3] = [380.0, 2900.0, 3700.0];
/// See [`U`].
const A: [f32; 3] = [1050.0, 1650.0, 3200.0];

/// The song: the vowels with their pitch in Hertz, or pauses.
const SONG: [Option<([f32; 3], f32)>; 12] = [
    Some((U, 330.0)),
    Some((I, 392.0)),
    Some((I, 392.0)),
    Some((A, 440.0)),
    Some((I, 370.0)),
    None,
    Some((U, 330.0)),
    Some((I, 392.0)),
    Some((I, 415.0)),
    Some((I, 392.0)),
    Some((A, 440.0)),
    Some((I, 330.0)),
];

/// Makes the frequencies around one of them louder.
#[derive(Clone, Copy, Default)]
struct Formant {
    /// How much of the input and of the last two results is in the next one.
    factors: [f32; 3],
    /// The last two results.
    last: [f32; 2],
}

impl Formant {
    /// Changes the frequency.
    fn tune(&mut self, frequency: f32, width: f32) {
        let turn = TAU / f32::from(RATE);
        let fading = (-width * turn / 2.0).exp();
        let first = 2.0 * fading * (frequency * turn).cos();
        let second = -fading * fading;

        self.factors = [1.0 - first - second, first, second];
    }

    /// Filters a sample.
    fn filter(&mut self, sample: f32) -> f32 {
        let [input, first, second] = self.factors;
        let result = input * sample + first * self.last[0] + second * self.last[1];
        self.last = [result, self.last[0]];

        result
    }
}

/// How far the throat is open at a time of its period, from 0 to 1.
fn throat(time: f32) -> f32 {
    if time < 0.5 {
        let part = time / 0.5;
        part * part * (3.0 - 2.0 * part)
    } else if time < 0.7 {
        let part = (time - 0.5) / 0.2;
        1.0 - part * part
    } else {
        0.0
    }
}

/// How loud a vowel is at a time in samples.
fn loudness(time: f32) -> f32 {
    let end = f32::from(VOWEL) - time;

    (time.min(end) / FADE).min(1.0)
}

/// Sings. The samples are for [`System::play`](retroui_app::System::play).
pub fn sing() -> Vec<u8> {
    let mut formants = [Formant::default(); 3];
    let mut mouth = U;
    let mut period = 0.0;
    // The last opening of the throat, and how much it had changed.
    let (mut opening, mut change) = (0.0, 0.0);
    let mut waves = Vec::with_capacity(SONG.len() * usize::from(VOWEL));

    for note in SONG {
        let Some((vowel, pitch)) = note else {
            waves.extend(iter::repeat_n(0.0, VOWEL.into()));
            continue;
        };

        for time in 0..VOWEL {
            if time % MOVE == 0 {
                for index in 0..3 {
                    mouth[index] += GLIDE * (vowel[index] - mouth[index]);
                    formants[index].tune(mouth[index], WIDTHS[index]);
                }
            }

            // Every note falls a little, like those of a cat.
            let fall = 1.06 - 0.12 * f32::from(time) / f32::from(VOWEL);
            period = (period + pitch * fall / f32::from(RATE)).fract();
            let last = (opening, change);
            opening = throat(period);
            // Only changes of the pressure can be heard.
            change = opening - last.0;
            let buzz = change - SHARPNESS * last.1;

            let wave = formants
                .iter_mut()
                .fold(buzz, |wave, formant| formant.filter(wave));
            waves.push(wave * loudness(time.into()));
        }
    }

    encode(&waves)
}

/// Makes the vowels equally loud, as far as possible, and turns them into bytes.
fn encode(waves: &[f32]) -> Vec<u8> {
    let byte = |wave: f32| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the result is between 18 and 238"
        )]
        let byte = (128.0 + 110.0 * wave).round() as u8;

        byte
    };

    let vowels = waves.chunks(VOWEL.into()).flat_map(|vowel| {
        let peak = vowel
            .iter()
            .fold(0.0_f32, |peak, wave| peak.max(wave.abs()));
        let factor = if peak > 0.0 { 1.0 / peak } else { 0.0 };
        vowel.iter().map(move |wave| byte(wave * factor))
    });

    vowels.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How strong a frequency is in a vowel, by its place in the song.
    fn strength(song: &[u8], place: usize, frequency: f32) -> f32 {
        let vowel = song.chunks(VOWEL.into()).nth(place).unwrap();
        let mut sums = [0.0; 2];
        for (time, sample) in (0_u16..).zip(vowel) {
            let (sine, cosine) = (TAU * frequency * f32::from(time) / f32::from(RATE)).sin_cos();
            let wave = f32::from(*sample) - 128.0;
            sums[0] += wave * sine;
            sums[1] += wave * cosine;
        }

        sums[0].hypot(sums[1])
    }

    /// The strongest frequency around one of them, as harmonics move with the pitch.
    fn around(song: &[u8], place: usize, frequency: f32) -> f32 {
        let steps = (-12_i8..=12).map(|step| frequency + 25.0 * f32::from(step));

        steps.fold(0.0, |most, near| most.max(strength(song, place, near)))
    }

    /// The vowels are loud and differ, and the pause is silent.
    #[test]
    fn vowels() {
        let song = sing();
        assert_eq!(song.len(), 12 * usize::from(VOWEL));
        for (place, vowel) in song.chunks(VOWEL.into()).enumerate() {
            let is_silent = vowel.iter().all(|sample| *sample == 128);
            assert_eq!(is_silent, place == 5, "{place}");
            assert!(vowel[0].abs_diff(128) < 3 && vowel[usize::from(VOWEL) - 1].abs_diff(128) < 3);
        }

        // Only "a" is strong in the middle, and only "i" is strong far above it.
        let [u, i, a] = [0, 1, 3].map(|place| {
            [1200.0, 2900.0]
                .map(|frequency| around(&song, place, frequency) / around(&song, place, 400.0))
        });
        assert!(a[0] > 2.0 * u[0] && a[0] > 2.0 * i[0], "{u:?} {i:?} {a:?}");
        assert!(i[1] > 2.0 * u[1], "{u:?} {i:?} {a:?}");
    }
}
