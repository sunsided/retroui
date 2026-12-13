//! Statements that use files.

use super::Parser;
use crate::{
    image::Mode,
    lexer::Token,
    problem::Wrong,
    syntax::{Action, Expression, FileStatement},
};

impl Parser {
    /// Reads a statement about files, if that is next.
    pub(super) fn file_statement(&mut self) -> Result<Option<Action>, Wrong> {
        let Token::Word(word) = self.peek() else {
            return Ok(None);
        };
        let next = self.peek_second();
        let is_file = *next == Token::Symbol("#");
        // All of these names are allowed for variables as well.
        let is_variable = matches!(next, Token::Symbol("=" | ".")) || word.suffix.is_some();
        let read: fn(&mut Self) -> Result<FileStatement, Wrong> = match &*word.key {
            _ if is_variable => return Ok(None),
            "open" => Self::open,
            "close" => Self::close,
            "kill" => |parser: &mut Self| parser.expression().map(FileStatement::Kill),
            "write" if is_file => Self::write,
            "input" if is_file => |parser: &mut Self| parser.input(false),
            "line" if matches!(next, Token::Word(word) if word.key == "input") => {
                self.advance();
                |parser: &mut Self| parser.input(true)
            }
            _ => return Ok(None),
        };
        self.advance();

        read(self).map(Action::File).map(Some)
    }

    /// Reads what follows `Open`.
    fn open(&mut self) -> Result<FileStatement, Wrong> {
        let name = self.expression()?;
        self.expect_word("for", "For")?;
        let mode = if self.take_word("input") {
            Mode::Input
        } else if self.take_word("output") {
            Mode::Output
        } else if self.take_word("append") {
            Mode::Append
        } else {
            return self.expected("Input, Output or Append");
        };
        self.expect_word("as", "As")?;
        let number = self.file_number()?;

        Ok(FileStatement::Open { name, mode, number })
    }

    /// Reads what follows `Close`.
    fn close(&mut self) -> Result<FileStatement, Wrong> {
        let numbers = if self.is_at_end() {
            Vec::new()
        } else {
            self.list(Self::file_number)?
        };

        Ok(FileStatement::Close(numbers))
    }

    /// Reads what follows `Write`.
    fn write(&mut self) -> Result<FileStatement, Wrong> {
        let number = self.file_number()?;
        let mut values = Vec::new();
        while !self.is_at_end() {
            if !self.take_symbol(";") {
                self.expect_symbol(",")?;
            }
            if !self.is_at_end() {
                values.push(self.expression()?);
            }
        }

        Ok(FileStatement::Write { number, values })
    }

    /// Reads what follows `Input`.
    fn input(&mut self, is_line: bool) -> Result<FileStatement, Wrong> {
        let number = self.file_number()?;
        self.expect_symbol(",")?;
        let variables = if is_line {
            vec![self.path()?]
        } else {
            self.list(Self::path)?
        };

        Ok(FileStatement::Input {
            number,
            variables,
            is_line,
        })
    }

    /// Reads the number of a file, which can have a `#` in front.
    pub(super) fn file_number(&mut self) -> Result<Expression, Wrong> {
        self.take_symbol("#");

        self.expression()
    }
}
