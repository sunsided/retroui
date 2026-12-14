//! Operators.

use std::cmp::Ordering;

use serde::{Deserialize, Serialize};

use super::{Kind, MAX_TEXT, Value, double, single, text};
use crate::Fault;

/// An operator in front of a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unary {
    /// `-`
    Negate,
    /// `Not`, for each bit.
    Not,
}

/// An operator between two values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Binary {
    /// `^`
    Power,
    /// `*`
    Multiply,
    /// `/`
    Divide,
    /// `\`, which rounds both sides first and cuts off the result.
    DivideWhole,
    /// `Mod`, which rounds both sides first.
    Modulo,
    /// `+`, also for two texts.
    Add,
    /// `-`
    Subtract,
    /// `&`, which turns numbers into texts.
    Join,
    /// `=`
    Equal,
    /// `<>`
    Unequal,
    /// `<`
    Less,
    /// `<=`
    LessOrEqual,
    /// `>`
    Greater,
    /// `>=`
    GreaterOrEqual,
    /// `And`, for each bit.
    And,
    /// `Or`, for each bit.
    Or,
    /// `Xor`, for each bit.
    Xor,
    /// `Eqv`, for each bit.
    Equivalent,
    /// `Imp`, for each bit.
    Implies,
}

impl Unary {
    /// The type of the result, or `None` if there is none for texts.
    #[must_use]
    pub const fn kind(self, kind: Kind) -> Option<Kind> {
        match (self, kind) {
            (_, Kind::Text) => None,
            (Self::Not, Kind::Single | Kind::Double) => Some(Kind::Long),
            (_, kind) => Some(kind),
        }
    }

    /// Applies the operator.
    ///
    /// # Errors
    /// [`Fault::TYPE_MISMATCH`] for texts, [`Fault::OVERFLOW`] if the result does not fit.
    pub fn apply(self, value: &Value) -> Result<Value, Fault> {
        match (self, value) {
            (Self::Negate, Value::Single(number)) => Ok(Value::Single(-number)),
            (Self::Negate, Value::Double(number)) => Ok(Value::Double(-number)),
            (Self::Negate, _) => Binary::Subtract.apply(&Value::Integer(0), value),
            (Self::Not, Value::Integer(number)) => Ok(Value::Integer(!number)),
            (Self::Not, _) => value.to_long().map(|number| Value::Long(!number)),
        }
    }
}

impl Binary {
    /// Whether it compares two values.
    const fn compares(self) -> bool {
        matches!(
            self,
            Self::Equal
                | Self::Unequal
                | Self::Less
                | Self::LessOrEqual
                | Self::Greater
                | Self::GreaterOrEqual
        )
    }

    /// The type of the result, or `None` if the two types do not go together.
    #[must_use]
    pub fn kind(self, left: Kind, right: Kind) -> Option<Kind> {
        if self == Self::Join {
            return Some(Kind::Text);
        }
        if left.is_number() != right.is_number() {
            return None;
        }
        if self.compares() {
            return Some(Kind::Integer);
        }
        if left == Kind::Text {
            return (self == Self::Add).then_some(Kind::Text);
        }

        let is_small = |kind| matches!(kind, Kind::Integer | Kind::Single);
        Some(match self {
            Self::Divide if is_small(left) && is_small(right) => Kind::Single,
            Self::Power | Self::Divide => Kind::Double,
            Self::Add | Self::Subtract | Self::Multiply => match (left, right) {
                (Kind::Integer, Kind::Integer) => Kind::Integer,
                (Kind::Integer | Kind::Long, Kind::Integer | Kind::Long) => Kind::Long,
                _ if is_small(left) && is_small(right) => Kind::Single,
                _ => Kind::Double,
            },
            _ if left == Kind::Integer && right == Kind::Integer => Kind::Integer,
            _ => Kind::Long,
        })
    }

    /// Applies the operator.
    ///
    /// # Errors
    /// [`Fault::TYPE_MISMATCH`] if the types do not go together, and otherwise what goes wrong in
    /// arithmetic: [`Fault::OVERFLOW`], [`Fault::DIVISION`], [`Fault::ILLEGAL_CALL`] and
    /// [`Fault::STRING_SPACE`].
    pub fn apply(self, left: &Value, right: &Value) -> Result<Value, Fault> {
        let kind = self
            .kind(left.kind(), right.kind())
            .ok_or(Fault::TYPE_MISMATCH)?;

        if self.compares() {
            return Ok(Value::flag(self.holds(order(left, right)?)));
        }

        match kind {
            Kind::Text => join(left, right),
            Kind::Integer | Kind::Long => {
                let result = self.calculate_whole(left.to_long()?, right.to_long()?)?;
                narrow(result, kind)
            }
            Kind::Single => single(self.calculate(left.to_double()?, right.to_double()?)?),
            Kind::Double => double(self.calculate(left.to_double()?, right.to_double()?)?),
        }
    }

    /// Whether a comparison is true for two values in this order.
    const fn holds(self, order: Ordering) -> bool {
        match self {
            Self::Equal => order.is_eq(),
            Self::Unequal => order.is_ne(),
            Self::Less => order.is_lt(),
            Self::LessOrEqual => order.is_le(),
            Self::Greater => order.is_gt(),
            _ => order.is_ge(),
        }
    }

    /// Arithmetic with whole numbers. The result always fits into 64 bits.
    fn calculate_whole(self, left: i32, right: i32) -> Result<i64, Fault> {
        let (left, right) = (i64::from(left), i64::from(right));

        Ok(match self {
            Self::Add => left + right,
            Self::Subtract => left - right,
            Self::Multiply => left * right,
            Self::DivideWhole | Self::Modulo if right == 0 => return Err(Fault::DIVISION),
            Self::DivideWhole => left / right,
            Self::Modulo => left % right,
            Self::And => left & right,
            Self::Or => left | right,
            Self::Xor => left ^ right,
            Self::Equivalent => !(left ^ right),
            Self::Implies => !left | right,
            _ => return Err(Fault::TYPE_MISMATCH),
        })
    }

    /// Arithmetic with fractions. The result may be infinite.
    fn calculate(self, left: f64, right: f64) -> Result<f64, Fault> {
        Ok(match self {
            Self::Add => left + right,
            Self::Subtract => left - right,
            Self::Multiply => left * right,
            Self::Divide if right == 0.0 => return Err(Fault::DIVISION),
            Self::Divide => left / right,
            Self::Power if left == 0.0 && right < 0.0 => return Err(Fault::DIVISION),
            Self::Power if left < 0.0 && right.fract() != 0.0 => return Err(Fault::ILLEGAL_CALL),
            Self::Power => left.powf(right),
            _ => return Err(Fault::TYPE_MISMATCH),
        })
    }
}

/// A whole number as a value of the type `kind`.
fn narrow(number: i64, kind: Kind) -> Result<Value, Fault> {
    let value = if kind == Kind::Integer {
        i16::try_from(number).map(Value::Integer)
    } else {
        i32::try_from(number).map(Value::Long)
    };

    value.map_err(|_| Fault::OVERFLOW)
}

/// Compares two numbers or two texts.
fn order(left: &Value, right: &Value) -> Result<Ordering, Fault> {
    if let (Value::Text(left), Value::Text(right)) = (left, right) {
        return Ok(left.cmp(right));
    }

    let order = left.to_double()?.partial_cmp(&right.to_double()?);

    Ok(order.expect("all numbers are finite"))
}

/// Puts two values together as a text.
fn join(left: &Value, right: &Value) -> Result<Value, Fault> {
    let (left, right) = (text(left), text(right));
    if left.len() + right.len() > MAX_TEXT {
        return Err(Fault::STRING_SPACE);
    }

    Value::from_text([&*left, &*right].concat())
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// No pair of whole numbers overflows before [`narrow`] looks at the result, or divides by zero.
    #[kani::proof]
    fn whole_numbers_never_panic() {
        let operators = [
            Binary::Multiply,
            Binary::DivideWhole,
            Binary::Modulo,
            Binary::Add,
            Binary::Subtract,
            Binary::And,
            Binary::Or,
            Binary::Xor,
            Binary::Equivalent,
            Binary::Implies,
        ];
        let index: usize = kani::any_where(|index| *index < operators.len());

        let _ = operators[index].calculate_whole(kani::any(), kani::any());
    }

    /// Operators for bits never leave the type of their operands, so they cannot fail.
    #[kani::proof]
    fn bits_always_fit() {
        let (left, right): (i16, i16) = (kani::any(), kani::any());

        for operator in [
            Binary::And,
            Binary::Or,
            Binary::Xor,
            Binary::Equivalent,
            Binary::Implies,
        ] {
            let result = operator.calculate_whole(left.into(), right.into());
            assert!(result.is_ok_and(|result| narrow(result, Kind::Integer).is_ok()));
        }
    }
}
