//! Expressions.

use super::Parser;
use crate::{
    lexer::Token,
    problem::{Wrong, wrong},
    syntax::{Expression, Part, Path, Term},
    value::{Binary, Unary},
};

/// How many operators there can be in a statement.
const MAX_OPERATORS: usize = 250;
/// Operators between two values with how strongly they bind.
const OPERATORS: [(&str, Binary, u8); 19] = [
    ("imp", Binary::Implies, 1),
    ("eqv", Binary::Equivalent, 2),
    ("xor", Binary::Xor, 3),
    ("or", Binary::Or, 4),
    ("and", Binary::And, 5),
    ("=", Binary::Equal, 7),
    ("<>", Binary::Unequal, 7),
    ("<=", Binary::LessOrEqual, 7),
    (">=", Binary::GreaterOrEqual, 7),
    ("<", Binary::Less, 7),
    (">", Binary::Greater, 7),
    ("&", Binary::Join, 8),
    ("+", Binary::Add, 9),
    ("-", Binary::Subtract, 9),
    ("mod", Binary::Modulo, 10),
    ("\\", Binary::DivideWhole, 11),
    ("*", Binary::Multiply, 12),
    ("/", Binary::Divide, 12),
    ("^", Binary::Power, 14),
];
/// How strongly `Not` binds: more than `And`, less than a comparison.
const NOT: u8 = 6;
/// How strongly a sign binds: more than `*`, less than `^`.
const SIGN: u8 = 13;

impl Parser {
    /// Reads an expression.
    pub(super) fn expression(&mut self) -> Result<Expression, Wrong> {
        self.operation(0)
    }

    /// Reads values and operators that bind more strongly than `least`.
    fn operation(&mut self, least: u8) -> Result<Expression, Wrong> {
        self.nested(|parser| {
            let mut left = parser.signed()?;

            while let Some((operator, strength)) = parser.operator().filter(|next| next.1 > least) {
                parser.count_operator()?;
                parser.advance();
                let right = parser.operation(strength)?;
                left = Expression {
                    position: left.position,
                    term: Term::Binary(operator, Box::new([left, right])),
                };
            }

            Ok(left)
        })
    }

    /// Counts the operators of a statement. A long chain of them is nested as well, only to the left.
    fn count_operator(&mut self) -> Result<(), Wrong> {
        self.operators += 1;

        if self.operators > MAX_OPERATORS {
            return wrong(self.position(), "Expression too complex");
        }

        Ok(())
    }

    /// The operator that is next, if any.
    fn operator(&self) -> Option<(Binary, u8)> {
        let shown = match self.peek() {
            Token::Symbol(symbol) => symbol,
            Token::Word(word) if word.suffix.is_none() => &*word.key,
            _ => return None,
        };
        let mut operators = OPERATORS.iter();

        operators
            .find(|(name, ..)| *name == shown)
            .map(|(_, operator, strength)| (*operator, *strength))
    }

    /// Reads a value, which may have operators in front.
    fn signed(&mut self) -> Result<Expression, Wrong> {
        let position = self.position();
        let (operator, strength) = if self.take_symbol("-") {
            (Unary::Negate, SIGN)
        } else if self.take_word("not") {
            (Unary::Not, NOT)
        } else if self.take_symbol("+") {
            return self.operation(SIGN);
        } else {
            return self.value();
        };
        let operand = self.operation(strength)?;

        Ok(Expression {
            position,
            term: Term::Unary(operator, Box::new(operand)),
        })
    }

    /// Reads a single value.
    fn value(&mut self) -> Result<Expression, Wrong> {
        let position = self.position();

        let term = if let Token::Literal(value) = self.peek() {
            let value = value.clone();
            self.advance();
            Term::Literal(value)
        } else if self.take_symbol("(") {
            let inner = self.expression()?;
            self.expect_symbol(")")?;
            Term::Group(Box::new(inner))
        } else if matches!(self.peek(), Token::Word(word) if !super::is_reserved(word)) {
            Term::Path(self.path()?)
        } else {
            return self.expected("expression");
        };

        Ok(Expression { position, term })
    }

    /// Reads names with points between them, and everything in brackets behind each.
    pub(super) fn path(&mut self) -> Result<Path, Wrong> {
        self.path_with(|parser| {
            if parser.take_symbol("(") {
                parser.arguments(")").map(Some)
            } else {
                Ok(None)
            }
        })
    }

    /// Reads names with points between them, without anything in brackets.
    pub(super) fn plain_path(&mut self) -> Result<Path, Wrong> {
        self.path_with(|_| Ok(None))
    }

    /// Reads the names of a call without `Call`. Brackets belong to them only in front of a point, as in
    /// `List1(2).AddItem (a)`.
    pub(super) fn called_path(&mut self) -> Result<Path, Wrong> {
        self.path_with(|parser| {
            let start = parser.at;
            if !parser.take_symbol("(") {
                return Ok(None);
            }

            let arguments = parser.arguments(")")?;
            if parser.is_symbol(".") {
                Ok(Some(arguments))
            } else {
                parser.at = start;
                Ok(None)
            }
        })
    }

    /// Reads names with points between them. `arguments` reads what follows each name.
    fn path_with(
        &mut self,
        mut arguments: impl FnMut(&mut Self) -> Result<Option<Vec<Expression>>, Wrong>,
    ) -> Result<Path, Wrong> {
        let position = self.position();
        let mut parts = Vec::new();

        loop {
            parts.push(Part {
                name: self.name()?,
                arguments: arguments(self)?,
            });

            if !self.take_symbol(".") {
                return Ok(Path { position, parts });
            }
        }
    }

    /// Reads arguments up to a closing bracket and takes that. Some can be left out.
    fn arguments(&mut self, end: &str) -> Result<Vec<Expression>, Wrong> {
        if self.take_symbol(end) {
            return Ok(Vec::new());
        }
        let arguments = self.list(Self::argument)?;
        self.expect_symbol(end)?;

        Ok(arguments)
    }

    /// Reads the arguments of a call without brackets.
    pub(super) fn open_arguments(&mut self) -> Result<Vec<Expression>, Wrong> {
        if self.is_at_end() {
            Ok(Vec::new())
        } else {
            self.list(Self::argument)
        }
    }

    /// Reads an argument, or nothing if it was left out.
    pub(super) fn argument(&mut self) -> Result<Expression, Wrong> {
        if self.is_symbol(",") || self.is_symbol(")") || self.is_at_end() {
            return Ok(Expression {
                position: self.position(),
                term: Term::Missing,
            });
        }

        self.expression()
    }
}
