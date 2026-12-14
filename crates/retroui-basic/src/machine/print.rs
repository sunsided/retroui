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
    pub text: String,
    /// How many characters the line has so far, also those that were shown already.
    pub column: usize,
}

impl Line {
    /// Adds a text, which may contain line breaks.
    pub fn add(&mut self, text: &str) {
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
        if let Printer::Object(object) = printer {
            if object != SELECTED && self.is_loading(object)? {
                return Ok(None);
            }
            if !self.print_on(object, op, outside)? {
                self.next -= 1;
                return Ok(Some(Pause::Budget));
            }
            return Ok(None);
        }

        self.charge(FUNCTION_COST);
        let operand = match op {
            Op::Print(_) | Op::PrintSpace { .. } => Some(self.pop()),
            _ => None,
        };
        if printer == Printer::File {
            return self
                .write(|column| added(op, operand.as_ref(), column))
                .map(|()| None);
        }

        let text = added(op, operand.as_ref(), self.line.column)?;
        self.charge(text.len() / 8);
        self.line.add(&text);
        if matches!(op, Op::PrintEnd(_)) || self.line.text.len() > MAX_TEXT {
            self.line.flush(outside);
        }

        Ok(None)
    }
}

/// What an operation adds to a line that has so many characters already.
fn added(op: Op, operand: Option<&Value>, column: usize) -> Result<String, Fault> {
    Ok(match (op, operand) {
        (Op::Print(_), Some(value)) => shown(value),
        (Op::PrintColumn(_), _) => " ".repeat(ZONE - column % ZONE),
        (Op::PrintSpace { is_column, .. }, Some(count)) => {
            let count = usize::try_from(count.to_long()?).map_err(|_| Fault::ILLEGAL_CALL)?;
            if count > MAX_TEXT {
                return Err(Fault::ILLEGAL_CALL);
            }

            let target = count.saturating_sub(1);
            match is_column {
                false => " ".repeat(count),
                // The line is longer already.
                true if target < column => format!("\n{}", " ".repeat(target)),
                true => " ".repeat(target - column),
            }
        }
        _ => "\n".into(),
    })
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
