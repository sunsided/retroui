//! The Task List: switches between windows, ends and arranges them. It also shows their workers.
//!
//! Opened by a double click on the desktop or by "Switch To..." in a control menu. It is a program
//! like any other and gets everything from the desktop by calls, see [`shell`].

#![forbid(unsafe_code)]

use retroui_app::{
    Application, Border, CallId, Image, Key, LINE, Layout, Modifiers, Peer, Rect, Response, System,
    Ui, pos2,
    shell::{self, Task},
    vec2,
};

/// The icon.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// How many lines the list has room for.
const LINES: u8 = 7;

/// The buttons, which end the dialog.
#[derive(Clone, Copy)]
enum Action {
    /// Activate the highlighted window.
    SwitchTo,
    /// Close the highlighted window, or end the worker.
    EndTask,
    /// Do nothing.
    Cancel,
    /// Stack all windows.
    Cascade,
    /// Lay all windows out side by side.
    Tile,
}

/// The Task List dialog.
#[derive(Default)]
pub struct TaskList {
    /// The windows and workers, as far as they are known.
    tasks: Vec<Task>,
    /// The highlighted one, or `None` for the first. It may be gone by now.
    selected: Option<Task>,
    /// The call that returns the next list.
    watching: Option<CallId>,
}

impl TaskList {
    /// Asks for the next list that differs from the current one.
    fn watch(&mut self, system: &mut System) {
        self.watching = system
            .call(&Peer::DESKTOP, shell::WINDOWS, &self.tasks)
            .ok();
    }

    /// Index of the highlighted line. If a worker is done, its window takes its place, and not just
    /// any other one.
    fn selected(&self) -> usize {
        let Some(selected) = &self.selected else {
            return 0;
        };
        let position = |peer: &Peer| self.tasks.iter().position(|task| task.peer == *peer);
        let owner = selected.owner.as_ref();

        position(&selected.peer)
            .or_else(|| position(owner?))
            .unwrap_or(0)
    }

    /// Draws two rows of buttons and returns the one that was clicked.
    fn buttons(ui: &mut Ui) -> Option<Action> {
        let mut clicked = None;
        let rows: [&[(&str, Action)]; 2] = [
            &[
                ("Switch To", Action::SwitchTo),
                ("End Task", Action::EndTask),
                ("Cancel", Action::Cancel),
            ],
            &[("Cascade", Action::Cascade), ("Tile", Action::Tile)],
        ];
        let mut top = ui.client().bottom() - 68.0;

        for row in rows {
            let mut left = 10.0;

            for (label, action) in row {
                let rect = Rect::from_min_size(pos2(left, top), vec2(84.0, 26.0));
                left = rect.right() + 8.0;

                if ui.button(rect, label) {
                    clicked = Some(*action);
                }
            }

            top += 32.0;
        }

        clicked
    }

    /// The action of Enter and Escape.
    fn keys(ui: &mut Ui) -> Option<Action> {
        if ui.pressed(Modifiers::NONE, Key::Enter) {
            Some(Action::SwitchTo)
        } else if ui.pressed(Modifiers::NONE, Key::Escape) {
            Some(Action::Cancel)
        } else {
            None
        }
    }

    /// Closes the dialog and lets the desktop do the rest.
    fn run(&self, action: Action, system: &mut System) {
        let target = self.tasks.get(self.selected());

        // This window does not wait for the answers. A window that is gone needs nothing any more.
        let _ = match (action, target) {
            (Action::SwitchTo, Some(task)) => {
                let window = task.owner.as_ref().unwrap_or(&task.peer);
                system.call(&Peer::DESKTOP, shell::SWITCH_TO, window)
            }
            (Action::EndTask, Some(task)) => system.call(&Peer::DESKTOP, shell::END, &task.peer),
            (Action::Cascade, _) => system.call(&Peer::DESKTOP, shell::CASCADE, &()),
            (Action::Tile, _) => system.call(&Peer::DESKTOP, shell::TILE, &()),
            (Action::Cancel, _) | (_, None) => {
                system.close();
                return;
            }
        };
        system.close();
    }
}

impl Application for TaskList {
    fn title(&self) -> String {
        "Task List".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let list = f32::from(LINES) * LINE + 2.0;

        Layout::fixed(Border::Dialog, vec2(288.0, list + 88.0))
    }

    fn on_start(&mut self, system: &mut System) {
        self.watch(system);
    }

    fn on_response(&mut self, response: Response, system: &mut System) {
        if Some(response.id) == self.watching
            && let Ok(tasks) = response.result(shell::WINDOWS)
        {
            self.tasks = tasks;
            self.watch(system);
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        let selected = self.selected();
        let list =
            Rect::from_min_size(pos2(10.0, 10.0), vec2(268.0, f32::from(LINES) * LINE + 2.0));
        let titles = self.tasks.iter().map(|task| task.title.as_str()).collect();

        let picked = ui.list_box("tasks", list, titles, Some(selected));
        let confirmed = picked.filter(|picked| picked.confirmed);
        let clicked = confirmed.map(|_| Action::SwitchTo).or(Self::buttons(ui));

        let chosen = picked
            .map(|picked| picked.index)
            .or_else(|| ui.step_selection(Some(selected), self.tasks.len()));
        let action = clicked.or_else(|| Self::keys(ui));

        if let Some(index) = chosen {
            self.selected = self.tasks.get(index).cloned();
            ui.repaint_after(0.0);
        }

        if let Some(action) = action {
            self.run(action, ui);
        }
    }
}
