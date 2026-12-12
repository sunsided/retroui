//! Small dialogs with an icon, a few lines of text and up to three buttons.

use eframe::egui::{Align2, Key, Modifiers, Rect, Ui, Vec2, pos2, vec2};

use crate::{
    icons::Icon,
    program::{Border, Closing, Layout, Program, Reply, Shell},
    theme,
};

/// Size of the push buttons.
const BUTTON: Vec2 = vec2(80.0, 26.0);
/// Space between the push buttons.
const GAP: f32 = 12.0;
/// Where the text starts, right of the icon.
const TEXT: Vec2 = vec2(64.0, 14.0);

/// Longest line of the message before it is wrapped, see [`columns`].
const MAX_COLUMNS: u8 = 36;
/// Width of a column. Few texts in the system font are wider than this on average.
const COLUMN: f32 = 8.0;

/// The buttons of a [`MessageBox`]. The first one is also pressed by Enter.
#[derive(Clone, Copy)]
enum Buttons {
    /// Nothing to decide.
    Ok,
    /// Do it or do not.
    OkCancel,
    /// Two ways to go on, or stay.
    YesNoCancel,
}

impl Buttons {
    /// Labels and answers from left to right.
    const fn list(self) -> &'static [(&'static str, Reply)] {
        match self {
            Self::Ok => &[("OK", Reply::Dismissed)],
            Self::OkCancel => &[("OK", Reply::Yes), ("Cancel", Reply::Dismissed)],
            Self::YesNoCancel => &[
                ("Yes", Reply::Yes),
                ("No", Reply::No),
                ("Cancel", Reply::Dismissed),
            ],
        }
    }
}

/// A dialog that informs or asks.
pub struct MessageBox {
    /// Title of the window.
    title: String,
    /// The message, one entry per line.
    lines: Vec<String>,
    /// The possible answers.
    buttons: Buttons,
}

impl MessageBox {
    /// Shows something. The answer is always [`Reply::Dismissed`].
    pub fn inform(title: impl Into<String>, lines: &[String]) -> Self {
        Self {
            title: title.into(),
            lines: lines.iter().flat_map(|line| wrap(line)).collect(),
            buttons: Buttons::Ok,
        }
    }

    /// Shows name and version of a program.
    pub fn about(program: &str) -> Self {
        let version = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));

        Self::inform(
            format!("About {program}"),
            &[program.into(), version.into()],
        )
    }

    /// Asks a question that is answered by OK or Cancel.
    pub fn confirm(title: impl Into<String>, lines: &[String]) -> Self {
        Self {
            buttons: Buttons::OkCancel,
            ..Self::inform(title, lines)
        }
    }

    /// Asks before ending the session.
    pub fn exit() -> Self {
        Self::confirm(
            concat!("Exit ", env!("CARGO_PKG_NAME")),
            &[
                "This will end your".into(),
                concat!(env!("CARGO_PKG_NAME"), " session.").into(),
            ],
        )
    }

    /// Asks whether to save the changes to a document before they get lost.
    pub fn save_changes(program: &str, document: &str) -> Self {
        Self {
            buttons: Buttons::YesNoCancel,
            ..Self::inform(
                program,
                &[
                    format!("{document} has changed."),
                    "Save the changes?".into(),
                ],
            )
        }
    }

    /// Draws the buttons centred at the bottom of `client`. Returns the answer, if any.
    fn show_buttons(&self, ui: &Ui, client: Rect) -> Option<Reply> {
        let buttons = self.buttons.list();
        let mut left = (client.center().x - buttons_width(buttons.len()) / 2.0).round();
        let mut answer = None;

        for (label, reply) in buttons {
            let corner = pos2(left, client.bottom() - BUTTON.y - 10.0);
            let rect = Rect::from_min_size(corner, BUTTON);
            left = rect.right() + GAP;

            let id = ui.scope_id().with(label);
            if theme::push_button(ui, id, rect, label, theme::BLACK).clicked() {
                answer = Some(reply.clone());
            }
        }

        answer
    }

    /// Presses buttons by Enter, Escape or the first letter of Yes and No.
    fn keys(&self, ui: &Ui) -> Option<Reply> {
        let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        let list = self.buttons.list();

        if pressed(Key::Enter) {
            return Some(list[0].1.clone());
        }

        if pressed(Key::Escape) {
            return Some(Reply::Dismissed);
        }

        list.iter()
            .filter(|(label, _)| matches!(*label, "Yes" | "No"))
            .find(|(label, _)| Key::from_name(&label[..1]).is_some_and(pressed))
            .map(|(_, reply)| reply.clone())
    }
}

/// Number of columns a character takes. East Asian characters and symbols are twice as wide.
const fn columns(character: char) -> u8 {
    if character < '\u{1100}' { 1 } else { 2 }
}

/// Breaks a line that is too long, for example because of a file name, if possible at spaces.
fn wrap(line: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = line;

    loop {
        let mut width = 0;
        let end = rest.char_indices().find_map(|(index, character)| {
            width += columns(character);
            (width > MAX_COLUMNS).then_some(index)
        });

        let Some(end) = end else {
            lines.push(rest.into());
            return lines;
        };

        let space = rest[..end].rfind(' ').filter(|index| *index > 0);
        let (first, others) = rest.split_at(space.unwrap_or(end));
        lines.push(first.into());
        rest = others.trim_start();
    }
}

/// Width of `count` buttons with the gaps between them.
fn buttons_width(count: usize) -> f32 {
    std::iter::repeat_n(BUTTON.x + GAP, count).sum::<f32>() - GAP
}

impl Program for MessageBox {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn icon(&self) -> Icon {
        Icon::Information
    }

    fn layout(&self) -> Layout {
        let text = |line: &String| {
            line.chars()
                .map(|c| f32::from(columns(c)) * COLUMN)
                .sum::<f32>()
        };
        let widest = self.lines.iter().map(text).fold(0.0, f32::max);
        let width = (TEXT.x + widest + 12.0)
            .max(buttons_width(self.buttons.list().len()) + 24.0)
            .max(260.0);
        let height = self
            .lines
            .iter()
            .map(|_| theme::SYSTEM_SIZE)
            .sum::<f32>()
            .max(34.0);

        Layout::fixed(Border::Dialog, vec2(width, height + 70.0))
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let client = ui.max_rect();
        self.icon()
            .paint(ui.painter(), client.min + vec2(16.0, 14.0));

        let mut line = client.min + TEXT;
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

        let mut answer = self.show_buttons(ui, client);

        if shell.active {
            answer = answer.or(self.keys(ui));
        }

        if let Some(answer) = answer {
            shell.reply(answer);
        }
    }

    fn on_close(&mut self, shell: &mut Shell) -> Closing {
        shell.reply(Reply::Dismissed);

        Closing::Keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Long lines break at spaces, and words that are too long for a line anywhere.
    #[test]
    fn long_lines_are_wrapped() {
        assert_eq!(wrap("short"), ["short"]);
        assert_eq!(wrap(""), [""]);
        assert_eq!(
            wrap("a name that is too long for one line.txt already exists."),
            [
                "a name that is too long for one",
                "line.txt already exists."
            ]
        );

        let wide = wrap(&"日".repeat(40));
        assert_eq!(wide.concat(), "日".repeat(40));
        assert_eq!(wide[0].chars().count(), 18);
    }
}
