//! The Immediate window: what the program prints, and lines to carry out while it is paused.

use std::collections::VecDeque;

use retroui_app::{Align2, Color, Key, LINE, Modifiers, Rect, Ui, vec2};

/// How many lines the window keeps.
const MAX_LINES: usize = 500;

/// The contents of the window.
#[derive(Default)]
pub struct Immediate {
    /// What was printed, with the lines that the user has typed.
    lines: VecDeque<String>,
    /// Whether the last line can still grow.
    is_open: bool,
    /// What the user types.
    typed: String,
}

impl Immediate {
    /// Adds what the program has printed.
    pub fn print(&mut self, text: &str) {
        for part in text.split_inclusive('\n') {
            let line = part.trim_end_matches('\n');
            match self.lines.back_mut() {
                Some(last) if self.is_open => last.push_str(line),
                _ => self.lines.push_back(line.into()),
            }
            self.is_open = !part.ends_with('\n');

            if self.lines.len() > MAX_LINES {
                self.lines.pop_front();
            }
        }
    }

    /// Adds a whole line.
    pub fn print_line(&mut self, line: &str) {
        self.is_open = false;
        self.print(line);
        self.is_open = false;
    }

    /// Draws the window. Returns a line that has to be carried out, which only is possible while the
    /// program is paused.
    pub fn show(&mut self, is_paused: bool, ui: &mut Ui) -> Option<String> {
        let client = ui.client();
        ui.fill(client, Color::FACE);
        let height = LINE + 5.0;
        let output = client.with_max_y(client.bottom() - height - 4.0);
        let field = Rect::from_min_size(
            output.left_bottom() + vec2(2.0, 2.0),
            vec2(client.width() - 4.0, height),
        );

        let lines: Vec<_> = self.lines.iter().map(String::as_str).collect();
        // The list scrolls to the line that is selected.
        let last = lines.len().checked_sub(1);
        ui.list_box("output", output, lines, last);

        if !is_paused {
            let corner = field.min + vec2(4.0, 3.0);
            let hint = "Lines can be typed here while the program is paused.";
            ui.text(corner, Align2::LEFT_TOP, hint, Color::SHADOW);
            return None;
        }

        let is_done = ui.is_active() && ui.pressed(Modifiers::NONE, Key::Enter);
        ui.text_field("line", field, &mut self.typed);
        let line = std::mem::take(&mut self.typed);
        if is_done && !line.trim().is_empty() {
            self.print_line(&line);
            return Some(line);
        }
        self.typed = line;

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parts of lines are put together, and only the last lines are kept.
    #[test]
    fn printed_lines() {
        let mut immediate = Immediate::default();
        immediate.print("a");
        immediate.print("b\n\nc");
        immediate.print_line("? x");
        immediate.print("d\n");
        assert_eq!(immediate.lines, ["ab", "", "c", "? x", "d"]);

        immediate.print(&"e\n".repeat(MAX_LINES));
        assert_eq!(immediate.lines.len(), MAX_LINES);
        assert_eq!(immediate.lines[0], "e");
    }
}
