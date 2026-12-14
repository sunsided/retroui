//! Plays sounds with the default device of the system.

use std::{cell::RefCell, num::NonZero};

use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player, buffer::SamplesBuffer};

thread_local! {
    /// Opened by the first sound. `None` if there is no device, which is not tried again.
    static OUTPUT: Option<Output> = Output::open();
}

/// The device.
struct Output {
    /// Plays as long as it exists.
    device: MixerDeviceSink,
    /// The current sound, which stops when it is dropped.
    current: RefCell<Option<Player>>,
}

impl Output {
    /// Opens the default device.
    fn open() -> Option<Self> {
        let mut device = DeviceSinkBuilder::open_default_sink()
            .inspect_err(|error| eprintln!("There is no sound: {error}"))
            .ok()?;
        device.log_on_drop(false);

        Some(Self {
            device,
            current: RefCell::default(),
        })
    }
}

/// Plays a sound instead of the current one.
pub fn play(rate: u32, samples: Vec<f32>) {
    let Some(rate) = NonZero::new(rate) else {
        return;
    };

    OUTPUT.with(|output| {
        let Some(output) = output else {
            return;
        };
        let player = (!samples.is_empty()).then(|| {
            let player = Player::connect_new(output.device.mixer());
            player.append(SamplesBuffer::new(NonZero::<u16>::MIN, rate, samples));
            player
        });

        output.current.replace(player);
    });
}
