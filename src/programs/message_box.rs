//! Small dialogs with an icon, a few lines of text and one or two buttons.

use eframe::egui::{Align2, Key, Modifiers, Rect, Ui, pos2, vec2};

use crate::{
    icons::Icon,
    menu,
    program::{Border, Command, Layout, Program, Shell},
    theme,
};

/// Size of the push buttons.
const BUTTON: eframe::egui::Vec2 = vec2(80.0, 26.0);

/// A dialog that informs, or asks before the session ends.
pub struct MessageBox {
    /// Title of the window.
    title: String,
    /// The message, one entry per line.
    lines: Vec<String>,
    /// Whether OK ends the session. Only then there is a Cancel button.
    exits: bool,
}

impl MessageBox {
    /// Shows name and version of a program.
    pub fn about(program: &str) -> Self {
        Self {
            title: format!("About {program}"),
            lines: vec![
                program.into(),
                concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION")).into(),
            ],
            exits: false,
        }
    }

    /// Asks before ending the session.
    pub fn exit() -> Self {
        Self {
            title: concat!("Exit ", env!("CARGO_PKG_NAME")).into(),
            lines: vec![
                "This will end your".into(),
                concat!(env!("CARGO_PKG_NAME"), " session.").into(),
            ],
            exits: true,
        }
    }

    /// Draws the buttons centred at the bottom of `client`. Returns the answer, if any.
    fn buttons(&self, ui: &Ui, client: Rect) -> Option<bool> {
        let labels: &[_] = if self.exits {
            &[("OK", true), ("Cancel", false)]
        } else {
            &[("OK", true)]
        };
        let both = if self.exits {
            2.0 * BUTTON.x + 12.0
        } else {
            BUTTON.x
        };
        let mut left = (client.center().x - both / 2.0).round();
        let mut answer = None;

        for (label, value) in labels {
            let corner = pos2(left, client.bottom() - BUTTON.y - 10.0);
            let rect = Rect::from_min_size(corner, BUTTON);
            left = rect.right() + 12.0;

            if theme::push_button(ui, ui.scope_id().with(label), rect, label, theme::BLACK)
                .clicked()
            {
                answer = Some(*value);
            }
        }

        answer
    }
}

impl Program for MessageBox {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn icon(&self) -> Icon {
        Icon::Information
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Dialog, vec2(260.0, 104.0))
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let client = ui.max_rect();
        self.icon()
            .paint(ui.painter(), client.min + vec2(16.0, 14.0));

        let mut line = client.min + vec2(64.0, 14.0);
        for text in &self.lines {
            ui.painter().text(
                line,
                Align2::LEFT_TOP,
                text,
                theme::system_font(),
                theme::BLACK,
            );
            line.y += theme::SYSTEM_SIZE;
        }

        let mut answer = self.buttons(ui, client);

        if shell.active && !menu::is_open(ui.ctx()) {
            let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
            if pressed(Key::Enter) {
                answer = Some(true);
            } else if pressed(Key::Escape) {
                answer = Some(false);
            }
        }

        if let Some(confirmed) = answer {
            shell.send(Command::Dismiss(shell.window));

            if confirmed && self.exits {
                shell.send(Command::Exit);
            }
        }
    }
}
