//! The Task List: switches between windows, ends and arranges them.
//!
//! Opened by a double click on the desktop or by "Switch To..." in a control menu.

use eframe::egui::{
    Align2, Key, Modifiers, Rect, Sense, Ui, WidgetInfo, accesskit::Role, pos2, vec2,
};

use crate::{
    icons::Icon,
    menu,
    program::{Border, Command, Layout, Program, Shell, Task},
    theme,
    wm::WindowId,
};

/// Height of a line in the list.
const LINE: f32 = 17.0;
/// How many lines the list has room for.
const LINES: u8 = 7;

/// The Task List dialog.
#[derive(Default)]
pub struct TaskList {
    /// The highlighted window, or `None` for the first one.
    selected: Option<WindowId>,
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
    /// Draws the list. Returns whether a line was double clicked.
    fn list(&mut self, ui: &Ui, rect: Rect, tasks: &[&Task], selected: usize) -> bool {
        theme::field(ui.painter(), rect);

        // shortcut: the list does not scroll, the arrow keys move the visible part once more than
        // `LINES` windows are open. Add a scroll bar when a program needs a list box as well.
        let room = usize::from(LINES);
        let first = (selected + 1).saturating_sub(room);
        let mut line =
            Rect::from_min_size(rect.min + vec2(1.0, 1.0), vec2(rect.width() - 2.0, LINE));
        let mut activated = false;

        for (index, task) in tasks.iter().enumerate().skip(first).take(room) {
            let response = ui.interact(line, ui.scope_id().with(task.window), Sense::CLICK);
            response.widget_info(|| {
                WidgetInfo::selected(Role::ListItem, true, index == selected, &task.title)
            });

            let color = if index == selected {
                theme::fill(ui.painter(), line, theme::NAVY);
                theme::WHITE
            } else {
                theme::BLACK
            };
            ui.painter().with_clip_rect(line).text(
                line.min + vec2(4.0, 0.0),
                Align2::LEFT_TOP,
                &task.title,
                theme::system_font(),
                color,
            );

            if response.clicked() {
                self.selected = Some(task.window);
            }

            activated |= response.double_clicked();
            line = line.translate(vec2(0.0, LINE));
        }

        activated
    }

    /// Draws two rows of buttons and returns the one that was clicked.
    fn buttons(ui: &Ui, client: Rect) -> Option<Action> {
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

                if theme::push_button(ui, ui.scope_id().with(label), rect, label, theme::BLACK)
                    .clicked()
                {
                    clicked = Some(*action);
                }
            }

            top += 32.0;
        }

        clicked
    }

    /// Moves the highlight with the arrow keys. Returns the action of Enter and Escape.
    fn keys(&mut self, ui: &Ui, tasks: &[&Task], selected: usize) -> Option<Action> {
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let mut moved = selected;

        if pressed(Key::ArrowDown) {
            moved = (selected + 1).min(tasks.len().saturating_sub(1));
        }

        if pressed(Key::ArrowUp) {
            moved = selected.saturating_sub(1);
        }

        if moved != selected {
            self.selected = Some(tasks[moved].window);
            ui.ctx().request_repaint();
        }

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

    fn icon(&self) -> Icon {
        Icon::TaskList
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
        let selected = tasks
            .iter()
            .position(|task| Some(task.window) == self.selected)
            .unwrap_or(0);

        let list = Rect::from_min_size(
            client.min + vec2(10.0, 10.0),
            vec2(268.0, f32::from(LINES) * LINE + 2.0),
        );
        let mut action = self
            .list(ui, list, &tasks, selected)
            .then_some(Action::SwitchTo)
            .or(Self::buttons(ui, client));

        if shell.active && !menu::is_open(ui.ctx()) {
            action = action.or(self.keys(ui, &tasks, selected));
        }

        let Some(action) = action else {
            return;
        };

        let target = tasks.get(selected).map(|task| task.window);
        shell.send(Command::Dismiss(shell.window));

        match (action, target) {
            (Action::SwitchTo, Some(window)) => shell.send(Command::SwitchTo(window)),
            (Action::EndTask, Some(window)) => shell.send(Command::Close(window)),
            (Action::Cascade, _) => shell.send(Command::Cascade),
            (Action::Tile, _) => shell.send(Command::Tile),
            (Action::Cancel, _) | (_, None) => {}
        }
    }
}
