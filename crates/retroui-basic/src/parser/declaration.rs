//! Units, procedures and variables.

use super::Parser;
use crate::{
    Kind,
    lexer::Token,
    problem::{Wrong, wrong},
    syntax::{
        Action, Bounds, Declaration, Parameter, Procedure, Record, Statement, TypeName, Unit,
    },
};

/// The statements that give names a type by their first letter.
const DEFAULTS: [(&str, Kind); 5] = [
    ("defint", Kind::Integer),
    ("deflng", Kind::Long),
    ("defsng", Kind::Single),
    ("defdbl", Kind::Double),
    ("defstr", Kind::Text),
];

impl Parser {
    /// Reads a whole unit.
    pub(super) fn unit(&mut self) -> Result<Unit, Wrong> {
        let mut unit = Unit::default();

        while !self.is_done() {
            if *self.peek() == Token::End || self.is_symbol(":") {
                self.advance();
                continue;
            }

            self.operators = 0;
            self.unit_item(&mut unit)?;
            if !self.is_done() {
                self.expect_end()?;
            }
        }

        Ok(unit)
    }

    /// Reads a procedure, or something that is declared outside of them.
    fn unit_item(&mut self, unit: &mut Unit) -> Result<(), Wrong> {
        if self.take_word("option") {
            return self.option(unit);
        }
        if self.take_word("type") {
            unit.records.push(self.record()?);
            return Ok(());
        }
        for (key, kind) in DEFAULTS {
            if self.take_word(key) {
                let ranges = self.list(Self::letters)?;
                let ranges = ranges.into_iter().map(|(first, last)| (first, last, kind));
                unit.defaults.extend(ranges);
                return Ok(());
            }
        }

        let begins_procedure =
            |token: &Token| super::is_key(token, "sub") || super::is_key(token, "function");
        let has_access = self.is_word("private") || self.is_word("public");
        if begins_procedure(self.peek()) || (has_access && begins_procedure(self.peek_second())) {
            unit.procedures.push(self.procedure()?);
            return Ok(());
        }

        let position = self.position();
        let Some(action) = self.declaration_statement()? else {
            return wrong(position, "Invalid outside of a procedure");
        };
        unit.declarations.push(Statement { position, action });

        Ok(())
    }

    /// Reads what follows `Option`.
    fn option(&mut self, unit: &mut Unit) -> Result<(), Wrong> {
        if self.take_word("explicit") {
            unit.explicit = true;
            return Ok(());
        }
        self.expect_word("base", "Explicit or Base")?;

        unit.base = match self.peek() {
            Token::Literal(value) if value.to_long() == Ok(0) => 0,
            Token::Literal(value) if value.to_long() == Ok(1) => 1,
            _ => return self.expected("0 or 1"),
        };
        self.advance();

        Ok(())
    }

    /// Reads a range of letters like `A-Z`, or a single one.
    fn letters(&mut self) -> Result<(char, char), Wrong> {
        let first = self.letter()?;
        let last = if self.take_symbol("-") {
            self.letter()?
        } else {
            first
        };

        Ok((first, last))
    }

    /// Reads a single letter.
    fn letter(&mut self) -> Result<char, Wrong> {
        let mut letters = match self.peek() {
            Token::Word(word) => word.key.chars(),
            _ => "".chars(),
        };

        match (letters.next(), letters.next()) {
            (Some(letter), None) => {
                self.advance();
                Ok(letter)
            }
            _ => self.expected("letter"),
        }
    }

    /// Reads what follows `Type`.
    fn record(&mut self) -> Result<Record, Wrong> {
        let position = self.position();
        let name = self.name()?;
        self.expect_end()?;

        let mut fields = Vec::new();
        while !(self.is_word("end") && super::is_key(self.peek_second(), "type")) {
            if self.is_done() {
                return self.expected("End Type");
            }
            if *self.peek() != Token::End {
                fields.push(self.variable()?);
            }
            self.expect_end()?;
        }
        self.advance();
        self.advance();

        Ok(Record {
            name,
            position,
            fields,
        })
    }

    /// Reads a procedure, which is next.
    fn procedure(&mut self) -> Result<Procedure, Wrong> {
        let is_private = self.take_word("private");
        self.take_word("public");
        let is_function = self.take_word("function");
        let (key, shown) = if is_function {
            ("function", "End Function")
        } else {
            self.expect_word("sub", "Sub")?;
            ("sub", "End Sub")
        };

        let position = self.position();
        let name = self.name()?;
        let parameters = self.parameters()?;
        let result = self.type_name()?;
        if result.is_some() && !is_function {
            return wrong(position, "Only a Function has a type");
        }
        self.expect_end()?;

        let body = self.block()?;
        let end = self.position();
        self.expect_word("end", shown)?;
        self.expect_word(key, shown)?;

        Ok(Procedure {
            name,
            position,
            is_function,
            is_private,
            result,
            parameters,
            body,
            end,
        })
    }

    /// Reads the parameters of a procedure in brackets, if there are any.
    fn parameters(&mut self) -> Result<Vec<Parameter>, Wrong> {
        if !self.take_symbol("(") || self.take_symbol(")") {
            return Ok(Vec::new());
        }

        let parameters = self.list(|parser| {
            let by_value = parser.take_word("byval");
            let position = parser.position();
            let declaration = parser.variable()?;
            if declaration.bounds.as_ref().is_some_and(|b| !b.is_empty()) {
                return wrong(
                    position,
                    "The size of an array is not a part of the parameter",
                );
            }

            Ok(Parameter {
                declaration,
                by_value,
            })
        })?;
        self.expect_symbol(")")?;

        Ok(parameters)
    }

    /// Reads a variable with its size and type.
    pub(super) fn variable(&mut self) -> Result<Declaration, Wrong> {
        let position = self.position();
        let name = self.name()?;
        let bounds = if self.take_symbol("(") {
            Some(self.bounds()?)
        } else {
            None
        };
        let kind_position = self.position();
        let kind = self.type_name()?;

        if let (Some(suffix), Some(kind)) = (name.suffix, &kind)
            && !matches!(kind, TypeName::Plain(kind) if *kind == suffix)
        {
            return wrong(kind_position, "The type does not match the name");
        }

        Ok(Declaration {
            name,
            position,
            bounds,
            kind,
        })
    }

    /// Reads the dimensions of an array and the closing bracket.
    fn bounds(&mut self) -> Result<Vec<Bounds>, Wrong> {
        if self.take_symbol(")") {
            return Ok(Vec::new());
        }

        let bounds = self.list(|parser| {
            let first = parser.expression()?;
            if parser.take_word("to") {
                Ok((Some(first), parser.expression()?))
            } else {
                Ok((None, first))
            }
        })?;
        self.expect_symbol(")")?;

        Ok(bounds)
    }

    /// Reads a statement that declares something, if there is one.
    pub(super) fn declaration_statement(&mut self) -> Result<Option<Action>, Wrong> {
        let is_global = self.take_word("global") || self.take_word("public");

        if self.take_word("const") {
            let constants = self.list(|parser| {
                let position = parser.position();
                let name = parser.name()?;
                parser.expect_symbol("=")?;
                Ok((name, position, parser.expression()?))
            })?;
            return Ok(Some(Action::Const {
                is_global,
                constants,
            }));
        }

        if is_global || self.take_word("dim") || self.take_word("private") {
            let variables = self.list(Self::variable)?;
            return Ok(Some(Action::Dim {
                is_global,
                variables,
            }));
        }

        Ok(None)
    }
}
