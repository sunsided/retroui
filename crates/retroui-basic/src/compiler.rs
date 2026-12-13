//! Turns [`syntax`] into an [`Image`].
//!
//! ```mermaid
//! flowchart LR
//!     source --> lexer --> parser --> units["syntax of all units"]
//!     units --> declare["declare: types, constants, variables, procedures"]
//!     declare --> bodies["statements and expressions of each procedure"]
//!     bodies --> Image
//! ```

mod builtin;
mod call;
mod debug;
mod declare;
mod drawing;
mod expression;
mod file;
mod object;
mod scope;
mod statement;
mod variable;

pub use debug::{Debugger, Snippet, compile_for_debugger};

use std::collections::BTreeMap;

use crate::{
    Kind, Problem, Value,
    image::{Image, Op, Procedure},
    object::Object,
    parser,
    problem::{Position, Wrong, wrong},
    syntax,
};

use scope::{Record, Scope, Shape, Signature, Symbol, UnitScope};

/// A form or module as source text.
#[derive(Clone, Copy, Debug)]
pub struct Source<'a> {
    /// Its text.
    pub text: &'a str,
    /// The number of its first line, usually 1. All other lines are counted from there.
    pub line: u32,
    /// The form, and then its controls. Empty for a module.
    pub items: &'a [Item],
}

/// A form or a control with its name.
#[derive(Clone, Debug)]
pub struct Item {
    /// The name.
    pub name: String,
    /// What it is at first.
    pub object: Object,
}

/// Compiles the units of a program.
///
/// # Errors
/// Describes the first problem.
pub fn compile(sources: &[Source<'_>]) -> Result<Image, Problem> {
    build(sources).map(|compiler| compiler.image)
}

/// Compiles the units of a program, and returns all that was found out about it.
fn build(sources: &[Source<'_>]) -> Result<Compiler, Problem> {
    let mut units = Vec::new();
    for (index, source) in sources.iter().enumerate() {
        units.push(parser::parse(source.text, source.line).map_err(in_unit(index))?);
    }

    let mut compiler = Compiler::new(sources);
    for (index, source) in sources.iter().enumerate() {
        compiler.unit = index;
        compiler
            .declare_items(source.items)
            .map_err(in_unit(index))?;
    }
    for (index, unit) in units.iter().enumerate() {
        compiler.enter(index, unit);
        compiler.declare_records(unit).map_err(in_unit(index))?;
    }
    for (index, unit) in units.iter().enumerate() {
        compiler.enter(index, unit);
        compiler.declare_unit(unit).map_err(in_unit(index))?;
    }
    for (index, unit) in units.iter().enumerate() {
        compiler.enter(index, unit);
        compiler.compile_unit(unit).map_err(in_unit(index))?;
    }

    Ok(compiler)
}

/// Adds the unit to what the rest of the compiler finds wrong.
fn in_unit(unit: usize) -> impl Fn(Wrong) -> Problem {
    move |(position, text)| Problem {
        unit,
        position,
        text,
    }
}

/// Keeps what is known of the program.
struct Compiler {
    /// What was compiled so far.
    image: Image,
    /// Names that all units know.
    shared: BTreeMap<String, Symbol>,
    /// Procedures that all units know, by name.
    shared_procedures: BTreeMap<String, u32>,
    /// The units of all forms, by the name of the form.
    forms: BTreeMap<String, usize>,
    /// The names of each unit.
    units: Vec<UnitScope>,
    /// All procedures, in the same order as in the image.
    signatures: Vec<Signature>,
    /// All types made of others.
    records: Vec<Record>,
    /// Index of the current unit.
    unit: usize,
    /// The current procedure.
    scope: Scope,
    /// The names of all procedures that are finished, in the same order.
    scopes: Vec<Scope>,
}

impl Compiler {
    /// Knows nothing yet.
    fn new(sources: &[Source<'_>]) -> Self {
        Self {
            image: Image::default(),
            shared: BTreeMap::new(),
            shared_procedures: BTreeMap::new(),
            forms: BTreeMap::new(),
            units: sources.iter().map(|_| UnitScope::default()).collect(),
            signatures: Vec::new(),
            records: Vec::new(),
            unit: 0,
            scope: Scope::default(),
            scopes: Vec::new(),
        }
    }

    /// Goes on with another unit.
    fn enter(&mut self, index: usize, unit: &syntax::Unit) {
        self.unit = index;
        self.scope = Scope::default();

        let scope = &mut self.units[index];
        scope.explicit = unit.explicit;
        scope.base = unit.base;
        scope.defaults.clone_from(&unit.defaults);
    }

    /// Compiles all procedures of a unit, in the order in which they were declared.
    fn compile_unit(&mut self, unit: &syntax::Unit) -> Result<(), Wrong> {
        for procedure in &unit.procedures {
            self.compile_procedure(procedure)?;
        }

        Ok(())
    }

    /// Compiles a procedure.
    fn compile_procedure(&mut self, procedure: &syntax::Procedure) -> Result<(), Wrong> {
        let start = self.here();
        self.scope = Scope::default();
        let signature = self.signatures[self.image.procedures.len()].clone();
        self.declare_parameters(procedure, &signature)?;
        self.scope.is_function = procedure.is_function;

        self.emit(Op::Line(procedure.position.line));
        self.block(&procedure.body)?;

        for jump in std::mem::take(&mut self.scope.exits) {
            self.land(jump);
        }
        self.emit(Op::Line(procedure.end.line));
        self.emit(Op::Return);
        self.connect_labels()?;

        let scope = std::mem::take(&mut self.scope);
        self.image.procedures.push(Procedure {
            name: procedure.name.key.clone(),
            unit: small(self.unit),
            start,
            parameters: signature.passings(),
            cells: scope.cells.clone(),
            arrays: scope.arrays.clone(),
            result: scope.result,
        });
        self.remember(scope);

        Ok(())
    }

    /// Adds an operation. Returns its index.
    fn emit(&mut self, op: Op) -> usize {
        self.image.code.push(op);

        self.image.code.len() - 1
    }

    /// The index of the next operation.
    fn here(&self) -> u32 {
        small(self.image.code.len())
    }

    /// Lets a jump, which was added before, lead to the next operation.
    fn land(&mut self, jump: usize) {
        let here = self.here();
        self.aim(jump, here);
    }

    /// Lets a jump lead to an operation.
    fn aim(&mut self, jump: usize, goal: u32) {
        if let Op::Jump(target)
        | Op::JumpIf(target)
        | Op::JumpUnless(target)
        | Op::GoSub(target)
        | Op::OnError(crate::image::Handling::At(target))
        | Op::Resume(crate::image::Handling::At(target)) = &mut self.image.code[jump]
        {
            *target = goal;
        }
    }

    /// Lets all jumps to labels lead there.
    fn connect_labels(&mut self) -> Result<(), Wrong> {
        for (jump, name, position) in std::mem::take(&mut self.scope.jumps) {
            let Some(goal) = self.scope.labels.get(&name).copied() else {
                return wrong(position, format!("Label not defined: {name}"));
            };
            self.aim(jump, goal);
        }

        Ok(())
    }

    /// The type of a name without any other sign of it.
    fn default_kind(&self, key: &str) -> Kind {
        let first = key.chars().next().unwrap_or_default();
        let defaults = self.units[self.unit].defaults.iter().rev();

        defaults
            .clone()
            .find(|(from, to, _)| (*from..=*to).contains(&first))
            .map_or(Kind::Single, |(.., kind)| *kind)
    }

    /// Looks for a name that is no procedure.
    fn symbol(&self, key: &str) -> Option<&Symbol> {
        let unit = &self.units[self.unit];
        let own = self.scope.names.get(key).or_else(|| unit.names.get(key));

        own.or_else(|| self.shared.get(key))
    }

    /// Looks for a procedure.
    fn procedure(&self, key: &str) -> Option<u32> {
        let own = self.units[self.unit].procedures.get(key);

        own.or_else(|| self.shared_procedures.get(key)).copied()
    }

    /// The types of the values that something consists of.
    fn kinds(&self, shape: Shape) -> Vec<Kind> {
        match shape {
            Shape::Plain(kind) => vec![kind],
            Shape::Record(index) => self.records[index].kinds.clone(),
        }
    }

    /// Adds an operation that pushes a fixed value.
    fn constant(&mut self, value: Value) {
        let constants = &mut self.image.constants;
        let index = constants
            .iter()
            .position(|other| *other == value)
            .unwrap_or_else(|| {
                constants.push(value);
                constants.len() - 1
            });

        self.emit(Op::Constant(small(index)));
    }

    /// Adds a change of the type of the last value, if that is necessary. A fixed value is changed
    /// at once.
    fn convert(&mut self, position: Position, from: Kind, to: Kind) -> Result<(), Wrong> {
        if from == to {
            return Ok(());
        }
        if from.is_number() != to.is_number() {
            return wrong(position, "Type mismatch");
        }

        let Some(Op::Constant(index)) = self.image.code.last().copied() else {
            self.emit(Op::Convert(to));
            return Ok(());
        };
        let value = self.image.constants[index as usize].clone();
        match value.convert(to) {
            Ok(value) => {
                self.image.code.pop();
                self.constant(value);
                Ok(())
            }
            Err(fault) => wrong(position, fault.message()),
        }
    }
}

/// An index for the image.
///
/// # Panics
/// If a program is larger than any memory of a module.
fn small(index: usize) -> u32 {
    u32::try_from(index).expect("programs are small")
}
