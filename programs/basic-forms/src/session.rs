//! A running program, wherever its windows are.

use retroui_app::{Border, Layout, Reply, System, Ui, Vec2, vec2};
use retroui_basic::{
    Fault, Image, Machine, Moment, Outside, Pause, Snippet, Value,
    object::{Event, Object, Property},
};

use crate::{
    dialog::Dialog,
    form::{self, Texts},
    timers::Timers,
};

/// How much a program may do in each frame. One of it takes up to 1200 of the 100 million instructions
/// that a module has for each call, and the largest form takes a third of those. It also takes about
/// half a microsecond, so that the desktop stays smooth.
pub const BUDGET: u32 = 30_000;
/// The smallest size that the user can give to a form.
const MIN_SIZE: Vec2 = vec2(80.0, 40.0);
/// Index of the form that is shown. It is always the first one.
pub const FORM: u32 = 0;

/// Lets a program see the desktop.
struct Desktop<'a, 'b> {
    /// The connection to it.
    system: &'a mut System<'b>,
    /// Gets what the program prints.
    output: &'a mut String,
}

impl Outside for Desktop<'_, '_> {
    fn print(&mut self, text: &str) {
        self.output.push_str(text);
    }

    fn time(&mut self) -> Moment {
        let time = self.system.time();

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

/// A program with everything around its machine.
pub struct Session {
    /// The program itself.
    pub machine: Machine,
    /// What the program has printed for whoever debugs it. Grows until somebody takes it.
    pub output: String,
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

impl Session {
    /// Prepares a program. Returns `None` if it has no form, as damaged ones may.
    #[must_use]
    pub fn new(image: Image) -> Option<Self> {
        let mut machine = Machine::new(image);
        if form::find(&machine, 0) != Some(FORM) {
            return None;
        }
        machine.fire(FORM, Event::Load);

        Some(Self {
            size: size(&machine),
            machine,
            output: String::new(),
            timers: Timers::default(),
            texts: Texts::default(),
            dialog: None,
            is_closing: false,
        })
    }

    /// The form.
    fn form(&self) -> &Object {
        &self.machine.objects()[FORM as usize]
    }

    /// The title of the window.
    #[must_use]
    pub fn title(&self) -> String {
        self.form().text(Property::Caption).to_string()
    }

    /// Size and border of the window.
    #[must_use]
    pub fn layout(&self) -> Layout {
        Layout {
            border: border(self.form()),
            client: self.size,
            min_client: MIN_SIZE.min(self.size),
        }
    }

    /// Draws the form and tells the machine what the user does.
    pub fn show(&mut self, ui: &mut Ui) {
        form::show(&mut self.machine, FORM, &mut self.texts, ui);
    }

    /// Draws the form as it is, without any reaction to the user.
    pub fn show_still(&self, ui: &mut Ui) {
        form::show_still(&self.machine, FORM, ui);
    }

    /// Carries out a line in a program that is paused, see [`Machine::execute`].
    ///
    /// # Errors
    /// Any error that the line causes.
    pub fn execute(&mut self, line: &Snippet, system: &mut System) -> Result<(), Fault> {
        let mut desktop = Desktop {
            system,
            output: &mut self.output,
        };

        self.machine.execute(line, &mut desktop)
    }

    /// Keeps window and form at the same size. The last one that changes it decides. Returns the new
    /// size for the window, if that has to change.
    pub fn fit(&mut self, window: Vec2) -> Option<Vec2> {
        let form = size(&self.machine);

        if window != self.size {
            for (property, length) in [(Property::Width, window.x), (Property::Height, window.y)] {
                // Windows are never too large for a form.
                let _ = self.machine.set(FORM, property, Value::Single(length));
            }
            self.size = window;
        } else if form != window && form != self.size {
            self.size = form;
            return Some(form);
        }

        None
    }

    /// Whether the user has to answer something first.
    #[must_use]
    pub const fn is_asking(&self) -> bool {
        self.dialog.is_some()
    }

    /// Makes the events of the timers. Only for frames that are drawn anyway.
    pub fn advance_timers(&mut self, ui: &mut Ui) {
        if self.dialog.is_some() {
            return;
        }

        if let Some(delay) = self.timers.advance(&mut self.machine, FORM, ui.now()) {
            ui.repaint_after(delay);
        }
    }

    /// Runs the program for a while and asks what it wants to know. Returns why it has paused. After
    /// [`Pause::Ended`] its windows have to go.
    pub fn advance(&mut self, system: &mut System) -> Pause {
        if self.dialog.is_some() {
            return Pause::Idle;
        }

        let was_idle = self.machine.is_idle();
        let mut desktop = Desktop {
            system,
            output: &mut self.output,
        };
        let pause = self.machine.run(BUDGET, &mut desktop);
        if !was_idle {
            // Something may look different now, or the program goes on.
            system.repaint_after(0.0);
        }

        let is_unloaded = self.is_closing && !self.machine.is_handling(Event::Unload);
        match pause {
            Pause::Ask(question) => {
                self.dialog = Some(Dialog::ask(question, &self.title(), system));
                Pause::Idle
            }
            Pause::Idle | Pause::Budget | Pause::DoEvents if is_unloaded => Pause::Ended,
            pause => pause,
        }
    }

    /// Goes on with the answer of a dialog.
    pub fn answer(&mut self, reply: Reply) {
        if let Some(dialog) = self.dialog.take() {
            self.machine.answer(dialog.answer(reply));
        }
    }

    /// Lets the form close. Returns whether that can happen at once, because the program does not get
    /// around to `Form_Unload`.
    pub fn close(&mut self) -> bool {
        if self.is_closing || !self.machine.can_start() {
            return true;
        }

        self.machine.fire(FORM, Event::Unload);
        self.is_closing = true;

        false
    }
}

/// The frame around a form.
#[must_use]
pub fn border(form: &Object) -> Border {
    match form.number(Property::BorderStyle) {
        3.0 => Border::Dialog,
        2.0 => Border::Sizable,
        _ => Border::Fixed,
    }
}

/// The size of the form without its frame.
fn size(machine: &Machine) -> Vec2 {
    let form = &machine.objects()[FORM as usize];

    vec2(form.number(Property::Width), form.number(Property::Height))
}
