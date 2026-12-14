//! Reading and changing variables.

use super::{
    Compiler,
    declare::MAX_DIMENSIONS,
    scope::{Shape, Symbol, Variable},
    small,
};
use crate::{
    Kind, Value,
    image::{Function, Op, Root},
    lexer::Word,
    problem::{Position, Wrong, wrong},
    syntax::{Expression, Part, Path, Term},
};

/// A variable that the next operations use.
pub enum Target {
    /// It has a fixed place.
    Place(Root, Shape),
    /// The last reference leads there.
    Reference(Shape),
    /// It is a whole array.
    Array(Variable),
}

impl Compiler {
    /// The variable that a path begins with, if it does. In a function, its own name is the result,
    /// but with arguments it is a call.
    pub fn variable(&self, path: &Path) -> Option<Variable> {
        let first = &path.parts[0];
        let Some(Symbol::Variable(variable)) = self.symbol(&first.name.key) else {
            return None;
        };
        let is_result = self.scope.is_function
            && matches!(variable.root, Root::Local(index) if self.scope.result == Some(index))
            && variable.array.is_none();

        (!is_result || first.arguments.is_none()).then_some(*variable)
    }

    /// The variable that a path begins with. It is declared by that if that is allowed.
    pub fn variable_or_new(&mut self, path: &Path) -> Result<Variable, Wrong> {
        if let Some(variable) = self.variable(path) {
            return Ok(variable);
        }

        let Part { name, arguments } = &path.parts[0];
        if self.symbol(&name.key).is_some()
            || self.object(path).is_some()
            || self.procedure(&name.key).is_some()
            || super::builtin::is_function(name)
            || flag(name).is_some()
        {
            return wrong(path.position, format!("Cannot be assigned: {}", name.text));
        }
        if arguments.is_some() {
            return wrong(path.position, format!("Array not defined: {}", name.text));
        }
        if self.units[self.unit].explicit || path.parts.len() > 1 {
            return wrong(
                path.position,
                format!("Variable not defined: {}", name.text),
            );
        }

        let shape = self.shape(name, None)?;
        let variable = Variable {
            root: self.cells(shape, false),
            shape,
            array: None,
        };
        let symbol = Symbol::Variable(variable);
        self.scope.names.insert(name.key.clone(), symbol);

        Ok(variable)
    }

    /// Adds what leads to the variable of a path, which begins with `variable`.
    pub fn locate(&mut self, path: &Path, variable: Variable) -> Result<Target, Wrong> {
        let Variable { root, shape, array } = variable;
        let first = &path.parts[0];

        let mut target = match (&first.arguments, array) {
            (None, None) => Target::Place(root, shape),
            (None, Some(_)) if path.parts.len() == 1 => Target::Array(variable),
            (Some(arguments), Some(_)) if arguments.is_empty() => Target::Array(variable),
            (Some(subscripts), Some(_)) => {
                self.subscripts(path.position, root, subscripts)?;
                Target::Reference(shape)
            }
            (None, Some(_)) => return wrong(path.position, "Subscript missing"),
            (Some(_), None) => {
                return wrong(path.position, format!("No array: {}", first.name.text));
            }
        };

        for part in &path.parts[1..] {
            target = self.field(path.position, target, part)?;
        }
        check_suffix(path, &target)?;

        Ok(target)
    }

    /// Adds what leads to an element of an array.
    fn subscripts(
        &mut self,
        position: Position,
        array: Root,
        subscripts: &[Expression],
    ) -> Result<(), Wrong> {
        if subscripts.len() > MAX_DIMENSIONS {
            return wrong(position, "Too many dimensions");
        }
        for subscript in subscripts {
            self.expression_as(subscript, Kind::Long)?;
        }

        let dimensions = dimensions(subscripts.len());
        self.emit(Op::Element { array, dimensions });

        Ok(())
    }

    /// Adds what leads from a record to one of its parts.
    fn field(&mut self, position: Position, record: Target, part: &Part) -> Result<Target, Wrong> {
        let (Target::Place(_, Shape::Record(index)) | Target::Reference(Shape::Record(index))) =
            record
        else {
            return wrong(position, format!("No element: {}", part.name.text));
        };
        let Some((offset, shape)) = self.records[index].fields.get(&part.name.key).copied() else {
            return wrong(position, format!("Element not defined: {}", part.name.text));
        };
        if part.arguments.is_some() {
            return wrong(position, format!("No array: {}", part.name.text));
        }

        Ok(match record {
            Target::Place(Root::Global(index), _) => {
                Target::Place(Root::Global(index + offset), shape)
            }
            Target::Place(Root::Local(index), _) => {
                Target::Place(Root::Local(index + offset), shape)
            }
            record => {
                self.refer(&record);
                if offset > 0 {
                    self.emit(Op::Offset(offset));
                }
                Target::Reference(shape)
            }
        })
    }

    /// Makes sure that the last reference leads to a target.
    pub fn refer(&mut self, target: &Target) {
        match target {
            Target::Place(root, _) => {
                self.emit(Op::Refer(*root));
            }
            Target::Array(variable) => {
                self.emit(Op::ReferArray(variable.root));
            }
            Target::Reference(_) => {}
        }
    }

    /// Pushes the value of a target. Returns its type.
    pub fn load(&mut self, position: Position, target: &Target) -> Result<Kind, Wrong> {
        match target {
            Target::Place(root, Shape::Plain(kind)) => {
                self.emit(Op::Load(*root));
                Ok(*kind)
            }
            Target::Reference(Shape::Plain(kind)) => {
                self.emit(Op::Fetch);
                Ok(*kind)
            }
            Target::Array(_) => wrong(position, "Subscript missing"),
            _ => wrong(position, "A Type has no single value"),
        }
    }

    /// Adds an assignment.
    pub fn assign(&mut self, path: &Path, value: &Expression) -> Result<(), Wrong> {
        if let Some(text) = self.replaced_text(path) {
            return self.replace(path, text, value);
        }
        if let Some(object) = self.object(path) {
            return self.assign_object(path, object, value);
        }

        let variable = self.variable_or_new(path)?;
        let target = self.locate(path, variable)?;
        if let Target::Place(_, Shape::Record(index)) | Target::Reference(Shape::Record(index)) =
            target
        {
            self.refer(&target);
            return self.copy(index, value);
        }

        let kind = plain(path.position, &target)?;
        self.expression_as(value, kind)?;
        self.store(&target);

        Ok(())
    }

    /// Lets a variable have the value that `push` adds, which gets to know the type.
    pub fn assign_with(
        &mut self,
        path: &Path,
        push: impl FnOnce(&mut Self, Kind) -> Result<(), Wrong>,
    ) -> Result<(), Wrong> {
        let variable = self.variable_or_new(path)?;
        let target = self.locate(path, variable)?;
        let kind = plain(path.position, &target)?;
        push(self, kind)?;
        self.store(&target);

        Ok(())
    }

    /// Stores the last value, which has the right type.
    fn store(&mut self, target: &Target) {
        self.emit(match target {
            Target::Place(root, _) => Op::Store(*root),
            _ => Op::Assign,
        });
    }

    /// Copies a record to where the last reference leads.
    fn copy(&mut self, index: usize, value: &Expression) -> Result<(), Wrong> {
        let mismatch = || wrong(value.position, "Type mismatch");
        let Term::Path(path) = &value.term else {
            return mismatch();
        };
        let Some(variable) = self.variable(path) else {
            return mismatch();
        };

        let source = self.locate(path, variable)?;
        match source {
            Target::Place(_, shape) | Target::Reference(shape) if shape == Shape::Record(index) => {
                self.refer(&source);
                self.emit(Op::Copy(small(self.records[index].kinds.len())));
                Ok(())
            }
            _ => mismatch(),
        }
    }

    /// The variable in `Mid$(text, 1, 2) = ...`, which looks like an array.
    fn replaced_text<'p>(&self, path: &'p Path) -> Option<&'p Path> {
        let [part] = &path.parts[..] else {
            return None;
        };
        if part.name.key != "mid" || self.symbol("mid").is_some() {
            return None;
        }

        match &part.arguments.as_ref()?.first()?.term {
            Term::Path(text) => Some(text),
            _ => None,
        }
    }

    /// Adds `Mid$(text, 1, 2) = value`.
    fn replace(&mut self, path: &Path, text: &Path, value: &Expression) -> Result<(), Wrong> {
        let arguments = path.parts[0].arguments.as_deref().unwrap_or_default();
        let (start, length) = match arguments {
            [_, start] => (start, None),
            [_, start, length] => (start, Some(length)),
            _ => return wrong(path.position, "Wrong number of arguments"),
        };

        let variable = self.variable_or_new(text)?;
        let target = self.locate(text, variable)?;
        if plain(text.position, &target)? != Kind::Text {
            return wrong(text.position, "Type mismatch");
        }
        // A reference is used up by reading, so it is needed twice.
        let source = self.locate_again(text, variable, &target)?;
        self.load(text.position, &source)?;

        self.expression_as(start, Kind::Long)?;
        match length {
            Some(length) => self.expression_as(length, Kind::Long)?,
            None => self.constant(Value::Long(i32::MAX)),
        }
        self.expression_as(value, Kind::Text)?;
        self.emit(Op::Function(Function::Replace, 4));
        self.store(&target);

        Ok(())
    }

    /// The same target once more.
    fn locate_again(
        &mut self,
        path: &Path,
        variable: Variable,
        target: &Target,
    ) -> Result<Target, Wrong> {
        match target {
            Target::Place(root, shape) => Ok(Target::Place(*root, *shape)),
            _ => self.locate(path, variable),
        }
    }
}

/// The type of a target that has a single value.
pub fn plain(position: Position, target: &Target) -> Result<Kind, Wrong> {
    match target {
        Target::Place(_, Shape::Plain(kind)) | Target::Reference(Shape::Plain(kind)) => Ok(*kind),
        Target::Array(_) => wrong(position, "Subscript missing"),
        _ => wrong(position, "A Type has no single value"),
    }
}

/// Makes sure that a character for the type at the end of a name fits to the variable.
fn check_suffix(path: &Path, target: &Target) -> Result<(), Wrong> {
    let Some(suffix) = path.parts.last().and_then(|part| part.name.suffix) else {
        return Ok(());
    };
    let shape = match target {
        Target::Place(_, shape) | Target::Reference(shape) => *shape,
        Target::Array(variable) => variable.shape,
    };

    if shape == Shape::Plain(suffix) {
        Ok(())
    } else {
        wrong(path.position, "The variable has another type")
    }
}

/// The value of the words `True` and `False`.
pub fn flag(name: &Word) -> Option<Value> {
    match (&*name.key, name.suffix) {
        ("true", None) => Some(Value::flag(true)),
        ("false", None) => Some(Value::flag(false)),
        _ => None,
    }
}

/// A number of dimensions for an operation.
pub fn dimensions(count: usize) -> u8 {
    u8::try_from(count).expect("there are at most MAX_DIMENSIONS")
}
