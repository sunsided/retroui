//! Statements that use files.

use super::Compiler;
use crate::{
    Kind,
    image::{FileAction, Op, Printer, Root},
    problem::Wrong,
    syntax::{Expression, FileStatement},
};

impl Compiler {
    /// Adds a statement about files.
    pub fn file(&mut self, statement: &FileStatement) -> Result<(), Wrong> {
        match statement {
            FileStatement::Open { name, mode, number } => {
                self.expression_as(name, Kind::Text)?;
                self.expression_as(number, Kind::Long)?;
                self.emit(Op::File(FileAction::Open(*mode)));
            }
            FileStatement::Close(numbers) => {
                for number in numbers {
                    self.expression_as(number, Kind::Long)?;
                    self.emit(Op::File(FileAction::Close));
                }
                if numbers.is_empty() {
                    self.emit(Op::File(FileAction::CloseAll));
                }
            }
            FileStatement::Kill(name) => {
                self.expression_as(name, Kind::Text)?;
                self.emit(Op::File(FileAction::Kill));
            }
            FileStatement::Write { number, values } => {
                let number = self.file_number(number)?;
                for (index, value) in values.iter().enumerate() {
                    self.emit(Op::Load(number));
                    self.expression(value)?;
                    self.emit(Op::File(FileAction::Write {
                        is_first: index == 0,
                    }));
                }
                self.emit(Op::Load(number));
                self.emit(Op::PrintEnd(Printer::File));
            }
            FileStatement::Input {
                number,
                variables,
                is_line,
            } => {
                let number = self.file_number(number)?;
                for variable in variables {
                    self.assign_with(variable, |compiler, kind| {
                        compiler.emit(Op::Load(number));
                        if *is_line {
                            compiler.emit(Op::File(FileAction::ReadLine));
                            compiler.convert(variable.position, Kind::Text, kind)
                        } else {
                            compiler.emit(Op::File(FileAction::ReadItem(kind)));
                            Ok(())
                        }
                    })?;
                }
            }
        }

        Ok(())
    }

    /// Computes the number of a file once, for several operations. Returns the variable with it.
    pub fn file_number(&mut self, number: &Expression) -> Result<Root, Wrong> {
        self.expression_as(number, Kind::Long)?;
        let cell = self.cell(Kind::Long);
        self.emit(Op::Store(cell));

        Ok(cell)
    }
}
