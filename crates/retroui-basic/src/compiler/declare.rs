//! Types, constants, variables and signatures.

use std::collections::BTreeMap;

use super::{
    Compiler,
    scope::{Parameter, Record, Shape, Signature, Sizing, Symbol, Variable},
    small,
};
use crate::{
    Kind, Value,
    image::{ArrayPlan, Root},
    lexer::Word,
    problem::{Position, Wrong, wrong},
    syntax::{self, Action, Bounds, Declaration, Expression, Term, TypeName},
    value::{Binary, Unary},
};

/// Most dimensions of an array.
pub const MAX_DIMENSIONS: usize = 60;
/// Most values a record consists of, with all records in it.
const MAX_RECORD: usize = 1000;

/// How long a variable lives, and who knows it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    /// All the time, for all units.
    Shared,
    /// All the time, for this unit.
    Unit,
    /// All the time, for this procedure.
    Static,
    /// During a call of this procedure.
    Local,
}

impl Compiler {
    /// Declares the types of a unit.
    pub fn declare_records(&mut self, unit: &syntax::Unit) -> Result<(), Wrong> {
        for record in &unit.records {
            let name = record.name.key.clone();
            if self.records.iter().any(|other| other.name == name) {
                return duplicate(record.position, &record.name);
            }

            let mut kinds = Vec::new();
            let mut fields = BTreeMap::new();
            for field in &record.fields {
                if field.bounds.is_some() {
                    return wrong(field.position, "A Type cannot contain arrays");
                }
                let shape = self.shape(&field.name, field.kind.as_ref())?;
                let place = (small(kinds.len()), shape);
                if fields.insert(field.name.key.clone(), place).is_some() {
                    return duplicate(field.position, &field.name);
                }
                kinds.extend(self.kinds(shape));
                if kinds.len() > MAX_RECORD {
                    return wrong(field.position, "Type too large");
                }
            }
            if kinds.is_empty() {
                return wrong(record.position, "A Type needs at least one element");
            }

            self.records.push(Record {
                name,
                kinds,
                fields,
            });
        }

        Ok(())
    }

    /// Declares the variables, constants and procedures of a unit.
    pub fn declare_unit(&mut self, unit: &syntax::Unit) -> Result<(), Wrong> {
        for statement in &unit.declarations {
            match &statement.action {
                Action::Dim {
                    is_global,
                    variables,
                } => {
                    let reach = reach(*is_global);
                    for variable in variables {
                        self.declare(variable, reach)?;
                    }
                }
                Action::Const {
                    is_global,
                    constants,
                } => self.declare_constants(constants, reach(*is_global))?,
                _ => return wrong(statement.position, "Invalid outside of a procedure"),
            }
        }

        for procedure in &unit.procedures {
            self.declare_procedure(procedure)?;
        }

        Ok(())
    }

    /// Declares the name and the parameters of a procedure.
    fn declare_procedure(&mut self, procedure: &syntax::Procedure) -> Result<(), Wrong> {
        let mut parameters = Vec::new();
        for parameter in &procedure.parameters {
            let declaration = &parameter.declaration;
            let shape = self.shape(&declaration.name, declaration.kind.as_ref())?;
            let is_array = declaration.bounds.is_some();
            if parameter.by_value && (is_array || matches!(shape, Shape::Record(_))) {
                return wrong(declaration.position, "ByVal is only for single values");
            }

            parameters.push(Parameter {
                shape,
                is_array,
                by_value: parameter.by_value,
            });
        }

        let result = if procedure.is_function {
            match self.shape(&procedure.name, procedure.result.as_ref())? {
                Shape::Plain(kind) => Some(kind),
                Shape::Record(_) => {
                    return wrong(procedure.position, "A Function cannot return a Type");
                }
            }
        } else {
            None
        };

        let index = small(self.signatures.len());
        self.signatures.push(Signature { parameters, result });

        let key = procedure.name.key.clone();
        let unit = &mut self.units[self.unit];
        let is_new = !unit.names.contains_key(&key)
            && !unit.controls.contains_key(&key)
            && unit.procedures.insert(key.clone(), index).is_none()
            && (unit.form.is_some()
                || procedure.is_private
                || self.shared_procedures.insert(key, index).is_none());
        if !is_new {
            return duplicate(procedure.position, &procedure.name);
        }

        self.connect_event(procedure.position, &procedure.name.key, index)
    }

    /// Declares the parameters of a procedure and its result for its own code.
    pub fn declare_parameters(
        &mut self,
        procedure: &syntax::Procedure,
        signature: &Signature,
    ) -> Result<(), Wrong> {
        // The machine expects the copies in front of all other variables.
        for (parameter, known) in procedure.parameters.iter().zip(&signature.parameters) {
            let root = match known.shape {
                Shape::Plain(kind) if known.by_value => self.cell(kind),
                _ => {
                    self.scope.references += 1;
                    Root::Parameter(self.scope.references - 1)
                }
            };
            let variable = Variable {
                root,
                shape: known.shape,
                array: known.is_array.then_some(Sizing::Unknown),
            };
            let Declaration { name, position, .. } = &parameter.declaration;
            self.name(name, *position, Symbol::Variable(variable), Reach::Local)?;
        }

        if let Some(kind) = signature.result {
            let root = self.cell(kind);
            if let Root::Local(index) = root {
                self.scope.result = Some(index);
            }
            let variable = Variable {
                root,
                shape: Shape::Plain(kind),
                array: None,
            };
            let symbol = Symbol::Variable(variable);
            self.name(&procedure.name, procedure.position, symbol, Reach::Local)?;
        }

        Ok(())
    }

    /// Declares the variables of `Dim` or `Static` in a procedure.
    pub fn declare_locals(
        &mut self,
        variables: &[Declaration],
        is_static: bool,
    ) -> Result<(), Wrong> {
        let reach = if is_static {
            Reach::Static
        } else {
            Reach::Local
        };

        variables
            .iter()
            .try_for_each(|variable| self.declare(variable, reach))
    }

    /// Declares the constants of `Const` in a procedure.
    pub fn declare_local_constants(
        &mut self,
        constants: &[(Word, Position, Expression)],
    ) -> Result<(), Wrong> {
        self.declare_constants(constants, Reach::Local)
    }

    /// Declares constants.
    fn declare_constants(
        &mut self,
        constants: &[(Word, Position, Expression)],
        reach: Reach,
    ) -> Result<(), Wrong> {
        for (name, position, expression) in constants {
            let mut value = self.fixed(expression)?;
            if let Some(kind) = name.suffix {
                value = value
                    .convert(kind)
                    .or_else(|fault| wrong(*position, fault.message()))?;
            }
            self.name(name, *position, Symbol::Constant(value), reach)?;
        }

        Ok(())
    }

    /// Declares a variable or an array.
    fn declare(&mut self, declaration: &Declaration, reach: Reach) -> Result<(), Wrong> {
        let shape = self.shape(&declaration.name, declaration.kind.as_ref())?;
        let is_lasting = reach != Reach::Local;

        let variable = if let Some(bounds) = &declaration.bounds {
            let bounds = self.fixed_bounds(bounds, declaration.position)?;
            let sizing = if bounds.is_empty() {
                Sizing::Dynamic
            } else {
                Sizing::Fixed
            };

            Variable {
                root: self.array(shape, bounds, is_lasting),
                shape,
                array: Some(sizing),
            }
        } else {
            Variable {
                root: self.cells(shape, is_lasting),
                shape,
                array: None,
            }
        };

        self.name(
            &declaration.name,
            declaration.position,
            Symbol::Variable(variable),
            reach,
        )
    }

    /// Gives something a name, which has to be new.
    fn name(
        &mut self,
        name: &Word,
        position: Position,
        symbol: Symbol,
        reach: Reach,
    ) -> Result<(), Wrong> {
        let controls = &self.units[self.unit].controls;
        if reach == Reach::Unit && controls.contains_key(&name.key) {
            return duplicate(position, name);
        }

        let names = match reach {
            Reach::Shared => &mut self.shared,
            Reach::Unit => &mut self.units[self.unit].names,
            Reach::Static | Reach::Local => &mut self.scope.names,
        };

        if names.insert(name.key.clone(), symbol).is_some() {
            return duplicate(position, name);
        }

        Ok(())
    }

    /// Reserves a variable of the procedure that has no name.
    pub fn cell(&mut self, kind: Kind) -> Root {
        self.cells(Shape::Plain(kind), false)
    }

    /// Reserves room for a variable, which can be a lasting one.
    pub fn cells(&mut self, shape: Shape, is_lasting: bool) -> Root {
        let kinds = self.kinds(shape);
        let (cells, root): (_, fn(u32) -> Root) = if is_lasting {
            (&mut self.image.cells, Root::Global)
        } else {
            (&mut self.scope.cells, Root::Local)
        };
        let index = small(cells.len());
        cells.extend(kinds);

        root(index)
    }

    /// Reserves an array, which can be a lasting one.
    pub fn array(&mut self, shape: Shape, bounds: Vec<(i32, i32)>, is_lasting: bool) -> Root {
        let kinds = self.kinds(shape);
        let (arrays, root): (_, fn(u32) -> Root) = if is_lasting {
            (&mut self.image.arrays, Root::Global)
        } else {
            (&mut self.scope.arrays, Root::Local)
        };
        let index = small(arrays.len());
        arrays.push(ArrayPlan { kinds, bounds });

        root(index)
    }

    /// What a variable consists of, from its name and its type.
    pub fn shape(&self, name: &Word, kind: Option<&TypeName>) -> Result<Shape, Wrong> {
        match kind {
            Some(TypeName::Plain(kind)) => Ok(Shape::Plain(*kind)),
            Some(TypeName::Record(record, position)) => {
                let mut records = self.records.iter();
                match records.position(|known| known.name == record.key) {
                    Some(index) => Ok(Shape::Record(index)),
                    None => wrong(*position, format!("Type not defined: {}", record.text)),
                }
            }
            None => Ok(Shape::Plain(
                name.suffix.unwrap_or_else(|| self.default_kind(&name.key)),
            )),
        }
    }

    /// First and last index of each dimension, which have to be fixed.
    fn fixed_bounds(
        &self,
        bounds: &[Bounds],
        position: Position,
    ) -> Result<Vec<(i32, i32)>, Wrong> {
        if bounds.len() > MAX_DIMENSIONS {
            return wrong(position, "Too many dimensions");
        }

        let index = |expression: &Expression| {
            self.fixed(expression)?
                .to_long()
                .or_else(|fault| wrong(expression.position, fault.message()))
        };
        let bounds = bounds.iter().map(|(first, last)| {
            let start = match first {
                Some(first) => index(first)?,
                None => self.units[self.unit].base,
            };
            let end = index(last)?;
            if end < start {
                return wrong(last.position, "Subscript out of range");
            }

            Ok((start, end))
        });

        bounds.collect()
    }

    /// The value of an expression that only consists of fixed values.
    fn fixed(&self, expression: &Expression) -> Result<Value, Wrong> {
        let check = |result: Result<Value, crate::Fault>| {
            result.or_else(|fault| wrong(expression.position, fault.message()))
        };

        match &expression.term {
            Term::Literal(value) => Ok(value.clone()),
            Term::Group(inner) => self.fixed(inner),
            Term::Unary(operator, operand) => self.fixed_unary(*operator, operand, check),
            Term::Binary(operator, operands) => {
                let [left, right] = &**operands;
                check(Binary::apply(
                    *operator,
                    &self.fixed(left)?,
                    &self.fixed(right)?,
                ))
            }
            Term::Path(path) => match &path.parts[..] {
                [part] if part.arguments.is_none() => {
                    match (
                        self.symbol(&part.name.key),
                        super::variable::flag(&part.name),
                    ) {
                        (Some(Symbol::Constant(value)), _) => Ok(value.clone()),
                        (None, Some(value)) => Ok(value),
                        _ => wrong(expression.position, "Constant expression required"),
                    }
                }
                _ => wrong(expression.position, "Constant expression required"),
            },
            Term::Missing => wrong(expression.position, "Expected: expression"),
        }
    }

    /// The same for an operator in front of a value.
    fn fixed_unary(
        &self,
        operator: Unary,
        operand: &Expression,
        check: impl Fn(Result<Value, crate::Fault>) -> Result<Value, Wrong>,
    ) -> Result<Value, Wrong> {
        check(operator.apply(&self.fixed(operand)?))
    }
}

/// Who knows something that was declared outside of procedures.
const fn reach(is_global: bool) -> Reach {
    if is_global {
        Reach::Shared
    } else {
        Reach::Unit
    }
}

/// The problem that a name is already in use.
fn duplicate<T>(position: Position, name: &Word) -> Result<T, Wrong> {
    wrong(position, format!("Duplicate definition: {}", name.text))
}
