//! The control `Timer`.

use std::{collections::BTreeMap, ops::Range};

use retroui_basic::{
    Machine,
    object::{Class, Event, Property},
};

use crate::form;

/// When each timer makes its next event.
#[derive(Debug, Default)]
pub struct Timers {
    /// By the index of the object: its interval in milliseconds, and when the time is over.
    running: BTreeMap<u32, (f32, f64)>,
}

impl Timers {
    /// Forgets the timers among these objects, whose form is gone.
    pub fn forget(&mut self, controls: Range<u32>) {
        self.running.retain(|index, _| !controls.contains(index));
    }

    /// Makes the events of all timers whose time is over. `now` is in seconds. Returns how long the
    /// next one takes.
    ///
    /// A minimized window is not drawn, so its timers wait.
    pub fn advance(&mut self, machine: &mut Machine, form: u32, now: f64) -> Option<f32> {
        let mut next: Option<f64> = None;

        for index in form::controls(machine, form) {
            let timer = &machine.objects()[index as usize];
            let interval = timer.number(Property::Interval);
            if timer.class != Class::Timer || !timer.is(Property::Enabled) || interval <= 0.0 {
                self.running.remove(&index);
                continue;
            }

            let due = now + f64::from(interval) / 1000.0;
            let running = self.running.entry(index).or_insert((interval, due));
            #[expect(clippy::float_cmp, reason = "it is the same number or was changed")]
            let is_changed = running.0 != interval;
            if is_changed {
                *running = (interval, due);
            } else if running.1 <= now {
                machine.fire(index, Event::Timer);
                running.1 = due;
            }

            let left = running.1 - now;
            next = Some(next.map_or(left, |next| next.min(left)));
        }

        #[expect(clippy::cast_possible_truncation, reason = "intervals are short")]
        next.map(|seconds| seconds as f32)
    }
}
