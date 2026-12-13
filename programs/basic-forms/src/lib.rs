//! Runs compiled Visual Basic programs.
//!
//! [`Player`] is a program that shows the first form of an [`Image`] and runs the code behind it.
//! Everything about the form is inside of the [`Machine`]; [`form`] draws that and passes on what the
//! user does.
//!
//! ```mermaid
//! sequenceDiagram
//!     loop every frame
//!         Player->>form: show
//!         form->>Machine: set, fire
//!         Player->>Machine: run with a budget
//!         Machine-->>Player: Pause
//!     end
//!     Player->>desktop: dialogs, closing, the next frame
//! ```

#![forbid(unsafe_code)]

pub mod dialog;
pub mod form;
pub mod timers;

use retroui_app::{
    Align2, Application, Border, Closing, Color, Image as Icon, Layout, Reply, System, Ui, Vec2,
    vec2,
};
use retroui_basic::{
    Image, Machine, Moment, Outside, Pause, Value,
    object::{Event, Object, Property},
};

use dialog::Dialog;
use form::Texts;
use timers::Timers;

/// The icon of all programs: a form with a button.
pub const ICON: Icon = Icon::new(include_str!("../assets/icon.txt"));

/// How much a program may do in each frame. One of it takes up to 1200 of the 100 million instructions
/// that a module has for each call, and the largest form takes a third of those. It also takes about
/// half a microsecond, so that the desktop stays smooth.
pub const BUDGET: u32 = 30_000;
/// Comes before every encoded program. Changes whenever the encoding does.
const VERSION: u8 = 1;
/// The smallest size that the user can give to a form.
const MIN_SIZE: Vec2 = vec2(80.0, 40.0);

/// Encodes a program for [`Player::start`].
///
/// # Panics
/// Never, as all parts of a program can be encoded.
#[must_use]
pub fn encode(image: &Image) -> Vec<u8> {
    postcard::to_extend(image, vec![VERSION]).expect("programs can be encoded")
}

/// Decodes a program. Returns `None` if it is damaged, or was made for another version.
#[must_use]
pub fn decode(data: &[u8]) -> Option<Image> {
    let (VERSION, data) = data.split_first().map(|(version, data)| (*version, data))? else {
        return None;
    };

    postcard::from_bytes(data).ok()
}

/// Lets a program see the desktop.
pub struct Desktop<'a, 'b>(pub &'a mut System<'b>);

impl Outside for Desktop<'_, '_> {
    /// Nobody sees this in a finished program.
    fn print(&mut self, _text: &str) {}

    fn time(&mut self) -> Moment {
        let time = self.0.time();

        Moment {
            year: time.year,
            month: time.month,
            day: time.day,
            hour: time.hour,
            minute: time.minute,
            second: time.second,
        }
    }
}

/// A compiled program in its window.
pub struct Player {
    /// The program, unless it is missing or damaged.
    machine: Option<Machine>,
    /// The timers of the form.
    timers: Timers,
    /// What the user has seen of long texts.
    texts: Texts,
    /// The size of the window as it was last.
    size: Vec2,
    /// What the user is asked at the moment.
    dialog: Option<Dialog>,
    /// Whether the window closes as soon as `Form_Unload` is done.
    is_closing: bool,
}

/// Index of the form that is shown. It is always the first one.
const FORM: u32 = 0;

impl Player {
    /// Runs the program that was added to this module.
    pub fn start(system: &mut System) -> Self {
        let image = system.resource().and_then(|data| decode(&data));

        Self::new(image)
    }

    /// Runs a program, or tells that there is none.
    #[must_use]
    pub fn new(image: Option<Image>) -> Self {
        let machine = image.map(Machine::new);
        // Damaged programs may have no form at all.
        let machine = machine.filter(|machine| form::find(machine, 0) == Some(FORM));

        Self {
            size: machine.as_ref().map_or(vec2(320.0, 80.0), form_size),
            machine,
            timers: Timers::default(),
            texts: Texts::default(),
            dialog: None,
            is_closing: false,
        }
    }

    /// The form, if there is a program.
    fn form(&self) -> Option<&Object> {
        self.machine.as_ref()?.objects().get(FORM as usize)
    }

    /// Runs the program for a while, and does what it waits for.
    fn advance(&mut self, system: &mut System) {
        let Some(machine) = &mut self.machine else {
            return;
        };
        if self.dialog.is_some() {
            return;
        }

        let was_idle = machine.is_idle();
        let pause = machine.run(BUDGET, &mut Desktop(system));
        if !was_idle {
            // Something may look different now, or the program goes on.
            system.repaint_after(0.0);
        }

        let is_unloaded = self.is_closing && !machine.is_handling(Event::Unload);
        match pause {
            Pause::Ask(question) => {
                self.dialog = Some(Dialog::ask(question, &self.title(), system));
            }
            Pause::Failed(fault, place) => {
                self.dialog = Some(Dialog::fail(fault, place, &self.title(), system));
            }
            // There is no debugger, so `Stop` is the end as well.
            Pause::Ended | Pause::Break(_) => system.close(),
            _ if is_unloaded => system.close(),
            Pause::Idle | Pause::Budget | Pause::DoEvents => {}
        }
    }

    /// Keeps window and form at the same size. The last one that changes it decides.
    fn fit(&mut self, ui: &mut Ui) {
        let Some(machine) = &mut self.machine else {
            return;
        };
        let (window, form) = (ui.client().size(), form_size(machine));

        if window != self.size {
            for (property, length) in [(Property::Width, window.x), (Property::Height, window.y)] {
                // Windows are never too large for a form.
                let _ = machine.set(FORM, property, Value::Single(length));
            }
            self.size = window;
        } else if form != window && form != self.size {
            ui.resize(form);
            self.size = form;
        }
    }
}

/// The size of the form without its frame.
fn form_size(machine: &Machine) -> Vec2 {
    let form = &machine.objects()[FORM as usize];

    vec2(form.number(Property::Width), form.number(Property::Height))
}

impl Application for Player {
    fn title(&self) -> String {
        match self.form() {
            Some(form) => form.text(Property::Caption).to_string(),
            None => "Visual Basic".into(),
        }
    }

    fn icon(&self) -> Icon {
        ICON
    }

    fn layout(&self) -> Layout {
        let border = self.form().map(|form| form.number(Property::BorderStyle));

        Layout {
            border: match border {
                Some(3.0) => Border::Dialog,
                Some(2.0) => Border::Sizable,
                _ => Border::Fixed,
            },
            client: self.size,
            min_client: MIN_SIZE.min(self.size),
        }
    }

    fn on_start(&mut self, system: &mut System) {
        if let Some(machine) = &mut self.machine {
            machine.fire(FORM, Event::Load);
        }

        self.advance(system);
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.fit(ui);

        let Some(machine) = &mut self.machine else {
            let center = ui.client().center();
            let text = "This file contains no program.";
            ui.text(center, Align2::CENTER_CENTER, text, Color::BLACK);
            return;
        };

        form::show(machine, FORM, &mut self.texts, ui);
        if self.dialog.is_none()
            && let Some(delay) = self.timers.advance(machine, FORM, ui.now())
        {
            ui.repaint_after(delay);
        }

        self.advance(ui);
    }

    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        match (self.dialog.take(), &mut self.machine) {
            (Some(Dialog::Failure), _) => return system.close(),
            (Some(dialog), Some(machine)) => machine.answer(dialog.answer(reply)),
            _ => {}
        }

        self.advance(system);
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        let Some(machine) = &mut self.machine else {
            return Closing::Close;
        };
        // A program that is busy does not get around to it.
        if self.is_closing || !machine.can_start() {
            return Closing::Close;
        }

        machine.fire(FORM, Event::Unload);
        self.is_closing = true;
        self.advance(system);

        Closing::Keep
    }
}
