//! The Task List: switches between windows, ends and arranges them. It also shows their workers.
//!
//! Opened by a double click on the desktop or by "Switch To..." in a control menu.

use eframe::egui::{Key, Modifiers, Rect, Ui, pos2, vec2};

use retroui_wm::WindowId;

use retroui_app::{Image, LINE, Peer};

use crate::{
    controls, icons, menu,
    program::{Border, Command, Layout, Program, Shell, Task},
    theme,
};

/// How many lines the list has room for.
const LINES: u8 = 7;

/// The Task List dialog.
#[derive(Default)]
pub struct TaskList {
    /// The highlighted window, or `None` for the first one.
    selected: Option<WindowId>,
    /// Its highlighted worker, or `None` for the window itself.
    worker: Option<Peer>,
}

/// The buttons, which end the dialog.
#[derive(Clone, Copy)]
enum Action {
    /// Activate the highlighted window.
    SwitchTo,
    /// Close the highlighted window.
    EndTask,
    /// Do nothing.
    Cancel,
    /// Stack all windows.
    Cascade,
    /// Lay all windows out side by side.
    Tile,
}

impl TaskList {
    /// Draws two rows of buttons and returns the one that was clicked.
    fn buttons(ui: &Ui, client: Rect, active: bool) -> Option<Action> {
        let mut clicked = None;
        let rows: [&[(&str, Action)]; 2] = [
            &[
                ("Switch To", Action::SwitchTo),
                ("End Task", Action::EndTask),
                ("Cancel", Action::Cancel),
            ],
            &[("Cascade", Action::Cascade), ("Tile", Action::Tile)],
        ];
        let mut top = client.bottom() - 68.0;

        for row in rows {
            let mut left = client.left() + 10.0;

            for (label, action) in row {
                let rect = Rect::from_min_size(pos2(left, top), vec2(84.0, 26.0));
                left = rect.right() + 8.0;

                let id = ui.scope_id().with(label);
                if theme::push_button(ui, id, rect, label, theme::BLACK, active).clicked() {
                    clicked = Some(*action);
                }
            }

            top += 32.0;
        }

        clicked
    }

    /// The action of Enter and Escape.
    fn keys(ui: &Ui) -> Option<Action> {
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));

        if pressed(Key::Enter) {
            Some(Action::SwitchTo)
        } else if pressed(Key::Escape) {
            Some(Action::Cancel)
        } else {
            None
        }
    }
}

impl Program for TaskList {
    fn title(&self) -> String {
        "Task List".into()
    }

    fn icon(&self) -> Image {
        icons::TASK_LIST
    }

    fn layout(&self) -> Layout {
        let list = f32::from(LINES) * LINE + 2.0;

        Layout::fixed(Border::Dialog, vec2(288.0, list + 88.0))
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let client = ui.max_rect();
        let tasks: Vec<_> = shell
            .tasks
            .iter()
            .filter(|task| task.window != shell.window)
            .collect();
        // If the worker is done, its window takes its place, and not just any other one.
        let is_selected = |task: &&Task| Some(task.window) == self.selected;
        let selected = tasks
            .iter()
            .position(|task| is_selected(task) && task.worker == self.worker)
            .or_else(|| tasks.iter().position(is_selected))
            .unwrap_or(0);

        let list = Rect::from_min_size(
            client.min + vec2(10.0, 10.0),
            vec2(268.0, f32::from(LINES) * LINE + 2.0),
        );
        let titles = tasks.iter().map(|task| task.title.as_str());
        let picked = controls::list_box(ui, "tasks", list, titles, Some(selected));
        let confirmed = picked.as_ref().is_some_and(|picked| picked.confirmed);
        let mut chosen = picked.map(|picked| picked.index);
        let mut action =
            confirmed
                .then_some(Action::SwitchTo)
                .or(Self::buttons(ui, client, shell.active));

        if shell.active && !menu::is_open(ui.ctx()) {
            chosen = chosen.or(controls::step_selection(ui, Some(selected), tasks.len()));
            action = action.or(Self::keys(ui));
        }

        if let Some(index) = chosen {
            self.selected = Some(tasks[index].window);
            self.worker.clone_from(&tasks[index].worker);
            ui.ctx().request_repaint();
        }

        let Some(action) = action else {
            return;
        };

        let target = tasks.get(chosen.unwrap_or(selected));
        shell.send(Command::Dismiss(shell.window));

        match (action, target) {
            (Action::SwitchTo, Some(task)) => shell.send(Command::SwitchTo(task.window)),
            (Action::EndTask, Some(task)) => shell.send(match &task.worker {
                Some(worker) => Command::Kill(task.window, worker.clone()),
                None => Command::End(task.window),
            }),
            (Action::Cascade, _) => shell.send(Command::Cascade),
            (Action::Tile, _) => shell.send(Command::Tile),
            (Action::Cancel, _) | (_, None) => {}
        }
    }
}
