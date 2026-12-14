//! Plays sounds with the Web Audio API.

use std::cell::RefCell;

use eframe::wasm_bindgen::JsValue;
use web_sys::{AudioContext, AudioScheduledSourceNode};

thread_local! {
    /// Made by the first sound. Browsers allow it only after the user has clicked something, and
    /// that is how programs start.
    static CONTEXT: Option<AudioContext> = AudioContext::new().ok();
    /// The current sound.
    static CURRENT: RefCell<Option<AudioScheduledSourceNode>> = const { RefCell::new(None) };
}

/// Plays a sound instead of the current one.
pub fn play(rate: u32, mut samples: Vec<f32>) {
    if let Some(old) = CURRENT.take() {
        // It may have ended already.
        let _ = old.stop();
    }
    if samples.is_empty() {
        return;
    }

    CONTEXT.with(|context| {
        let new = context
            .as_ref()
            .and_then(|context| start(context, rate, &mut samples).ok());
        CURRENT.set(new);
    });
}

/// Starts a sound.
fn start(
    context: &AudioContext,
    rate: u32,
    samples: &mut [f32],
) -> Result<AudioScheduledSourceNode, JsValue> {
    let length = u32::try_from(samples.len()).map_err(|_| JsValue::NULL)?;
    #[expect(
        clippy::cast_precision_loss,
        reason = "rates are far below the limit of exact numbers"
    )]
    let buffer = context.create_buffer(1, length, rate as f32)?;
    buffer.copy_to_channel(samples, 0)?;

    let source = context.create_buffer_source()?;
    source.set_buffer(Some(&buffer));
    source.connect_with_audio_node(&context.destination())?;
    source.start()?;
    // The browser may have paused everything in the meantime.
    let _ = context.resume()?;

    Ok(source.into())
}
