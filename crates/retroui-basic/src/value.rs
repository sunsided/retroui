//! Numbers and texts, and what can be done with them.

mod number;
mod operate;

use std::rc::Rc;

use serde::{Deserialize, Serialize};

use crate::Fault;

pub use number::{format, parse, text};
pub use operate::{Binary, Unary};

/// Longest text in bytes. Longer ones are [`Fault::STRING_SPACE`].
pub const MAX_TEXT: usize = 64 << 10;

/// The type of a single value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    /// A whole number with 16 bits, also used for yes (-1) and no (0).
    Integer,
    /// A whole number with 32 bits.
    Long,
    /// A number with about 7 digits.
    Single,
    /// A number with about 15 digits.
    Double,
    /// A text.
    Text,
}

impl Kind {
    /// The value of a variable before anything was assigned to it.
    #[must_use]
    pub fn initial(self) -> Value {
        match self {
            Self::Integer => Value::Integer(0),
            Self::Long => Value::Long(0),
            Self::Single => Value::Single(0.0),
            Self::Double => Value::Double(0.0),
            Self::Text => Value::Text("".into()),
        }
    }

    /// Whether values of this type are numbers.
    #[must_use]
    pub const fn is_number(self) -> bool {
        !matches!(self, Self::Text)
    }
}

/// A number or a text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Value {
    /// See [`Kind::Integer`].
    Integer(i16),
    /// See [`Kind::Long`].
    Long(i32),
    /// See [`Kind::Single`]. Always finite.
    Single(f32),
    /// See [`Kind::Double`]. Always finite.
    Double(f64),
    /// See [`Kind::Text`]. At most [`MAX_TEXT`] long.
    Text(Rc<str>),
}

impl Value {
    /// The type of the value.
    #[must_use]
    pub const fn kind(&self) -> Kind {
        match self {
            Self::Integer(_) => Kind::Integer,
            Self::Long(_) => Kind::Long,
            Self::Single(_) => Kind::Single,
            Self::Double(_) => Kind::Double,
            Self::Text(_) => Kind::Text,
        }
    }

    /// Yes or no as a number.
    #[must_use]
    pub const fn flag(flag: bool) -> Self {
        Self::Integer(if flag { -1 } else { 0 })
    }

    /// A text of any length.
    ///
    /// # Errors
    /// [`Fault::STRING_SPACE`] if it is longer than [`MAX_TEXT`].
    pub fn from_text(text: impl Into<Rc<str>>) -> Result<Self, Fault> {
        let text = text.into();

        if text.len() > MAX_TEXT {
            Err(Fault::STRING_SPACE)
        } else {
            Ok(Self::Text(text))
        }
    }

    /// Whether a condition with this value is fulfilled.
    ///
    /// # Errors
    /// [`Fault::TYPE_MISMATCH`] if it is a text.
    pub fn is_true(&self) -> Result<bool, Fault> {
        match self {
            Self::Integer(number) => Ok(*number != 0),
            _ => self.to_double().map(|number| number != 0.0),
        }
    }

    /// The number, which every type of number fits into.
    ///
    /// # Errors
    /// [`Fault::TYPE_MISMATCH`] if it is a text.
    pub fn to_double(&self) -> Result<f64, Fault> {
        match self {
            Self::Integer(number) => Ok((*number).into()),
            Self::Long(number) => Ok((*number).into()),
            Self::Single(number) => Ok((*number).into()),
            Self::Double(number) => Ok(*number),
            Self::Text(_) => Err(Fault::TYPE_MISMATCH),
        }
    }

    /// The nearest whole number. A half goes to the even one, as in Visual Basic.
    ///
    /// # Errors
    /// [`Fault::TYPE_MISMATCH`] if it is a text, [`Fault::OVERFLOW`] if it is too large.
    pub fn to_long(&self) -> Result<i32, Fault> {
        match self {
            Self::Integer(number) => Ok((*number).into()),
            Self::Long(number) => Ok(*number),
            _ => whole(self.to_double()?),
        }
    }

    /// The text.
    ///
    /// # Errors
    /// [`Fault::TYPE_MISMATCH`] if it is a number.
    pub fn to_text(&self) -> Result<Rc<str>, Fault> {
        match self {
            Self::Text(text) => Ok(text.clone()),
            _ => Err(Fault::TYPE_MISMATCH),
        }
    }

    /// The same value as another type.
    ///
    /// # Errors
    /// [`Fault::TYPE_MISMATCH`] between numbers and texts, [`Fault::OVERFLOW`] if it does not fit.
    pub fn convert(self, kind: Kind) -> Result<Self, Fault> {
        if self.kind() == kind {
            return Ok(self);
        }

        match kind {
            Kind::Integer => i16::try_from(self.to_long()?)
                .map(Self::Integer)
                .map_err(|_| Fault::OVERFLOW),
            Kind::Long => self.to_long().map(Self::Long),
            Kind::Single => single(self.to_double()?),
            Kind::Double => self.to_double().map(Self::Double),
            Kind::Text => Err(Fault::TYPE_MISMATCH),
        }
    }
}

/// Rounds to a whole number, see [`Value::to_long`].
fn whole(number: f64) -> Result<i32, Fault> {
    let rounded = number.round_ties_even();

    if (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(&rounded) {
        #[expect(clippy::cast_possible_truncation, reason = "it is whole and in range")]
        Ok(rounded as i32)
    } else {
        Err(Fault::OVERFLOW)
    }
}

/// Rounds to the precision of [`Kind::Single`].
fn single(number: f64) -> Result<Value, Fault> {
    #[expect(clippy::cast_possible_truncation, reason = "that is what it is for")]
    let number = number as f32;

    if number.is_finite() {
        Ok(Value::Single(number))
    } else {
        Err(Fault::OVERFLOW)
    }
}

/// A result of [`Kind::Double`].
///
/// # Errors
/// [`Fault::OVERFLOW`] if it is not finite.
pub const fn double(number: f64) -> Result<Value, Fault> {
    if number.is_finite() {
        Ok(Value::Double(number))
    } else {
        Err(Fault::OVERFLOW)
    }
}

impl From<&'static str> for Value {
    /// A text of the program itself, which is always short.
    fn from(text: &'static str) -> Self {
        Self::Text(text.into())
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// Rounding moves a number by a half at most, and only those that do not fit are refused.
    #[kani::proof]
    fn whole_numbers_are_near() {
        let number: f64 = kani::any();

        match whole(number) {
            Ok(rounded) => assert!((f64::from(rounded) - number).abs() <= 0.5),
            Err(_) => assert!(
                !number.is_finite() || number < f64::from(i32::MIN) || number > f64::from(i32::MAX)
            ),
        }
    }

    /// Values of [`Kind::Single`] are always finite.
    #[kani::proof]
    fn singles_are_finite() {
        if let Ok(value) = single(kani::any()) {
            assert!(matches!(value, Value::Single(number) if number.is_finite()));
        }
    }
}
