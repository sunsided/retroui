//! `Print`.

use super::{FUNCTION_COST, Machine, Outside, Pause};
use crate::{
    Fault, MAX_TEXT, Value,
    image::{Op, Printer, SELECTED},
    value::text,
};

/// Width of the columns that a comma leads to.
const ZONE: usize = 14;

/// The line that is printed at the moment.
#[derive(Default)]
pub struct Line {
    /// What was not shown yet.
    text: String,
    /// How many characters the line has so far, also those that were shown already.
    column: usize,
}

impl Line {
    /// Adds a text, which may contain line breaks.
    fn add(&mut self, text: &str) {
        self.text.push_str(text);
        self.column = match text.rsplit_once('\n') {
            Some((_, last)) => last.chars().count(),
            None => self.column + text.chars().count(),
        };
    }

    /// Shows everything.
    pub fn flush(&mut self, outside: &mut dyn Outside) {
        if !self.text.is_empty() {
            outside.print(&self.text);
            self.text.clear();
        }
    }
}

impl Machine {
    /// Carries out an operation that prints.
    #[inline(never)]
    pub(super) fn print(
        &mut self,
        op: Op,
        outside: &mut dyn Outside,
    ) -> Result<Option<Pause>, Fault> {
        let (Op::Print(printer)
        | Op::PrintColumn(printer)
        | Op::PrintSpace { printer, .. }
        | Op::PrintEnd(printer)) = op
        else {
            return Ok(None);
        };
        let Printer::Object(object) = printer else {
            return self.print_line(op, outside).map(|()| None);
        };

        if object != SELECTED && self.is_loading(object)? {
            return Ok(None);
        }
        if !self.print_on(object, op, outside)? {
            self.next -= 1;
            return Ok(Some(Pause::Budget));
        }

        Ok(None)
    }

    /// The same for the line that the debugger shows.
    fn print_line(&mut self, op: Op, outside: &mut dyn Outside) -> Result<(), Fault> {
        match op {
            Op::Print(_) => {
                let value = self.pop();
                self.charge(FUNCTION_COST);
                self.charge_text(&value);
                self.line.add(&shown(&value));
            }
            Op::PrintColumn(_) => {
                let missing = ZONE - self.line.column % ZONE;
                self.line.add(&" ".repeat(missing));
            }
            Op::PrintSpace { is_column, .. } => {
                let count = usize::try_from(self.pop_long()?).map_err(|_| Fault::ILLEGAL_CALL)?;
                if count > MAX_TEXT {
                    return Err(Fault::ILLEGAL_CALL);
                }
                self.charge(count / 16);
                self.print_space(count, is_column);
            }
            _ => self.line.add("\n"),
        }

        if matches!(op, Op::PrintEnd(_)) || self.line.text.len() > MAX_TEXT {
            self.line.flush(outside);
        }

        Ok(())
    }

    /// Prints spaces, or goes to a column. If the line is longer already, that is in the next one.
    fn print_space(&mut self, count: usize, is_column: bool) {
        if !is_column {
            self.line.add(&" ".repeat(count));
            return;
        }

        let target = count.saturating_sub(1);
        if target < self.line.column {
            self.line.add("\n");
        }
        self.line.add(&" ".repeat(target - self.line.column));
    }
}

/// How a value is printed: numbers have room for a sign in front, and a space behind.
pub fn shown(value: &Value) -> String {
    match value {
        Value::Text(text) => text.to_string(),
        number => format!("{} ", signed(number)),
    }
}

/// A number with a space in front unless there is a sign.
pub fn signed(number: &Value) -> String {
    let text = text(number);
    let space = if text.starts_with('-') { "" } else { " " };

    format!("{space}{text}")
}
