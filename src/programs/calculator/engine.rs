//! The arithmetic of the calculator, without any user interface.
//!
//! It evaluates strictly from left to right, like a pocket calculator.

use std::fmt::Write as _;

/// Number of significant digits that can be typed and that are displayed.
const DIGITS: usize = 13;

/// An operation with two operands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operator {
    /// Addition.
    Add,
    /// Subtraction.
    Subtract,
    /// Multiplication.
    Multiply,
    /// Division.
    Divide,
}

/// The keys of the calculator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A digit from 0 to 9.
    Digit(u8),
    /// The decimal point.
    Point,
    /// Evaluates what is pending and waits for the second operand.
    Operator(Operator),
    /// Evaluates. Pressed again, it repeats the last operation.
    Equals,
    /// Changes the sign.
    Negate,
    /// Square root.
    SquareRoot,
    /// Takes the displayed number as a percentage of the first operand.
    Percent,
    /// One divided by the displayed number.
    Reciprocal,
    /// Starts over, but keeps the memory.
    Clear,
    /// Clears only the displayed number.
    ClearEntry,
    /// Deletes the last typed digit.
    Backspace,
    /// Empties the memory.
    MemoryClear,
    /// Shows the number in memory.
    MemoryRecall,
    /// Stores the displayed number.
    MemoryStore,
    /// Adds the displayed number to the memory.
    MemoryAdd,
}

impl Key {
    /// The key for a typed character.
    pub fn from_char(character: char) -> Option<Self> {
        Some(match character {
            '0'..='9' => Self::Digit(u8::try_from(character.to_digit(10)?).ok()?),
            '.' | ',' => Self::Point,
            '+' => Self::Operator(Operator::Add),
            '-' => Self::Operator(Operator::Subtract),
            '*' => Self::Operator(Operator::Multiply),
            '/' => Self::Operator(Operator::Divide),
            '=' => Self::Equals,
            '%' => Self::Percent,
            '@' => Self::SquareRoot,
            'r' | 'R' => Self::Reciprocal,
            _ => return None,
        })
    }
}

/// Why there is no result. Every key but the clear keys is ignored then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Error {
    /// Division by zero.
    DivideByZero,
    /// Square root of a negative number.
    InvalidInput,
    /// The result is too large.
    Overflow,
}

/// The state of the calculator.
#[derive(Clone, Debug, Default)]
pub struct Engine {
    /// The digits being typed, with sign and point. `None` while a result is displayed.
    entry: Option<String>,
    /// The displayed number.
    value: f64,
    /// The first operand and the operator that wait for the second operand.
    pending: Option<(f64, Operator)>,
    /// Whether the displayed number is a second operand for `pending`.
    has_operand: bool,
    /// What pressing [`Key::Equals`] again does.
    repeat: Option<(Operator, f64)>,
    /// The memory. Zero counts as empty.
    memory: f64,
    /// Set after an impossible operation.
    error: Option<Error>,
}

impl Engine {
    /// Reacts to a key.
    pub fn press(&mut self, key: Key) {
        if self.error.is_some() && !matches!(key, Key::Clear | Key::ClearEntry) {
            return;
        }

        match key {
            Key::Digit(digit) => self.type_digit(digit),
            Key::Point => self.type_point(),
            Key::Backspace => self.backspace(),
            Key::Operator(operator) => self.operator(operator),
            Key::Equals => self.equals(),
            Key::Negate => self.negate(),
            Key::SquareRoot if self.value < 0.0 => self.error = Some(Error::InvalidInput),
            Key::SquareRoot => self.show_operand(self.value.sqrt()),
            Key::Reciprocal => self.show_quotient(1.0, self.value),
            Key::Percent => {
                let whole = self.pending.map_or(0.0, |(whole, _)| whole);
                self.show_operand(whole * self.value / 100.0);
            }
            Key::Clear => {
                *self = Self {
                    memory: self.memory,
                    ..Self::default()
                }
            }
            Key::ClearEntry => {
                self.error = None;
                self.show_operand(0.0);
            }
            Key::MemoryClear => self.memory = 0.0,
            Key::MemoryRecall => self.show_operand(self.memory),
            Key::MemoryStore => self.store(self.value),
            Key::MemoryAdd => self.store(self.memory + self.value),
        }
    }

    /// The text in the display. Whole numbers end with a point, as they always did.
    pub fn display(&self) -> String {
        match self.error {
            Some(Error::DivideByZero) => return "Cannot divide by zero".into(),
            Some(Error::InvalidInput) => return "Invalid input for function".into(),
            Some(Error::Overflow) => return "Overflow".into(),
            None => {}
        }

        let mut text = self.entry.clone().unwrap_or_else(|| format(self.value));
        if !text.contains(['.', 'e']) {
            text.push('.');
        }

        text
    }

    /// Whether there is a number in the memory.
    pub fn has_memory(&self) -> bool {
        self.memory != 0.0
    }

    /// Replaces the displayed number, for example with one from the clipboard.
    pub fn enter(&mut self, value: f64) {
        if self.error.is_none() {
            self.show_operand(value);
        }
    }

    /// Displays a finished number that can serve as an operand.
    fn show_operand(&mut self, value: f64) {
        self.entry = None;
        self.has_operand = true;

        if value.is_finite() {
            self.value = value;
        } else {
            self.error = Some(Error::Overflow);
        }
    }

    /// Displays `a / b`.
    fn show_quotient(&mut self, a: f64, b: f64) {
        if b == 0.0 {
            self.error = Some(Error::DivideByZero);
        } else {
            self.show_operand(a / b);
        }
    }

    /// Puts a number into the memory.
    fn store(&mut self, value: f64) {
        self.entry = None;

        if value.is_finite() {
            self.memory = value;
        } else {
            self.error = Some(Error::Overflow);
        }
    }

    /// Changes the typed text, starting a new number if a result is displayed.
    fn edit(&mut self, change: impl FnOnce(&mut String)) {
        let entry = self.entry.get_or_insert_with(|| "0".into());
        change(entry);
        self.value = entry.parse().unwrap_or(0.0);
        self.has_operand = true;
    }

    /// Appends a digit. Ignored when the display is full.
    fn type_digit(&mut self, digit: u8) {
        self.edit(|entry| {
            let digits = entry.chars().filter(char::is_ascii_digit).count();

            if entry == "0" || entry == "-0" {
                entry.pop();
            } else if digits >= DIGITS {
                return;
            }

            entry.push(char::from(b'0' + digit));
        });
    }

    /// Appends the decimal point, unless there is one.
    fn type_point(&mut self) {
        self.edit(|entry| {
            if !entry.contains('.') {
                entry.push('.');
            }
        });
    }

    /// Deletes the last typed character. Results cannot be edited.
    fn backspace(&mut self) {
        if self.entry.is_none() {
            return;
        }

        self.edit(|entry| {
            entry.pop();

            if entry.is_empty() || entry == "-" {
                *entry = "0".into();
            }
        });
    }

    /// Changes the sign, also in the middle of typing.
    fn negate(&mut self) {
        if self.entry.is_none() {
            self.show_operand(-self.value);
            return;
        }

        self.edit(|entry| {
            if entry.starts_with('-') {
                entry.remove(0);
            } else {
                entry.insert(0, '-');
            }
        });
    }

    /// Evaluates the pending operation and makes the result the first operand of the next one.
    fn operator(&mut self, operator: Operator) {
        if let Some((first, pending)) = self.pending
            && self.has_operand
        {
            self.evaluate(first, pending, self.value);
        }

        self.entry = None;
        self.pending = Some((self.value, operator));
        self.has_operand = false;
    }

    /// Evaluates the pending operation, or repeats the last one on the displayed number.
    fn equals(&mut self) {
        if let Some((first, operator)) = self.pending.take() {
            let second = self.value;
            self.repeat = Some((operator, second));
            self.evaluate(first, operator, second);
        } else if let Some((operator, second)) = self.repeat {
            self.evaluate(self.value, operator, second);
        }

        self.entry = None;
    }

    /// Displays the result of an operation.
    fn evaluate(&mut self, first: f64, operator: Operator, second: f64) {
        match operator {
            Operator::Add => self.show_operand(first + second),
            Operator::Subtract => self.show_operand(first - second),
            Operator::Multiply => self.show_operand(first * second),
            Operator::Divide => self.show_quotient(first, second),
        }
    }
}

/// Formats a number with at most [`DIGITS`] significant digits, which hides binary rounding.
fn format(value: f64) -> String {
    let scientific = format!("{value:.*e}", DIGITS - 1);
    let (mantissa, exponent) = scientific.split_once('e').unwrap_or((&scientific, "0"));
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let trim = |text: &str| text.trim_end_matches('0').trim_end_matches('.').to_owned();

    if value == 0.0 {
        return "0".into();
    }

    let last_digit = i32::try_from(DIGITS).unwrap_or(i32::MAX) - 1;

    if !(-7..=last_digit).contains(&exponent) {
        let mut text = trim(mantissa);
        let _ = write!(text, "e{exponent:+}");
        return text;
    }

    let decimals = usize::try_from(last_digit - exponent).unwrap_or(0);
    let text = format!("{value:.decimals$}");

    if decimals == 0 { text } else { trim(&text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Presses a key for every character. `~` changes the sign, `<` deletes, `C` and `E` clear.
    fn type_into(engine: &mut Engine, keys: &str) {
        for character in keys.chars() {
            engine.press(match character {
                '~' => Key::Negate,
                '<' => Key::Backspace,
                'C' => Key::Clear,
                'E' => Key::ClearEntry,
                other => Key::from_char(other).expect("a known key"),
            });
        }
    }

    /// The display after typing `keys` into a new calculator.
    fn display(keys: &str) -> String {
        let mut engine = Engine::default();
        type_into(&mut engine, keys);
        engine.display()
    }

    /// Plain arithmetic, from left to right.
    #[test]
    fn evaluates() {
        for (keys, expected) in [
            ("", "0."),
            ("007", "7."),
            ("1.50", "1.50"),
            ("2+3*4=", "20."),
            ("2+*4=", "8."),
            ("0.1+0.2=", "0.3"),
            ("3.11-3.1=", "0.01"),
            ("1/3=", "0.3333333333333"),
            ("5-8=", "-3."),
            ("100=", "100."),
            ("9@", "3."),
            ("4r", "0.25"),
            ("200+10%=", "220."),
            ("9999999999999*10=", "9.999999999999e+13"),
            ("1/100000000=", "1e-8"),
        ] {
            assert_eq!(display(keys), expected, "{keys}");
        }
    }

    /// Equals repeats the last operation, also on a new number.
    #[test]
    fn equals_repeats() {
        assert_eq!(display("2+3==="), "11.");
        assert_eq!(display("5+3=10="), "13.");
        assert_eq!(display("5+="), "10.");
    }

    /// Typing can be corrected, but is limited to what the display holds.
    #[test]
    fn edits_the_entry() {
        assert_eq!(display("123<<"), "1.");
        assert_eq!(display("1<<"), "0.");
        assert_eq!(display("5~<"), "0.");
        assert_eq!(display("12~3"), "-123.");
        assert_eq!(display("1.2.3"), "1.23");
        assert_eq!(display("12345678901234567"), "1234567890123.");
        assert_eq!(display("5+3E4="), "9.");
    }

    /// Errors block all keys until cleared.
    #[test]
    fn errors_stick_until_cleared() {
        assert_eq!(display("1/0="), "Cannot divide by zero");
        assert_eq!(display("0r"), "Cannot divide by zero");
        assert_eq!(display("1/0=5+5="), "Cannot divide by zero");
        assert_eq!(display("4~@"), "Invalid input for function");
        assert_eq!(display("1/0=C5+5="), "10.");
    }

    /// The memory survives a clear.
    #[test]
    fn memory() {
        let mut engine = Engine::default();
        type_into(&mut engine, "5");
        engine.press(Key::MemoryStore);
        engine.press(Key::MemoryAdd);
        type_into(&mut engine, "C2*");
        engine.press(Key::MemoryRecall);
        type_into(&mut engine, "=");

        assert_eq!(engine.display(), "20.");
        assert!(engine.has_memory());

        engine.press(Key::MemoryClear);
        assert!(!engine.has_memory());
    }
}
