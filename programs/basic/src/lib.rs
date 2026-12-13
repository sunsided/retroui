//! Visual Basic: edits programs, runs them in windows of its own, and makes program files.

#![forbid(unsafe_code)]

mod run;

use basic_forms::encode;
use retroui_app::{
    Application, Border, CallError, CallId, Closing, Entry, Image, Key, Layout, MAX_MESSAGE, Menu,
    Modifiers, Peer, Reply, Response, System, TextArea, Ui, WindowId,
    dialogs::{MessageBox, Prompt},
    document::{self, Content, Document},
    shell::{self, NewProgram},
    vec2,
    windows::{self, Child, Windows},
};
use retroui_basic::Project;

use run::Run;

/// The icon: a form and a pencil.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));
/// Name of the program.
const NAME: &str = "Visual Basic";
/// A new program.
const EMPTY: &str = "Begin Form Form1\n  Caption = \"Form1\"\nEnd\n";

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// An entry of the File menu.
    File(document::Action),
    /// Make a program file.
    Make,
    /// Run the program.
    Start,
    /// End the running program.
    End,
    /// Show the version.
    About,
}

/// The program as text, with what is needed to find changes.
struct Text {
    /// The text as it is edited.
    current: String,
    /// The text as it is in the file.
    saved: String,
    /// Set when the text was replaced, so that cursor and undo history start over.
    is_replaced: bool,
}

impl Content for Text {
    const EXTENSION: &'static str = "bas";
    const PROGRAM: &'static str = NAME;

    fn encode(&self) -> String {
        self.current.clone()
    }

    fn decode(&mut self, file: &str) -> Result<(), String> {
        self.current = file.replace("\r\n", "\n");
        self.is_replaced = true;

        Ok(())
    }

    fn clear(&mut self) {
        EMPTY.clone_into(&mut self.current);
        self.is_replaced = true;
    }

    fn is_changed(&self) -> bool {
        self.current != self.saved
    }

    fn mark_saved(&mut self) {
        self.saved.clone_from(&self.current);
    }
}

/// What is in a window.
pub(crate) enum Pane {
    /// The text of the program.
    Code,
    /// The form of the running program.
    Form,
}

/// The question that Visual Basic itself waits for. Those of the [`Document`] and of the running
/// program are kept there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Question {
    /// How to call the program file.
    Make,
    /// Nothing, it was a message.
    Message,
}

/// The program.
pub struct Basic {
    /// The program that is edited.
    text: Text,
    /// The file.
    document: Document,
    /// All windows.
    windows: Windows<Pane>,
    /// The running program.
    run: Option<Run>,
    /// The question that is open.
    question: Option<Question>,
    /// The call that makes a program file.
    making: Option<CallId>,
}

impl Default for Basic {
    fn default() -> Self {
        let mut windows = windows::windows();
        let layout = Layout {
            border: Border::Sizable,
            client: vec2(420.0, 320.0),
            min_client: vec2(120.0, 60.0),
        };
        let code = Child {
            title: "Code".into(),
            icon: ICON,
            content: Pane::Code,
        };
        windows.open(code, layout, None);

        Self {
            text: Text {
                current: EMPTY.into(),
                saved: EMPTY.into(),
                is_replaced: false,
            },
            document: Document::default(),
            windows,
            run: None,
            question: None,
            making: None,
        }
    }
}

impl Basic {
    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 3] {
        let mut file = document::Action::menu(Action::File);
        let exit = file.len() - 2;
        let make = Entry::new("Ma&ke Program...", Action::Make).enabled(self.making.is_none());
        file.splice(exit..exit, [Entry::separator(), make]);
        let is_running = self.run.is_some();

        [
            Menu {
                title: "&File",
                entries: file,
            },
            Menu {
                title: "&Run",
                entries: vec![
                    Entry::new("&Start", Action::Start)
                        .shortcut("F5")
                        .enabled(!is_running),
                    Entry::new("&End", Action::End).enabled(is_running),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![Entry::new("&About Visual Basic...", Action::About)],
            },
        ]
    }

    /// The menu action of a shortcut that was just pressed.
    fn shortcut(&self, ui: &mut Ui) -> Option<Action> {
        if ui.pressed(Modifiers::COMMAND, Key::Char('S')) {
            Some(Action::File(document::Action::Save))
        } else if ui.pressed(Modifiers::NONE, Key::Function(5)) && self.run.is_none() {
            Some(Action::Start)
        } else {
            None
        }
    }

    /// Carries out a menu action.
    fn act(&mut self, action: Action, system: &mut System) {
        match action {
            Action::File(action) => {
                if !matches!(action, document::Action::Save | document::Action::SaveAs) {
                    self.end();
                }
                self.document.run(action, &mut self.text, system);
            }
            Action::Make => {
                let name = self.document.name().unwrap_or_default();
                let name = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
                self.question = Some(Question::Make);
                system.open(Prompt::new("Make Program", "Name:", name));
            }
            Action::Start => match Run::start(&self.text.current, &mut self.windows) {
                Ok(run) => self.run = Some(run),
                Err(problem) => self.tell(&problem, system),
            },
            Action::End => self.end(),
            Action::About => {
                self.question = Some(Question::Message);
                system.about(NAME);
            }
        }
    }

    /// Shows a message.
    fn tell(&mut self, text: &str, system: &mut System) {
        self.question = Some(Question::Message);
        system.open(MessageBox::inform(NAME, &[text.into()]));
    }

    /// Ends the running program at once.
    fn end(&mut self) {
        if let Some(run) = self.run.take() {
            run.end(&mut self.windows);
        }
    }

    /// Lets the desktop make a program file.
    fn make(&mut self, name: String, system: &mut System) {
        let image = Project::parse(&self.text.current).and_then(|project| project.compile());
        let resource = match image {
            Ok(image) => encode(&image),
            Err(problem) => return self.tell(&problem.to_string(), system),
        };
        // The name and the lengths need some room as well.
        if resource.len() + name.len() + 16 > MAX_MESSAGE {
            return self.tell("The program is too large.", system);
        }

        let program = NewProgram { name, resource };
        self.making = system.call(&Peer::DESKTOP, shell::MAKE, &program).ok();
        if self.making.is_none() {
            self.tell("The desktop is busy.", system);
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
        if let Some(end) = run.advance(&mut self.windows, system) {
            self.end();
            if let Some(message) = end.message {
                self.question = Some(Question::Message);
                system.open(message);
            }
        }
    }

    /// Reacts to the button that closes a window.
    fn close(&mut self, id: WindowId) {
        match self.windows.get(id).map(|window| &window.content.content) {
            Some(Pane::Code) => self.windows.minimize(id),
            Some(Pane::Form) if self.run.as_mut().is_some_and(Run::close) => self.end(),
            _ => {}
        }
    }
}

impl Text {
    /// Draws the editor.
    fn show(&mut self, ui: &mut Ui) {
        let area = TextArea {
            id: 0,
            rect: ui.client(),
            text: &self.current,
            wrap: false,
            replaced: std::mem::take(&mut self.is_replaced),
            edit: None,
            select: None,
        };

        // The other editor would take the keyboard away from the form.
        if let Some(text) = ui.shared_text_area(area).0 {
            self.current = text;
        }
    }
}

impl Application for Basic {
    fn title(&self) -> String {
        let state = if self.run.is_some() { " [run]" } else { "" };

        self.document.title::<Text>() + state
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(760.0, 520.0),
            min_client: vec2(240.0, 160.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (workspace, action) = ui.menu_bar(&self.menus());
        if let Some(action) = action.or_else(|| self.shortcut(ui)) {
            self.act(action, ui);
        }

        let (text, run) = (&mut self.text, &mut self.run);
        let closing = ui.windows(workspace, &mut self.windows, |ui, pane| match pane {
            Pane::Code => text.show(ui),
            Pane::Form => {
                if let Some(run) = run {
                    run.show(ui);
                }
            }
        });
        for id in closing {
            self.close(id);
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
            Some(Question::Message) => {}
            None => match &mut self.run {
                Some(run) if run.is_asking() => run.answer(reply),
                _ => self.document.on_reply(reply, &mut self.text, system),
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
            Err(CallError::Refused(reason)) => self.tell(&reason, system),
            Err(_) => self.tell("The program could not be made.", system),
            Ok(_) => {}
        }
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        self.end();

        self.document.on_close(&mut self.text, system)
    }
}
