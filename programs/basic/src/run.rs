//! The running program inside of Basic Workshop, and its debugger.
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Running: Start
//!     Running --> Paused: breakpoint, step, Stop, Break
//!     Running --> Failed: error
//!     Paused --> Running: Continue, Step
//!     Running --> [*]: End
//!     Paused --> [*]: End
//!     Failed --> [*]: End
//! ```

mod immediate;
mod listing;

use std::collections::BTreeSet;

use basic_forms::{
    failure,
    session::{FORM, Session},
};
use retroui_app::{
    Border, Layout, Rect, Reply, System, Ui, Vec2, WindowId,
    dialogs::MessageBox,
    pos2, vec2,
    windows::{self, Child, Window, Windows},
};
use retroui_basic::{Debugger, Pause, Place, Problem, Project, Step};

use crate::ICON;
use immediate::Immediate;
use listing::Listing;

/// Height of the Immediate window.
const IMMEDIATE: f32 = 120.0;

/// What is in a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pane {
    /// A form of the program, by its index.
    Form(u32),
    /// The code, see [`Listing`].
    Code,
    /// See [`Immediate`].
    Immediate,
    /// Expressions with their values.
    Watches,
}

/// Why the program does not go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stopped {
    /// The statement that comes next, or that has failed.
    place: Place,
    /// Whether there was an error, after which it cannot go on.
    has_failed: bool,
}

/// The program with its windows. Those of the [`Workshop`](crate::workshop::Workshop) are not there
/// in the meantime.
pub struct Run {
    /// The program.
    session: Session,
    /// Understands lines that are typed.
    debugger: Debugger,
    /// All windows.
    windows: Windows<Pane>,
    /// The place for them. `None` until they are in it for the first time.
    area: Option<Vec2>,
    /// Why the program is paused, if so.
    stopped: Option<Stopped>,
    /// The code.
    listing: Listing,
    /// What was printed.
    immediate: Immediate,
    /// A line that was typed, until it can be carried out.
    typed: Option<String>,
    /// The expressions with their values at the moment.
    watched: Vec<String>,
    /// Whether the form was closed while the program did not get around to that.
    is_closed: bool,
}

/// What has happened to a program.
pub enum News {
    /// It is over.
    Ended,
    /// It has failed. This is the message for the user.
    Failed(MessageBox),
}

impl Run {
    /// Compiles the program of a project with this name and opens its first form. It pauses in front of its first statement if
    /// `is_stepping`.
    ///
    /// # Errors
    /// Describes the first problem in the code.
    pub fn start(
        name: &str,
        project: &Project,
        breakpoints: &BTreeSet<Place>,
        is_stepping: bool,
    ) -> Result<Option<Self>, Problem> {
        let (mut image, debugger) = project.compile_for_debugger()?;
        // Basic Workshop may only use files that are named like itself.
        image.name = format!("winbas.{}", if name.is_empty() { "untitled" } else { name });
        let Some(mut session) = Session::new(image) else {
            return Ok(None);
        };
        session.machine.set_breakpoints(breakpoints.clone());
        if is_stepping {
            session.machine.pause_after(Step::Into);
        }

        Ok(Some(Self {
            session,
            debugger,
            windows: windows::windows(),
            area: None,
            stopped: None,
            listing: Listing::new(project),
            immediate: Immediate::default(),
            typed: None,
            watched: Vec::new(),
            is_closed: false,
        }))
    }

    /// Writes what is not in the files of the program yet. It has to be over after that.
    pub fn close_files(&mut self, system: &mut System) {
        // The user wants it to end in any case.
        let _ = self.session.close_files(system);
    }

    /// Opens the Immediate window at the bottom, and the form in front of it.
    fn arrange(&mut self, area: Vec2) {
        self.windows.set_area(area);

        let size = vec2((area.x - 10.0).clamp(160.0, 560.0), IMMEDIATE);
        let immediate = self.open(Pane::Immediate, size);
        let top = (area.y - IMMEDIATE - 30.0).max(0.0);
        self.windows.move_to(immediate, pos2(0.0, top));

        self.open_form(FORM);
    }

    /// Opens the window of a form.
    fn open_form(&mut self, form: u32) {
        let child = Child {
            title: self.session.title(form),
            icon: ICON,
            content: Pane::Form(form),
        };

        self.windows.open(child, self.session.layout(form), None);
    }

    /// Opens and closes the windows of forms, as the program wants.
    fn update_forms(&mut self) {
        let changes = self.session.update_windows();

        for form in changes.closed {
            if let Some(window) = self.find(Pane::Form(form)) {
                self.windows.remove(window);
            }
        }
        for form in changes.opened {
            self.open_form(form);
        }
    }

    /// Opens a window of the debugger.
    fn open(&mut self, pane: Pane, client: Vec2) -> WindowId {
        let title = match pane {
            Pane::Form(_) | Pane::Code => "Code",
            Pane::Immediate => "Immediate",
            Pane::Watches => "Watches",
        };
        let child = Child {
            title: title.into(),
            icon: ICON,
            content: pane,
        };
        let layout = Layout {
            border: Border::Sizable,
            client,
            min_client: vec2(120.0, 60.0),
        };

        self.windows.open(child, layout, None)
    }

    /// The window with this content.
    fn find(&self, pane: Pane) -> Option<WindowId> {
        let windows = self.windows.by_age().into_iter();
        let mut found = windows.filter(|window| window.content.content == pane);

        found.next().map(Window::id)
    }

    /// Brings a window of the debugger to the front, which is opened if necessary.
    fn raise(&mut self, pane: Pane, client: Vec2) {
        let id = self.find(pane).unwrap_or_else(|| self.open(pane, client));

        self.windows.switch_to(id);
    }

    /// Draws all windows.
    pub fn show(&mut self, breakpoints: &BTreeSet<Place>, area: Rect, ui: &mut Ui) {
        if self.area.replace(area.size()).is_none() {
            self.arrange(area.size());
        }
        self.name_windows();

        let next = self.stopped.map(|stopped| stopped.place);
        let (session, listing) = (&mut self.session, &mut self.listing);
        let (immediate, watched) = (&mut self.immediate, &self.watched);
        let mut resized = Vec::new();
        let mut blocker = None;
        let mut typed = None;
        let closing = ui.windows(area, &mut self.windows, |ui, pane| match pane {
            Pane::Form(form) => {
                let size = session.fit(*form, ui.client().size());
                resized.extend(size.map(|size| (*form, size)));
                session.show(*form, next.is_some(), ui);
                blocker = blocker.or(session.blocker(*form).filter(|_| ui.is_active()));
            }
            Pane::Code => listing.show(next, breakpoints, ui),
            Pane::Immediate => typed = immediate.show(next.is_some(), ui),
            Pane::Watches => {
                let lines = watched.iter().map(String::as_str).collect();
                ui.list_box("watches", ui.client(), lines, None);
            }
        });
        self.typed = typed;

        if let Some(window) = blocker.and_then(|form| self.find(Pane::Form(form))) {
            self.windows.switch_to(window);
        }
        for (form, size) in resized {
            if let Some(window) = self.find(Pane::Form(form)) {
                self.windows.resize(window, size);
            }
        }
        for id in closing {
            match self.windows.get(id).map(|window| window.content.content) {
                Some(Pane::Form(form)) => {
                    // A paused program does not get around to anything.
                    self.is_closed |= self.stopped.is_some() || self.session.close(form);
                }
                _ => self.windows.minimize(id),
            }
        }
    }

    /// Keeps the titles up to date.
    fn name_windows(&mut self) {
        let forms = self.session.windows();
        let mut titles: Vec<_> = forms
            .map(|form| (Pane::Form(form), self.session.title(form)))
            .collect();
        titles.push((Pane::Code, self.listing.title()));

        for (pane, title) in titles {
            if let Some(id) = self.find(pane)
                && let Some(window) = self.windows.get_mut(id)
            {
                window.content.title = title;
            }
        }
    }

    /// Runs the program for a while, unless it is paused. Returns what has happened that concerns
    /// others. `watches` are expressions whose values the user wants to see.
    pub fn advance(&mut self, watches: &[String], system: &mut System) -> Option<News> {
        if self.is_closed {
            return Some(News::Ended);
        }
        if let Some(line) = self.typed.take() {
            self.execute(&line, system);
            self.watch(watches, system);
            system.repaint_after(0.0);
        }
        if self.stopped.is_some() {
            return None;
        }

        let pause = self.session.advance(system);
        self.take_output();
        self.update_forms();

        match pause {
            Pause::Failed(fault, place) => {
                let message = failure(&self.session.title(FORM), fault, place);
                self.stop(place, true, watches, system);

                Some(News::Failed(message))
            }
            Pause::Break(place) => {
                self.stop(place, false, watches, system);

                None
            }
            Pause::Ended => Some(News::Ended),
            _ => None,
        }
    }

    /// Shows where the program is paused.
    fn stop(&mut self, place: Place, has_failed: bool, watches: &[String], system: &mut System) {
        self.stopped = Some(Stopped { place, has_failed });
        self.listing.selected = place;
        self.raise(Pane::Code, vec2(440.0, 220.0));

        self.watch(watches, system);
        system.repaint_after(0.0);
    }

    /// Takes over what the program has printed.
    fn take_output(&mut self) {
        let output = std::mem::take(&mut self.session.output);

        self.immediate.print(&output);
    }

    /// Carries out a line that was typed.
    fn execute(&mut self, line: &str, system: &mut System) {
        let result = self.evaluate(line, system);
        self.take_output();

        if let Err(problem) = result {
            self.immediate.print_line(&problem);
        }
    }

    /// Carries out a line in the paused procedure. What it prints is in the output of the session.
    fn evaluate(&mut self, line: &str, system: &mut System) -> Result<(), String> {
        let procedure = self.session.machine.procedure();
        let procedure = procedure.ok_or("No procedure is running.")?;
        // Here it is clear where to print, unless that is a file.
        let line = line.trim_start();
        let printed = line
            .get(..6)
            .filter(|word| word.eq_ignore_ascii_case("print "))
            .filter(|_| !line[6..].trim_start().starts_with('#'))
            .map(|_| format!("? {}", &line[6..]));
        let snippet = self
            .debugger
            .compile(printed.as_deref().unwrap_or(line), procedure)?;

        self.session
            .execute(&snippet, system)
            .map_err(|fault| fault.to_string())
    }

    /// Finds out the values of expressions, if the program is paused.
    pub fn watch(&mut self, watches: &[String], system: &mut System) {
        if self.stopped.is_none() {
            return;
        }

        self.watched.clear();
        for watch in watches {
            let result = self.evaluate(&format!("? {watch}"), system);
            let printed = std::mem::take(&mut self.session.output);
            let value = match result {
                Ok(()) => printed.trim().to_owned(),
                Err(problem) => format!("<{problem}>"),
            };
            self.watched.push(format!("{watch} = {value}"));
        }
        if !watches.is_empty() && self.find(Pane::Watches).is_none() {
            let code = self.find(Pane::Code);
            let watches = self.open(Pane::Watches, vec2(200.0, 100.0));
            let width = self.area.map_or(0.0, |area| area.x);
            self.windows
                .move_to(watches, pos2((width - 220.0).max(0.0), 0.0));
            if let Some(code) = code {
                self.windows.switch_to(code);
            }
        }
    }

    /// Whether the program is paused.
    pub const fn is_paused(&self) -> bool {
        self.stopped.is_some()
    }

    /// Whether the program can go on.
    pub fn can_go_on(&self) -> bool {
        self.stopped.is_some_and(|stopped| !stopped.has_failed)
    }

    /// Where the program has failed.
    pub fn failed(&self) -> Option<Place> {
        let failed = self.stopped.filter(|stopped| stopped.has_failed);

        failed.map(|stopped| stopped.place)
    }

    /// Lets a paused program go on, perhaps only for a step.
    pub fn go_on(&mut self, step: Option<Step>) {
        if !self.can_go_on() {
            return;
        }

        self.stopped = None;
        if let Some(step) = step {
            self.session.machine.pause_after(step);
            return;
        }

        let form = self.session.windows().last();
        if let Some(window) = form.and_then(|form| self.find(Pane::Form(form))) {
            self.windows.switch_to(window);
        }
    }

    /// Pauses the program at its next statement.
    pub fn interrupt(&mut self) {
        self.session.machine.pause_after(Step::Into);
    }

    /// The line that is selected in the code, if that can be seen.
    pub fn selected(&self) -> Option<Place> {
        self.find(Pane::Code).map(|_| self.listing.selected)
    }

    /// Changes the lines where the program pauses.
    pub fn set_breakpoints(&mut self, places: &BTreeSet<Place>) {
        self.session.machine.set_breakpoints(places.clone());
    }

    /// Whether the user has to answer something first.
    pub const fn is_asking(&self) -> bool {
        self.session.is_asking()
    }

    /// Goes on with the answer of a dialog.
    pub fn answer(&mut self, reply: Reply) {
        self.session.answer(reply);
    }
}
