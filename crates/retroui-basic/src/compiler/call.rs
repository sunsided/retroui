//! Calls of procedures.

use super::{
    Compiler, builtin,
    scope::{Parameter, Shape, Sizing},
    variable::Target,
};
use crate::{
    Kind,
    image::Op,
    problem::{Position, Wrong, wrong},
    syntax::{Expression, Path, Term},
};

impl Compiler {
    /// Adds a call whose result does not matter.
    pub fn call_statement(&mut self, path: &Path) -> Result<(), Wrong> {
        if let Some(object) = self.object(path).filter(|_| path.parts.len() > 1) {
            return self.call_method(path, object);
        }

        let undefined = || {
            let name = &path.parts[0].name.text;
            wrong(
                path.position,
                format!("Sub or Function not defined: {name}"),
            )
        };
        let [part] = &path.parts[..] else {
            return undefined();
        };
        let arguments = part.arguments.as_deref().unwrap_or_default();

        let result = if let Some(index) = self.procedure(&part.name.key) {
            self.call(path.position, index, arguments)?
        } else if builtin::is_function(&part.name) {
            Some(self.builtin(path.position, &part.name, arguments)?)
        } else if let Some(form) = self.own_method(&part.name.key) {
            return self.call_method(path, form);
        } else {
            let op = match &*part.name.key {
                "load" => Op::LoadForm,
                "unload" => Op::UnloadForm,
                _ => return undefined(),
            };
            return self.load_form(path.position, arguments, op);
        };
        if result.is_some() {
            self.emit(Op::Drop);
        }

        Ok(())
    }

    /// Adds a call of the procedure with this index. Returns the type of its result, if it has one.
    pub fn call(
        &mut self,
        position: Position,
        index: u32,
        arguments: &[Expression],
    ) -> Result<Option<Kind>, Wrong> {
        let signature = self.signatures[index as usize].clone();
        if arguments.len() != signature.parameters.len() {
            return wrong(position, "Wrong number of arguments");
        }

        for (argument, parameter) in arguments.iter().zip(&signature.parameters) {
            self.argument(argument, *parameter)?;
        }
        self.emit(Op::Call(index));

        Ok(signature.result)
    }

    /// Adds an argument: a value or a reference.
    fn argument(&mut self, argument: &Expression, parameter: Parameter) -> Result<(), Wrong> {
        if let (Shape::Plain(kind), true) = (parameter.shape, parameter.by_value) {
            return self.expression_as(argument, kind);
        }

        if let Term::Path(path) = &argument.term
            && self.is_changeable(path)
        {
            let variable = self.variable_or_new(path)?;
            let target = self.locate(path, variable)?;
            let fits = match &target {
                Target::Array(array) => parameter.is_array && array.shape == parameter.shape,
                Target::Place(_, shape) | Target::Reference(shape) => {
                    !parameter.is_array && *shape == parameter.shape
                }
            };
            if !fits {
                return wrong(argument.position, "The parameter has another type");
            }
            self.refer(&target);
            return Ok(());
        }

        // Everything else is stored where the procedure can change it without any effect.
        let Shape::Plain(kind) = parameter.shape else {
            return wrong(argument.position, "The parameter has another type");
        };
        if parameter.is_array {
            return wrong(argument.position, "The parameter is an array");
        }
        self.expression_as(argument, kind)?;
        let copy = self.cell(kind);
        self.emit(Op::Store(copy));
        self.emit(Op::Refer(copy));

        Ok(())
    }

    /// Whether a path leads to a variable, perhaps a new one, so that a procedure can change it.
    fn is_changeable(&self, path: &Path) -> bool {
        let first = &path.parts[0];
        let is_new = path.parts.len() == 1
            && first.arguments.is_none()
            && self.symbol(&first.name.key).is_none()
            && self.object(path).is_none()
            && self.procedure(&first.name.key).is_none()
            && !builtin::is_function(&first.name)
            && super::variable::flag(&first.name).is_none();

        is_new || self.variable(path).is_some()
    }

    /// Adds `LBound` or `UBound`.
    pub fn bound(
        &mut self,
        position: Position,
        arguments: &[Expression],
        is_upper: bool,
    ) -> Result<Kind, Wrong> {
        let (array, dimension) = match arguments {
            [array] => (array, None),
            [array, dimension] => (array, Some(dimension)),
            _ => return wrong(position, "Wrong number of arguments"),
        };
        let root = self.whole_array(array)?.0;

        match dimension {
            Some(dimension) => self.expression_as(dimension, Kind::Long)?,
            None => self.constant(crate::Value::Long(1)),
        }
        self.emit(Op::Bound {
            array: root,
            is_upper,
        });

        Ok(Kind::Long)
    }

    /// The array that an expression stands for, and how it gets its size.
    fn whole_array(
        &mut self,
        expression: &Expression,
    ) -> Result<(crate::image::Root, Sizing), Wrong> {
        let Term::Path(path) = &expression.term else {
            return wrong(expression.position, "Expected: array");
        };

        self.array_at(path)
    }

    /// The same for a path.
    pub fn array_at(&mut self, path: &Path) -> Result<(crate::image::Root, Sizing), Wrong> {
        let variable = self.variable(path);
        let sizing = variable.and_then(|variable| variable.array);
        let is_whole = path.parts.len() == 1
            && path.parts[0]
                .arguments
                .as_ref()
                .is_none_or(std::vec::Vec::is_empty);

        match (variable, sizing) {
            (Some(variable), Some(sizing)) if is_whole => Ok((variable.root, sizing)),
            _ => wrong(path.position, "Expected: array"),
        }
    }
}
