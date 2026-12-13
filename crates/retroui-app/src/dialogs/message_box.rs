//! Small dialogs with an icon, a few lines of text and up to three buttons.

use emath::{Align2, Vec2, vec2};

use super::INFORMATION;
use crate::{
    Application, Area, Border, Closing, Color, Image, Key, Layout, Modifiers, Reply, Role, Sense,
    System, TEXT_HEIGHT, Ui,
    elements::{button, canvas, column, row, space},
};

/// Size of the push buttons.
const BUTTON: Vec2 = vec2(80.0, 26.0);
/// Space between the push buttons.
const GAP: f32 = 12.0;
/// Where the icon is.
const ICON: Vec2 = vec2(16.0, 14.0);
/// Where the text starts, right of the icon.
const TEXT: f32 = 64.0;

/// Longest line of the message before it is wrapped, see [`columns`].
const MAX_COLUMNS: u8 = 36;
/// Width of a column. Few texts in the system font are wider than this on average.
const COLUMN: f32 = 8.0;

/// The buttons of a [`MessageBox`]. The first one is also pressed by Enter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buttons {
    /// Nothing to decide. The answer is always [`Reply::Dismissed`].
    Ok,
    /// Do it or do not: [`Reply::Yes`] or [`Reply::Dismissed`].
    OkCancel,
    /// Two ways to go on, or stay: [`Reply::Yes`], [`Reply::No`] or [`Reply::Dismissed`].
    YesNoCancel,
    /// Two ways to go on. Closing the dialog still is [`Reply::Dismissed`].
    YesNo,
    /// After a problem: [`Reply::Dismissed`], [`Reply::Yes`] or [`Reply::No`].
    AbortRetryIgnore,
    /// After a problem: [`Reply::Yes`] or [`Reply::Dismissed`].
    RetryCancel,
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
            Self::YesNo => &[("Yes", Reply::Yes), ("No", Reply::No)],
            Self::AbortRetryIgnore => &[
                ("Abort", Reply::Dismissed),
                ("Retry", Reply::Yes),
                ("Ignore", Reply::No),
            ],
            Self::RetryCancel => &[("Retry", Reply::Yes), ("Cancel", Reply::Dismissed)],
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
    #[must_use]
    pub fn inform(title: impl Into<String>, lines: &[String]) -> Self {
        Self {
            title: title.into(),
            lines: lines.iter().flat_map(|line| wrap(line)).collect(),
            buttons: Buttons::Ok,
        }
    }

    /// Asks a question with any buttons.
    #[must_use]
    pub fn ask(title: impl Into<String>, lines: &[String], buttons: Buttons) -> Self {
        Self {
            buttons,
            ..Self::inform(title, lines)
        }
    }

    /// Asks a question that is answered by OK or Cancel.
    #[must_use]
    pub fn confirm(title: impl Into<String>, lines: &[String]) -> Self {
        Self::ask(title, lines, Buttons::OkCancel)
    }

    /// Asks whether to save the changes to a document before they get lost.
    #[must_use]
    pub fn save_changes(program: &str, document: &str) -> Self {
        let lines = [
            format!("{document} has changed."),
            "Save the changes?".into(),
        ];

        Self::ask(program, &lines, Buttons::YesNoCancel)
    }

    /// Presses buttons by Enter, Escape or the first letter of all others than OK and Cancel.
    fn keys(&self, ui: &mut Ui) -> Option<Reply> {
        let list = self.buttons.list();

        if ui.pressed(Modifiers::NONE, Key::Enter) {
            return Some(list[0].1.clone());
        }

        if ui.pressed(Modifiers::NONE, Key::Escape) {
            return Some(Reply::Dismissed);
        }

        list.iter()
            .filter(|(label, _)| !matches!(*label, "OK" | "Cancel"))
            .find(|(label, _)| {
                let letter = label.chars().next().unwrap_or_default();
                ui.pressed(Modifiers::NONE, Key::Char(letter))
            })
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

impl Application for MessageBox {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn icon(&self) -> Image {
        INFORMATION
    }

    fn layout(&self) -> Layout {
        let text = |line: &String| {
            line.chars()
                .map(|c| f32::from(columns(c)) * COLUMN)
                .sum::<f32>()
        };
        let widest = self.lines.iter().map(text).fold(0.0, f32::max);
        let width = (TEXT + widest + 12.0)
            .max(buttons_width(self.buttons.list().len()) + 24.0)
            .max(260.0);
        let height = self
            .lines
            .iter()
            .map(|_| TEXT_HEIGHT)
            .sum::<f32>()
            .max(34.0);

        Layout::fixed(Border::Dialog, vec2(width, height + 70.0))
    }

    fn ui(&mut self, ui: &mut Ui) {
        let icon = canvas(|ui, rect| {
            ui.image(&INFORMATION, rect.min + ICON);
            None
        });
        // One text for screen readers, which would skip all but the first line otherwise.
        let lines = canvas(|ui, rect| {
            let message = self.lines.join(" ");
            ui.area(Area::new("message", rect, Role::Label, &message).sense(Sense::Nothing));

            let mut corner = rect.min;
            for line in &self.lines {
                ui.text(corner, Align2::LEFT_TOP, line, Color::BLACK);
                corner.y += TEXT_HEIGHT;
            }

            None
        });
        let height = self.lines.iter().map(|_| TEXT_HEIGHT).sum::<f32>();
        let buttons = self.buttons.list().iter().map(|(label, reply)| {
            button(*label, reply.clone())
                .width(BUTTON.x)
                .height(BUTTON.y)
        });

        let content = column([
            row([
                icon.width(TEXT),
                column([space().height(ICON.y), lines.height(height)]).grow(),
            ]),
            space().grow(),
            row([space().grow(), row(buttons).gap(GAP), space().grow()]),
            space().height(10.0),
        ]);
        let clicked = ui.show(ui.client(), content).pop();

        if let Some(answer) = clicked.or_else(|| self.keys(ui)) {
            ui.reply(answer);
        }
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        system.reply(Reply::Dismissed);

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
