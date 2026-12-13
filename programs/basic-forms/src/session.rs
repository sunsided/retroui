//! A running program, wherever its windows are.

use std::collections::BTreeMap;

use retroui_app::{Border, Layout, Reply, System, Ui, Vec2, files::file_name, vec2};
use retroui_basic::{
    Fault, Image, Machine, Moment, Outside, Pause, Place, Snippet, Value,
    object::{Class, Object, Property},
};

use crate::{
    dialog::Dialog,
    form::{self, View, menu_bar},
    timers::Timers,
};

/// How much a program may do in each frame. One of it takes up to 1200 of the 100 million instructions
/// that a module has for each call, and the largest form takes a third of those. It also takes about
/// half a microsecond, so that the desktop stays smooth.
pub const BUDGET: u32 = 30_000;
/// The smallest size that the user can give to a form.
const MIN_SIZE: Vec2 = vec2(80.0, 40.0);
/// Index of the form with which a program begins. It is always the first object.
pub const FORM: u32 = 0;

/// Lets a program see the desktop.
struct Desktop<'a, 'b> {
    /// The connection to it.
    system: &'a mut System<'b>,
    /// Gets what the program prints.
    output: &'a mut String,
    /// What the names of its files begin with, see [`Image::name`].
    name: &'a str,
}

impl Desktop<'_, '_> {
    /// The name that a file of the program has on the desktop, where each program only sees its own:
    /// `chess.scores.txt` for `scores.txt`.
    fn file(&self, name: &str) -> Result<String, Fault> {
        let name = format!("{}.{}", self.name, name.trim());
        let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);

        // This also refuses a name that is empty.
        file_name(&name, extension)
            .filter(|_| !self.name.is_empty() && !extension.is_empty())
            .ok_or(Fault::BAD_FILE_NAME)
    }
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

    fn text_width(&mut self, text: &str) -> Option<f32> {
        // Without a window it is 0.
        Some(self.system.text_width(text)).filter(|width| *width > 0.0)
    }

    fn read_file(&mut self, name: &str) -> Result<Option<String>, Fault> {
        let name = self.file(name)?;

        self.system.read_file(&name).map_err(|_| Fault::DEVICE)
    }

    fn write_file(&mut self, name: &str, text: &str) -> Result<(), Fault> {
        let name = self.file(name)?;
        let result = self.system.write_file(&name, text);

        result.map_err(|_| Fault::DISK_FULL)
    }

    fn remove_file(&mut self, name: &str) -> Result<(), Fault> {
        let name = self.file(name)?;

        self.system.remove_file(&name).map_err(|_| Fault::DEVICE)
    }
}

/// A program with everything around its machine.
pub struct Session {
    /// The program itself.
    pub machine: Machine,
    /// What the program has printed for whoever debugs it. Grows until somebody takes it.
    pub output: String,
    /// What the names of its files begin with.
    name: String,
    /// The timers of all forms.
    timers: Timers,
    /// What only belongs to the screen.
    view: View,
    /// The forms that have a window, with its size as it was last.
    windows: BTreeMap<u32, Vec2>,
    /// What the user is asked at the moment.
    dialog: Option<Dialog>,
    /// Whether the program has done all it wants for now. Before that, a form that it hides may be
    /// about to make room for another one.
    is_settled: bool,
}

/// What has to happen to the windows of a program.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// The forms that need a window.
    pub opened: Vec<u32>,
    /// Those whose window has to go.
    pub closed: Vec<u32>,
}

impl Session {
    /// Prepares a program, whose first form needs a window. Returns `None` if it has no form, as
    /// damaged ones may.
    #[must_use]
    pub fn new(image: Image) -> Option<Self> {
        let name = image.name.clone();
        let mut machine = Machine::new(image);
        if machine.objects().first()?.class != Class::Form {
            return None;
        }
        machine.open(FORM);

        Some(Self {
            windows: BTreeMap::from([(FORM, size(&machine, FORM))]),
            machine,
            output: String::new(),
            name,
            timers: Timers::default(),
            view: View::default(),
            dialog: None,
            is_settled: false,
        })
    }

    /// The title of the window of a form.
    #[must_use]
    pub fn title(&self, form: u32) -> String {
        let form = &self.machine.objects()[form as usize];

        form.text(Property::Caption).to_string()
    }

    /// Size and border of the window of a form.
    #[must_use]
    pub fn layout(&self, form: u32) -> Layout {
        let client = size(&self.machine, form);

        Layout {
            border: border(&self.machine.objects()[form as usize]),
            client,
            min_client: MIN_SIZE.min(client),
        }
    }

    /// All forms that have a window.
    pub fn windows(&self) -> impl Iterator<Item = u32> {
        self.windows.keys().copied()
    }

    /// Whether a form has a window.
    #[must_use]
    pub fn has_window(&self, form: u32) -> bool {
        self.windows.contains_key(&form)
    }

    /// Finds out which windows have to open or close since the last time. All of them have to close
    /// after [`Pause::Ended`].
    pub fn update_windows(&mut self) -> Changes {
        let visible = self.machine.visible();
        let mut changes = Changes::default();

        for form in &visible {
            if !self.windows.contains_key(form) {
                self.windows.insert(*form, size(&self.machine, *form));
                changes.opened.push(*form);
            }
        }
        if self.is_settled {
            let gone = self.windows.keys().filter(|form| !visible.contains(form));
            changes.closed = gone.copied().collect();
        }
        for form in &changes.closed {
            self.windows.remove(form);
        }
        if !changes.closed.is_empty() {
            self.timers.clean(&self.machine);
        }

        changes
    }

    /// The dialog that the user has to close before this form.
    #[must_use]
    pub fn blocker(&self, form: u32) -> Option<u32> {
        self.machine.dialog().filter(|dialog| *dialog != form)
    }

    /// Draws a form and tells the machine what the user does, unless something else has to be
    /// answered first. Then come the events of the timers.
    ///
    /// If the program `is_paused`, nothing happens at all.
    pub fn show(&mut self, form: u32, is_paused: bool, ui: &mut Ui) {
        let is_asking = self.dialog.is_some();
        let is_blocked = is_paused || is_asking || self.blocker(form).is_some();
        form::show(&mut self.machine, form, &mut self.view, is_blocked, ui);

        if !is_paused
            && !is_asking
            && let Some(delay) = self.timers.advance(&mut self.machine, form, ui.now())
        {
            ui.repaint_after(delay);
        }
    }

    /// Carries out a line in a program that is paused, see [`Machine::execute`].
    ///
    /// # Errors
    /// Any error that the line causes.
    pub fn execute(&mut self, line: &Snippet, system: &mut System) -> Result<(), Fault> {
        let mut desktop = Desktop {
            system,
            output: &mut self.output,
            name: &self.name,
        };

        self.machine.execute(line, &mut desktop)
    }

    /// Keeps a form and its window at the same size. The last one that changes it decides. Returns the
    /// new size for the window, if that has to change.
    pub fn fit(&mut self, form: u32, window: Vec2) -> Option<Vec2> {
        let last = self.windows.get_mut(&form)?;
        let wanted = size(&self.machine, form);

        if window != *last {
            *last = window;
            let height = window.y - bar_height(&self.machine, form);
            for (property, length) in [(Property::Width, window.x), (Property::Height, height)] {
                // Windows are never too large for a form.
                let _ = self.machine.set(form, property, Value::Single(length));
            }
        } else if wanted != window {
            *last = wanted;
            return Some(wanted);
        }

        None
    }

    /// Whether the user has to answer something first.
    #[must_use]
    pub const fn is_asking(&self) -> bool {
        self.dialog.is_some()
    }

    /// Writes what is not in the files of the program yet. This has to happen before a program is dropped
    /// that has not ended on its own.
    ///
    /// # Errors
    /// The first problem.
    pub fn close_files(&mut self, system: &mut System) -> Result<(), Fault> {
        let mut desktop = Desktop {
            system,
            output: &mut self.output,
            name: &self.name,
        };

        self.machine.close_files(&mut desktop)
    }

    /// Runs the program for a while and asks what it wants to know. Returns why it has paused. After
    /// [`Pause::Ended`] its windows have to go, which also happens when no form is visible any more.
    pub fn advance(&mut self, system: &mut System) -> Pause {
        if self.dialog.is_some() {
            return Pause::Idle;
        }

        let was_idle = self.machine.is_idle();
        let mut desktop = Desktop {
            system,
            output: &mut self.output,
            name: &self.name,
        };
        let pause = self.machine.run(BUDGET, &mut desktop);
        if !was_idle {
            // Something may look different now, or the program goes on.
            system.repaint_after(0.0);
        }

        self.is_settled = matches!(pause, Pause::Idle | Pause::DoEvents);
        let pause = match pause {
            Pause::Ask(question) => {
                let title = self.title(FORM);
                self.dialog = Some(Dialog::ask(question, &title, system));
                Pause::Idle
            }
            _ if self.is_settled && self.machine.visible().is_empty() => Pause::Ended,
            pause => pause,
        };

        match pause {
            Pause::Ended => match self.close_files(system) {
                Ok(()) => Pause::Ended,
                Err(fault) => Pause::Failed(fault, self.last_place()),
            },
            Pause::Failed(..) => {
                // The user only learns of the first error, after which the program is over.
                let _ = self.close_files(system);
                pause
            }
            pause => pause,
        }
    }

    /// Where the program is, or its first line if nothing is running.
    fn last_place(&self) -> Place {
        let places = self.machine.places();

        places
            .first()
            .copied()
            .unwrap_or(Place { unit: 0, line: 1 })
    }

    /// Goes on with the answer of a dialog.
    pub fn answer(&mut self, reply: Reply) {
        if let Some(dialog) = self.dialog.take() {
            self.machine.answer(dialog.answer(reply));
        }
    }

    /// Lets the user close a form. Returns whether the whole program has to end, because it did not
    /// even get around to `Form_Unload` since the last time.
    pub fn close(&mut self, form: u32) -> bool {
        if self.dialog.is_some() || self.blocker(form).is_some() {
            return false;
        }

        !self.machine.close(form)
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

/// The size of the window of a form without its frame. The menu bar is no part of the form.
fn size(machine: &Machine, form: u32) -> Vec2 {
    let object = &machine.objects()[form as usize];
    let height = object.number(Property::Height) + bar_height(machine, form);

    vec2(object.number(Property::Width), height)
}

/// The height of the menu bar of a form, which is 0 without one.
fn bar_height(machine: &Machine, form: u32) -> f32 {
    if menu_bar::is_shown(machine, form) {
        menu_bar::HEIGHT
    } else {
        0.0
    }
}
