//! Expressions.

use super::{Compiler, builtin, scope::Symbol, variable::flag};
use crate::{
    Kind,
    image::Op,
    problem::{Wrong, wrong},
    syntax::{Expression, Path, Term},
};

impl Compiler {
    /// Pushes the value of an expression. Returns its type.
    pub fn expression(&mut self, expression: &Expression) -> Result<Kind, Wrong> {
        let mismatch = || (expression.position, "Type mismatch".into());

        match &expression.term {
            Term::Missing => wrong(expression.position, "Argument not optional"),
            Term::Literal(value) => {
                self.constant(value.clone());
                Ok(value.kind())
            }
            Term::Group(inner) => self.expression(inner),
            Term::Path(path) => self.read(path),
            Term::Unary(operator, operand) => {
                let kind = self.expression(operand)?;
                self.emit(Op::Unary(*operator));
                operator.kind(kind).ok_or_else(mismatch)
            }
            Term::Binary(operator, operands) => {
                let left = self.expression(&operands[0])?;
                let right = self.expression(&operands[1])?;
                self.emit(Op::Binary(*operator));
                operator.kind(left, right).ok_or_else(mismatch)
            }
        }
    }

    /// Pushes the value of an expression as this type.
    pub fn expression_as(&mut self, expression: &Expression, kind: Kind) -> Result<(), Wrong> {
        let found = self.expression(expression)?;

        self.convert(expression.position, found, kind)
    }

    /// Pushes a number of any type, such as a condition. Returns its type.
    pub fn number(&mut self, expression: &Expression) -> Result<Kind, Wrong> {
        let kind = self.expression(expression)?;

        if kind.is_number() {
            Ok(kind)
        } else {
            wrong(expression.position, "Type mismatch")
        }
    }

    /// Pushes the value of a variable, a constant or a function.
    fn read(&mut self, path: &Path) -> Result<Kind, Wrong> {
        if let Some(variable) = self.variable(path) {
            let target = self.locate(path, variable)?;
            return self.load(path.position, &target);
        }
        if let Some(object) = self.object(path) {
            return self.read_object(path, object);
        }

        let [part] = &path.parts[..] else {
            let name = &path.parts[0].name.text;
            return wrong(path.position, format!("Variable not defined: {name}"));
        };

        if let Some(Symbol::Constant(value)) = self.symbol(&part.name.key).cloned() {
            if part.arguments.is_some() {
                return wrong(path.position, "A constant is no array");
            }
            let kind = value.kind();
            self.constant(value);
            return Ok(kind);
        }

        let arguments = part.arguments.as_deref().unwrap_or_default();
        if let Some(index) = self.procedure(&part.name.key) {
            return match self.call(path.position, index, arguments)? {
                Some(kind) => Ok(kind),
                None => wrong(path.position, "A Sub has no value"),
            };
        }
        if builtin::is_function(&part.name) {
            return self.builtin(path.position, &part.name, arguments);
        }
        if let Some(value) = flag(&part.name).filter(|_| part.arguments.is_none()) {
            self.constant(value);
            return Ok(Kind::Integer);
        }
        if part.arguments.is_some() {
            let text = format!("Function or array not defined: {}", part.name.text);
            return wrong(path.position, text);
        }

        let variable = self.variable_or_new(path)?;
        let target = self.locate(path, variable)?;
        self.load(path.position, &target)
    }
}
