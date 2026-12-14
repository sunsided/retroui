//! Basic Workshop: designs forms, edits the code behind them, runs programs in windows of its own, and
//! makes program files.
//!
//! ```mermaid
//! flowchart LR
//!     editor["Editor: the project"]
//!     workshop["Workshop: windows to edit it"] <--> editor
//!     editor -->|compile| run["Run: windows of the program"]
//!     editor -->|compile| make["shell::MAKE"]
//! ```

#![forbid(unsafe_code)]

mod code;
mod designer;
mod editor;
mod menus;
mod properties;
mod run;
mod tools;
mod workshop;

use basic_forms::encode;
use retroui_app::{
    Application, Border, CallError, CallId, Closing, Color, Edit, Entry, Image, Key, Layout,
    MAX_MESSAGE, Menu, Modifiers, Peer, Reply, Response, System, Ui, WindowId,
    dialogs::{MessageBox, Prompt},
    document::{self, Content as _, Document},
    files::file_name,
    shell::{self, NewProgram},
    vec2,
};
use retroui_basic::{Place, Problem, Project, Step, object::Event};

use editor::{EXAMPLES, Editor, Wish, line_range};
use run::{News, Run};
use workshop::Workshop;

/// The icon: a form and a pencil.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));
/// Name of the program.
const NAME: &str = "Basic Workshop";

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// An entry of the File menu.
    File(document::Action),
    /// Open the example with this file as a new project.
    Example(&'static str),
    /// Add a form, or a module if this is `false`.
    Add(bool),
    /// Remove the selected form or module.
    Remove,
    /// Make a program file.
    Make,
    /// Change the code in the active window.
    Edit(EditAction),
    /// Show the selected form.
    ViewForm,
    /// Show the code of the selected form or module.
    ViewCode,
    /// Show the procedure for an event of the selected object.
    Handler(Event),
    /// Show the menu editor.
    Menus,
    /// Bring a window to the front.
    Switch(WindowId),
    /// Run the program.
    Start,
    /// End the running program.
    End,
    /// Pause it.
    Break,
    /// Run up to another statement.
    Step(Step),
    /// Add or remove a breakpoint at the current line.
    ToggleBreakpoint,
    /// Remove all breakpoints.
    ClearBreakpoints,
    /// Ask for an expression whose value is shown.
    AddWatch,
    /// Forget those expressions.
    ClearWatches,
    /// Show the version.
    About,
}

/// What can be done with code. [`Edit`] cannot be copied.
#[derive(Clone, Copy)]
enum EditAction {
    /// See [`Edit::Undo`].
    Undo,
    /// See [`Edit::Cut`].
    Cut,
    /// See [`Edit::Copy`].
    Copy,
    /// See [`Edit::Paste`].
    Paste,
    /// See [`Edit::Delete`]. Without code it removes the selected control.
    Delete,
}

impl EditAction {
    /// The same for the editor.
    const fn edit(self) -> Edit {
        match self {
            Self::Undo => Edit::Undo,
            Self::Cut => Edit::Cut,
            Self::Copy => Edit::Copy,
            Self::Paste => Edit::Paste,
            Self::Delete => Edit::Delete,
        }
    }
}

/// The question that Basic Workshop itself waits for. Those of the [`Document`] and of the running
/// program are kept there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Question {
    /// How to call the program file.
    Make,
    /// Which value to show.
    Watch,
    /// Nothing, it was a message.
    Message,
}

/// The program.
#[derive(Default)]
pub struct Basic {
    /// The program that is edited.
    editor: Editor,
    /// The file.
    document: Document,
    /// The windows in which it is edited.
    workshop: Workshop,
    /// The running program.
    run: Option<Run>,
    /// The expressions whose values are shown while it is paused.
    watches: Vec<String>,
    /// The question that is open.
    question: Option<Question>,
    /// The call that makes a program file.
    making: Option<CallId>,
}

impl Basic {
    /// The menu bar in its current state.
    fn menus(&self, can_paste: bool) -> [Menu<Action>; 6] {
        let is_running = self.run.is_some();
        let window = |(id, title): (WindowId, String)| Entry::new(title, Action::Switch(id));
        let mut windows = vec![Entry::new("Menu &Design...", Action::Menus).enabled(!is_running)];
        if !is_running {
            windows.push(Entry::separator());
            windows.extend(self.workshop.titles().into_iter().map(window));
        }

        [
            Menu {
                title: "&File",
                entries: self.file_menu(),
            },
            Menu {
                title: "&Edit",
                entries: edit_menu(can_paste && !is_running),
            },
            Menu {
                title: "&Code",
                entries: self.code_menu(),
            },
            Menu {
                title: "&Run",
                entries: self.run_menu(),
            },
            Menu {
                title: "&Window",
                entries: windows,
            },
            Menu {
                title: "&Help",
                entries: vec![Entry::new("&About Basic Workshop...", Action::About)],
            },
        ]
    }

    /// The entries that run and debug the program.
    fn run_menu(&self) -> Vec<Entry<Action>> {
        let run = self.run.as_ref();
        let is_paused = run.is_some_and(Run::is_paused);
        let can_start = run.is_none_or(Run::can_go_on);
        let start = if run.is_some() { "&Continue" } else { "&Start" };

        vec![
            Entry::new(start, Action::Start)
                .shortcut("F5")
                .enabled(can_start),
            Entry::new("&Break", Action::Break).enabled(run.is_some() && !is_paused),
            Entry::new("&End", Action::End).enabled(run.is_some()),
            Entry::separator(),
            Entry::new("Step &Into", Action::Step(Step::Into))
                .shortcut("F8")
                .enabled(can_start),
            Entry::new("Step &Over", Action::Step(Step::Over))
                .shortcut("Shift+F8")
                .enabled(can_start),
            Entry::separator(),
            Entry::new("&Toggle Breakpoint", Action::ToggleBreakpoint)
                .shortcut("F9")
                .enabled(run.is_none() || is_paused),
            Entry::new("C&lear All Breakpoints", Action::ClearBreakpoints)
                .enabled(!self.editor.breakpoints.is_empty()),
            Entry::separator(),
            Entry::new("Add &Watch...", Action::AddWatch),
            Entry::new("Clea&r Watches", Action::ClearWatches).enabled(!self.watches.is_empty()),
        ]
    }

    /// The entries for files, forms and modules.
    fn file_menu(&self) -> Vec<Entry<Action>> {
        let mut entries = document::Action::menu(Action::File);
        let exit = entries.len() - 2;
        let examples = EXAMPLES.map(|(label, file)| Entry::new(label, Action::Example(file)));
        let is_editing = self.run.is_none();
        let can_remove = is_editing && self.editor.project.units.len() > 1;
        let name = &self.editor.unit().name;

        entries.splice(
            exit..exit,
            [
                Entry::separator(),
                Entry::new("New &Form", Action::Add(true)).enabled(is_editing),
                Entry::new("New &Module", Action::Add(false)).enabled(is_editing),
                Entry::new(format!("&Remove {name}"), Action::Remove).enabled(can_remove),
                Entry::separator(),
                Entry::new("Ma&ke Program...", Action::Make).enabled(self.making.is_none()),
            ],
        );
        // Behind "Open...".
        entries.splice(2..2, examples);

        entries
    }

    /// The entries that show code, with the events of the selected object.
    fn code_menu(&self) -> Vec<Entry<Action>> {
        let is_editing = self.run.is_none();
        let mut entries = vec![
            Entry::new("&View Code", Action::ViewCode)
                .shortcut("F7")
                .enabled(is_editing),
            Entry::new("View &Form", Action::ViewForm)
                .shortcut("Shift+F7")
                .enabled(is_editing && !self.editor.unit().items.is_empty()),
        ];

        if let Some(item) = self.editor.item() {
            entries.push(Entry::separator());
            let name = if self.editor.selection.item > 0 {
                &item.name
            } else {
                "Form"
            };
            entries.extend(item.object.class.events().iter().map(|event| {
                Entry::new(format!("{name}_{}", event.name()), Action::Handler(*event))
                    .checked(self.editor.has_handler(*event))
                    .enabled(is_editing)
            }));
        }

        entries
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(&self, ui: &mut Ui) -> Option<Action> {
        if ui.pressed(Modifiers::COMMAND, Key::Char('S')) {
            return Some(Action::File(document::Action::Save));
        }
        // All other keys belong to the running program.
        if self.run.as_ref().is_some_and(|run| !run.is_paused()) {
            return None;
        }

        if ui.pressed(Modifiers::NONE, Key::Function(5)) {
            Some(Action::Start)
        } else if ui.pressed(Modifiers::NONE, Key::Function(8)) {
            Some(Action::Step(Step::Into))
        } else if ui.pressed(Modifiers::SHIFT, Key::Function(8)) {
            Some(Action::Step(Step::Over))
        } else if ui.pressed(Modifiers::NONE, Key::Function(9)) {
            Some(Action::ToggleBreakpoint)
        } else if self.run.is_some() {
            None
        } else if ui.pressed(Modifiers::NONE, Key::Function(7)) {
            Some(Action::ViewCode)
        } else if ui.pressed(Modifiers::SHIFT, Key::Function(7)) {
            Some(Action::ViewForm)
        } else {
            None
        }
    }

    /// Carries out a menu action.
    fn act(&mut self, action: Action, system: &mut System) {
        match action {
            Action::File(action) => {
                if !matches!(action, document::Action::Save | document::Action::SaveAs) {
                    self.end(system);
                }
                self.editor.example = None;
                self.document.run(action, &mut self.editor, system);
            }
            Action::Example(file) => {
                self.end(system);
                self.editor.example = Some(file);
                self.document
                    .run(document::Action::New, &mut self.editor, system);
            }
            Action::Add(is_form) => self.editor.add_unit(is_form),
            Action::Remove => {
                if let Some(removed) = self.editor.remove_unit() {
                    self.workshop.remove_unit(removed);
                }
            }
            Action::Make => self.ask_name(system),
            Action::Edit(action) => {
                if !self.workshop.edit(action.edit()) && matches!(action, EditAction::Delete) {
                    self.editor.remove_control();
                }
            }
            Action::ViewForm => {
                if !self.editor.unit().items.is_empty() {
                    self.editor.wish = Some(Wish::Design(self.editor.selection.unit));
                }
            }
            Action::ViewCode => {
                self.editor.wish = Some(Wish::Code(self.editor.selection.unit, None));
            }
            Action::Handler(event) => self.editor.open_handler(event),
            Action::Menus => self.editor.wish = Some(Wish::Menus),
            Action::Switch(window) => self.workshop.switch_to(window),
            Action::Start => self.start(None, system),
            Action::Step(step) => self.start(Some(step), system),
            Action::End => self.end(system),
            Action::Break => {
                if let Some(run) = &mut self.run {
                    run.interrupt();
                }
            }
            Action::ToggleBreakpoint => {
                let place = match &self.run {
                    Some(run) => run.selected(),
                    None => self.workshop.place(&self.editor),
                };
                if let Some(place) = place {
                    self.editor.toggle_breakpoint(place);
                    self.update_breakpoints();
                }
            }
            Action::ClearBreakpoints => {
                self.editor.breakpoints.clear();
                self.update_breakpoints();
            }
            Action::AddWatch => {
                self.question = Some(Question::Watch);
                system.open(Prompt::new("Add Watch", "Expression:", ""));
            }
            Action::ClearWatches => {
                self.watches.clear();
                self.update_watches(system);
            }
            Action::About => {
                self.question = Some(Question::Message);
                system.about(NAME);
            }
        }
    }

    /// Shows a message.
    fn tell(&mut self, message: MessageBox, system: &mut System) {
        self.question = Some(Question::Message);
        system.open(message);
    }

    /// Shows a short text.
    fn tell_text(&mut self, text: &str, system: &mut System) {
        self.tell(MessageBox::inform(NAME, &[text.into()]), system);
    }

    /// Selects a line of the code.
    fn point_to(&mut self, unit: usize, line: u32) {
        if let Some(source) = self.editor.project.units.get(unit) {
            let range = line_range(&source.code, line.saturating_sub(1) as usize);
            self.editor.wish = Some(Wish::Code(unit, Some(range)));
        }
    }

    /// Shows where the compiler does not understand the code.
    fn show_problem(&mut self, problem: &Problem, system: &mut System) {
        self.point_to(problem.unit, problem.position.line);
        let line = format!("(Line {})", problem.position.line);
        let lines = [format!("{}.", problem.text), line];
        self.tell(MessageBox::inform(NAME, &lines), system);
    }

    /// Runs the program, or lets it go on. With a `step` it pauses again after that.
    fn start(&mut self, step: Option<Step>, system: &mut System) {
        system.repaint_after(0.0);
        if let Some(run) = &mut self.run {
            run.go_on(step);
            return;
        }

        let Editor {
            project,
            breakpoints,
            ..
        } = &self.editor;
        match Run::start(self.name(), project, breakpoints, step.is_some()) {
            Ok(run) => self.run = run,
            Err(problem) => self.show_problem(&problem, system),
        }
    }

    /// Ends the running program at once. If it has failed, the user probably wants to change that line.
    fn end(&mut self, system: &mut System) {
        let mut run = self.run.take();
        if let Some(run) = &mut run {
            run.close_files(system);
        }

        if let Some(Place { unit, line }) = run.and_then(|run| run.failed()) {
            self.point_to(unit as usize, line);
        }
    }

    /// Tells the running program where to pause.
    fn update_breakpoints(&mut self) {
        if let Some(run) = &mut self.run {
            run.set_breakpoints(&self.editor.breakpoints);
        }
    }

    /// Shows the values of other expressions.
    fn update_watches(&mut self, system: &mut System) {
        if let Some(run) = &mut self.run {
            run.watch(&self.watches, system);
        }
    }

    /// Name of the project without extension. Empty before it was first saved.
    fn name(&self) -> &str {
        let name = self.document.name().unwrap_or_default();

        name.rsplit_once('.').map_or(name, |(stem, _)| stem)
    }

    /// Asks how to call the program file.
    fn ask_name(&mut self, system: &mut System) {
        self.question = Some(Question::Make);
        system.open(Prompt::new("Make Program", "Name:", self.name()));
    }

    /// Lets the desktop make a program file.
    fn make(&mut self, name: String, system: &mut System) {
        if let Err(problem) = self.editor.project.compile() {
            return self.show_problem(&problem, system);
        }
        // Whoever has no Basic Workshop at hand counts the lines of the file.
        let image = Project::parse(&self.editor.encode()).and_then(|project| project.compile());
        let resource = match image {
            Ok(mut image) => {
                // The desktop only lets it use files that are named like itself.
                let file = file_name(&name, "wasm").unwrap_or_default();
                image.name = file.rsplit_once('.').map_or("", |(stem, _)| stem).into();
                encode(&image)
            }
            Err(problem) => return self.tell_text(&problem.to_string(), system),
        };
        // The name and the lengths need some room as well.
        if resource.len() + name.len() + 16 > MAX_MESSAGE {
            return self.tell_text("The program is too large.", system);
        }

        let program = NewProgram { name, resource };
        self.making = system.call(&Peer::DESKTOP, shell::MAKE, &program).ok();
        if self.making.is_none() {
            self.tell_text("The desktop is busy.", system);
        }
    }

    /// Lets the running program go on, unless the user is asked something else. There is only one
    /// dialog at a time, which has to be that of the program if it opens one.
    fn advance(&mut self, system: &mut System) {
        if self.question.is_some() || self.document.is_asking() {
            return;
        }

        let Some(run) = &mut self.run else {
            return;
        };
        match run.advance(&self.watches, system) {
            Some(News::Ended) => {
                self.end(system);
                system.repaint_after(0.0);
            }
            Some(News::Failed(message)) => self.tell(message, system),
            None => {}
        }
    }
}

/// The entries that change code.
fn edit_menu(can_paste: bool) -> Vec<Entry<Action>> {
    let edit = |label, action| Entry::new(label, Action::Edit(action));

    vec![
        edit("&Undo", EditAction::Undo).shortcut("Ctrl+Z"),
        Entry::separator(),
        edit("Cu&t", EditAction::Cut).shortcut("Ctrl+X"),
        edit("&Copy", EditAction::Copy).shortcut("Ctrl+C"),
        edit("&Paste", EditAction::Paste)
            .shortcut("Ctrl+V")
            .enabled(can_paste),
        edit("&Delete", EditAction::Delete).shortcut("Del"),
    ]
}

impl Application for Basic {
    fn title(&self) -> String {
        let state = match &self.run {
            None => "",
            Some(run) if run.is_paused() => " [break]",
            Some(_) => " [run]",
        };

        self.document.title::<Editor>() + state
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(800.0, 540.0),
            min_client: vec2(240.0, 160.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (workspace, action) = ui.menu_bar(&self.menus(ui.can_paste()));
        if let Some(action) = action.or_else(|| self.shortcut(ui)) {
            self.act(action, ui);
        }

        ui.fill(workspace, Color::FACE);
        match &mut self.run {
            Some(run) => run.show(&self.editor.breakpoints, workspace, ui),
            None => self.workshop.show(&mut self.editor, workspace, ui),
        }

        self.advance(ui);
    }

    fn on_reply(&mut self, reply: Reply, system: &mut System) {
        match self.question.take() {
            Some(Question::Make) => {
                if let Reply::Text { text, .. } = reply {
                    self.make(text, system);
                }
            }
            Some(Question::Watch) => {
                if let Reply::Text { text, .. } = reply
                    && !text.trim().is_empty()
                {
                    self.watches.push(text.trim().into());
                    self.update_watches(system);
                }
            }
            Some(Question::Message) => {}
            None => match &mut self.run {
                Some(run) if run.is_asking() => run.answer(reply),
                _ => self.document.on_reply(reply, &mut self.editor, system),
            },
        }

        self.advance(system);
    }

    fn on_response(&mut self, response: Response, system: &mut System) {
        if self.making != Some(response.id) {
            return;
        }
        self.making = None;

        match response.result(shell::MAKE) {
            Err(CallError::Refused(reason)) => self.tell_text(&reason, system),
            Err(_) => self.tell_text("The program could not be made.", system),
            Ok(_) => {}
        }
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        self.end(system);

        self.document.on_close(&mut self.editor, system)
    }
}
