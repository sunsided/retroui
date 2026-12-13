//! The functions of the language.

use super::{Machine, Outside, print::signed};
use crate::{
    Fault, MAX_TEXT, Unary, Value,
    image::Function,
    value::{self, double},
};

/// Longest pattern of `Format$` in bytes.
const MAX_PATTERN: usize = 255;

impl Machine {
    /// Computes a function. The compiler has checked number and types of the arguments.
    #[inline(never)]
    pub(super) fn function(
        &mut self,
        function: Function,
        arguments: &[Value],
        outside: &mut dyn Outside,
    ) -> Result<Value, Fault> {
        for argument in arguments {
            self.charge_text(argument);
        }

        match function {
            Function::Err => Ok(Value::Integer(self.fault.0)),
            Function::Eof => {
                let number = arguments.first().ok_or(Fault::ILLEGAL_CALL)?;
                Ok(Value::flag(self.is_at_end(number)?))
            }
            Function::FreeFile => Ok(Value::Integer(self.free_file()?.into())),
            Function::Error => {
                let fault = match arguments.first() {
                    Some(number) => i16::try_from(number.to_long()?).map_or(Fault(0), Fault),
                    None => self.fault,
                };
                Ok(if fault == Fault(0) {
                    ""
                } else {
                    fault.message()
                }
                .into())
            }
            Function::Rnd => {
                let choice = arguments.first().map_or(Ok(1.0), Value::to_double)?;
                if choice < 0.0 {
                    self.random.reseed(choice);
                }
                if choice != 0.0 {
                    self.random.advance();
                }
                Ok(self.random.value())
            }
            Function::Randomize => {
                let seed = match arguments.first() {
                    Some(seed) => seed.to_double()?,
                    None => f64::from(seconds(outside)),
                };
                self.random.reseed(seed);
                Ok(Value::Integer(0))
            }
            Function::Date | Function::Time | Function::Timer => Ok(clock(function, outside)),
            _ => match arguments {
                [Value::Text(text), rest @ ..] => text_function(function, text, rest),
                _ => number_function(function, arguments),
            },
        }
    }
}

/// Seconds since midnight.
fn seconds(outside: &mut dyn Outside) -> i32 {
    let time = outside.time();

    i32::from(time.hour) * 3600 + i32::from(time.minute) * 60 + i32::from(time.second)
}

/// A function that tells the time.
fn clock(function: Function, outside: &mut dyn Outside) -> Value {
    if function == Function::Timer {
        let seconds = Value::Long(seconds(outside));
        return seconds
            .convert(crate::Kind::Single)
            .expect("a day is short");
    }

    let time = outside.time();
    let text = if function == Function::Date {
        format!("{:02}-{:02}-{:04}", time.month, time.day, time.year)
    } else {
        format!("{:02}:{:02}:{:02}", time.hour, time.minute, time.second)
    };

    Value::Text(text.into())
}

/// A function whose first argument is a text.
fn text_function(function: Function, text: &str, rest: &[Value]) -> Result<Value, Fault> {
    let changed = match function {
        Function::Asc => {
            let first = text.chars().next().ok_or(Fault::ILLEGAL_CALL)?;
            return long(u32::from(first));
        }
        Function::Len => return long(text.chars().count()),
        Function::Val => return double(value::parse(text)),
        Function::LCase => text.to_lowercase(),
        Function::UCase => text.to_uppercase(),
        Function::LTrim => text.trim_start_matches(' ').into(),
        Function::RTrim => text.trim_end_matches(' ').into(),
        Function::Trim => text.trim_matches(' ').into(),
        Function::Left => text[..byte(text, length(rest.first())?)].into(),
        Function::Right => {
            let skipped = text.chars().count().saturating_sub(length(rest.first())?);
            text[byte(text, skipped)..].into()
        }
        Function::Mid => {
            let tail = &text[byte(text, start(rest.first())?)..];
            tail[..byte(tail, length(rest.get(1))?)].into()
        }
        Function::Replace => replace(text, rest)?,
        _ => return Err(Fault::ILLEGAL_CALL),
    };

    Value::from_text(changed)
}

/// Puts the characters of a text over those of another one, whose length stays.
fn replace(text: &str, rest: &[Value]) -> Result<String, Fault> {
    let first = start(rest.first())?;
    let length = length(rest.get(1))?;
    let new = rest.get(2).ok_or(Fault::ILLEGAL_CALL)?.to_text()?;
    if first >= text.chars().count() {
        return Err(Fault::ILLEGAL_CALL);
    }

    let mut new = new.chars().take(length);
    let letters = text.chars().enumerate();
    let replaced = letters.map(|(index, old)| {
        if index < first {
            old
        } else {
            new.next().unwrap_or(old)
        }
    });

    Ok(replaced.collect())
}

/// A function whose first argument is a number, if it has any.
fn number_function(function: Function, arguments: &[Value]) -> Result<Value, Fault> {
    let first = arguments.first().ok_or(Fault::ILLEGAL_CALL)?;
    let number = first.to_double()?;

    match function {
        Function::Abs if number < 0.0 => Unary::Negate.apply(first),
        Function::Abs => Ok(first.clone()),
        Function::Int => round(first, f64::floor),
        Function::Fix => round(first, f64::trunc),
        Function::Sgn => Ok(Value::Integer(if number > 0.0 {
            1
        } else if number < 0.0 {
            -1
        } else {
            0
        })),
        Function::Atn => double(number.atan()),
        Function::Cos => double(number.cos()),
        Function::Sin => double(number.sin()),
        Function::Tan => double(number.tan()),
        Function::Exp => double(number.exp()),
        Function::Log if number <= 0.0 => Err(Fault::ILLEGAL_CALL),
        Function::Log => double(number.ln()),
        Function::Sqr if number < 0.0 => Err(Fault::ILLEGAL_CALL),
        Function::Sqr => double(number.sqrt()),
        Function::QBColor | Function::Rgb => color(function, arguments),
        Function::InStr => find(arguments),
        _ => Value::from_text(number_text(function, arguments, first, number)?),
    }
}

/// A function that makes a text of a number.
fn number_text(
    function: Function,
    arguments: &[Value],
    first: &Value,
    number: f64,
) -> Result<String, Fault> {
    Ok(match function {
        Function::Str => signed(first),
        Function::Format => {
            let pattern = match arguments.get(1) {
                Some(pattern) => pattern.to_text()?,
                None => "".into(),
            };
            if pattern.len() > MAX_PATTERN {
                return Err(Fault::ILLEGAL_CALL);
            }
            if pattern.is_empty() {
                value::text(first).to_string()
            } else {
                value::format(number, &pattern)
            }
        }
        Function::Hex => match first {
            Value::Integer(number) => format!("{number:X}"),
            _ => format!("{:X}", first.to_long()?),
        },
        Function::Oct => match first {
            Value::Integer(number) => format!("{number:o}"),
            _ => format!("{:o}", first.to_long()?),
        },
        Function::Chr => letter(first.to_long()?)?.to_string(),
        Function::Space => " ".repeat(short_length(first)?),
        Function::String => {
            let pattern = arguments.get(1).ok_or(Fault::ILLEGAL_CALL)?.to_text()?;
            let letter = pattern.chars().next().ok_or(Fault::ILLEGAL_CALL)?;
            let count = short_length(first)?;
            if count * letter.len_utf8() > MAX_TEXT {
                return Err(Fault::STRING_SPACE);
            }
            String::from(letter).repeat(count)
        }
        _ => return Err(Fault::ILLEGAL_CALL),
    })
}

/// Rounds a number without changing its type.
fn round(value: &Value, round: fn(f64) -> f64) -> Result<Value, Fault> {
    Value::Double(round(value.to_double()?)).convert(value.kind())
}

/// The character with this number.
fn letter(number: i32) -> Result<char, Fault> {
    u32::try_from(number)
        .ok()
        .and_then(char::from_u32)
        .ok_or(Fault::ILLEGAL_CALL)
}

/// A colour as a number: red in the lowest byte, then green and blue.
fn color(function: Function, arguments: &[Value]) -> Result<Value, Fault> {
    let parts = if function == Function::Rgb {
        let mut parts = [0; 3];
        for (part, argument) in parts.iter_mut().zip(arguments) {
            let number = argument.to_long()?.min(255);
            *part = u8::try_from(number).map_err(|_| Fault::ILLEGAL_CALL)?;
        }
        parts
    } else {
        let index = usize::try_from(arguments[0].to_long()?).ok();
        *index
            .and_then(|index| QB_COLORS.get(index))
            .ok_or(Fault::ILLEGAL_CALL)?
    };

    let [red, green, blue] = parts;
    Ok(Value::Long(i32::from_le_bytes([red, green, blue, 0])))
}

/// `InStr`: the position of a text in another one, starting with 1, or 0.
fn find(arguments: &[Value]) -> Result<Value, Fault> {
    let [_, text, wanted] = arguments else {
        return Err(Fault::ILLEGAL_CALL);
    };
    let first = start(arguments.first())?;
    let (text, wanted) = (text.to_text()?, wanted.to_text()?);
    if first > text.chars().count() || text.is_empty() {
        return Ok(Value::Long(0));
    }

    let skipped = byte(&text, first);
    match text[skipped..].find(&*wanted) {
        Some(place) => long(text[..skipped + place].chars().count() + 1),
        None => Ok(Value::Long(0)),
    }
}

/// A number that always is small, like the length of a text.
fn long(number: impl TryInto<i32>) -> Result<Value, Fault> {
    let number = number.try_into().map_err(|_| Fault::OVERFLOW)?;

    Ok(Value::Long(number))
}

/// How many characters are wanted. Without an argument that are all.
fn length(argument: Option<&Value>) -> Result<usize, Fault> {
    argument.map_or(Ok(usize::MAX), |count| {
        usize::try_from(count.to_long()?).map_err(|_| Fault::ILLEGAL_CALL)
    })
}

/// The length of a new text.
fn short_length(argument: &Value) -> Result<usize, Fault> {
    let length = length(Some(argument))?;

    if length > MAX_TEXT {
        Err(Fault::STRING_SPACE)
    } else {
        Ok(length)
    }
}

/// How many characters are in front of a position that starts with 1.
fn start(argument: Option<&Value>) -> Result<usize, Fault> {
    length(argument)?.checked_sub(1).ok_or(Fault::ILLEGAL_CALL)
}

/// Where the character with this index begins, or the end of the text if it is shorter.
fn byte(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(place, _)| place)
}

/// The colours of `QBColor` as red, green and blue.
const QB_COLORS: [[u8; 3]; 16] = [
    [0, 0, 0],
    [0, 0, 128],
    [0, 128, 0],
    [0, 128, 128],
    [128, 0, 0],
    [128, 0, 128],
    [128, 128, 0],
    [192, 192, 192],
    [128, 128, 128],
    [0, 0, 255],
    [0, 255, 0],
    [0, 255, 255],
    [255, 0, 0],
    [255, 0, 255],
    [255, 255, 0],
    [255, 255, 255],
];
