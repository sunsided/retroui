//! Compiles single lines while a program is paused.

use super::{Compiler, Source, build, scope::Scope};
use crate::{
    Image, Kind, Problem, Value,
    image::Op,
    parser,
    problem::{Position, Wrong, wrong},
};

/// Everything the compiler has found out about a program, to understand more lines of it later.
pub struct Debugger {
    /// The compiler after its work. What it adds is removed again.
    compiler: Compiler,
}

/// A line for [`Machine::execute`](crate::Machine::execute).
#[derive(Debug)]
pub struct Snippet {
    /// What to add to the code of the program.
    pub(crate) code: Vec<Op>,
    /// What to add to its fixed values.
    pub(crate) constants: Vec<Value>,
    /// What to add to the variables of the procedure, for arguments that are no variables.
    pub(crate) cells: Vec<Kind>,
}

/// Compiles the units of a program, and keeps what a debugger needs.
///
/// # Errors
/// Describes the first problem.
pub fn compile_for_debugger(sources: &[Source<'_>]) -> Result<(Image, Debugger), Problem> {
    let compiler = build(sources)?;

    Ok((compiler.image.clone(), Debugger { compiler }))
}

impl Debugger {
    /// Compiles a line that uses the names of a procedure.
    ///
    /// # Errors
    /// Describes what is wrong with it.
    pub fn compile(&mut self, line: &str, procedure: u32) -> Result<Snippet, String> {
        let compiler = &mut self.compiler;
        let (code, constants) = (compiler.image.code.len(), compiler.image.constants.len());

        let result = compiler.compile_line(line, procedure as usize);
        let snippet = Snippet {
            code: compiler.image.code.split_off(code),
            constants: compiler.image.constants.split_off(constants),
            cells: Vec::new(),
        };

        match result {
            Ok(cells) => Ok(Snippet { cells, ..snippet }),
            Err((_, text)) => Err(text),
        }
    }
}

impl Compiler {
    /// Adds the operations of a line at the end. Returns the variables that it needs in addition.
    fn compile_line(&mut self, line: &str, procedure: usize) -> Result<Vec<Kind>, Wrong> {
        let here = Position { line: 1, column: 1 };
        let impossible = || wrong(here, "This is not possible here");
        let (Some(scope), Some(known)) = (
            self.scopes.get(procedure),
            self.image.procedures.get(procedure),
        ) else {
            return impossible();
        };
        let (unit, start) = (known.unit as usize, self.image.code.len());
        let (cells, arrays) = (known.cells.len(), known.arrays.len());
        let shared = (self.image.cells.len(), self.image.arrays.len());
        let mut scope = scope.clone();
        scope.labels.clear();

        let parsed = parser::parse(&format!("Sub Line ()\n{line}\nEnd Sub"), 0)?;
        let [procedure] = &parsed.procedures[..] else {
            return impossible();
        };

        self.unit = unit;
        self.scope = scope;
        let was_explicit = std::mem::replace(&mut self.units[unit].explicit, true);
        let result = self.block(&procedure.body);
        self.units[unit].explicit = was_explicit;
        let mut scope = std::mem::take(&mut self.scope);
        let has_grown = (self.image.cells.len(), self.image.arrays.len()) != shared;
        self.image.cells.truncate(shared.0);
        self.image.arrays.truncate(shared.1);
        result?;

        let is_same = scope.arrays.len() == arrays && !has_grown;
        let mut code = self.image.code[start..].iter();
        if is_same && scope.jumps.is_empty() && scope.exits.is_empty() && !code.any(leaves) {
            Ok(scope.cells.split_off(cells))
        } else {
            impossible()
        }
    }

    /// Keeps the names of a procedure for the debugger.
    pub(super) fn remember(&mut self, scope: Scope) {
        self.scopes.push(scope);
    }
}

/// Whether an operation changes how the paused procedure goes on.
const fn leaves(op: &Op) -> bool {
    matches!(
        op,
        Op::GoSub(_)
            | Op::ReturnSub
            | Op::Branch { .. }
            | Op::OnError(_)
            | Op::Resume(_)
            | Op::Return
    )
}
