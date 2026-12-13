//! Statements.

use super::{
    Compiler,
    scope::{Shape, Sizing, Symbol, Variable},
    small,
    variable::{Target, dimensions},
};
use crate::{
    Binary, Kind, Value,
    image::{Function, Handling, Op, Root},
    problem::{Position, Wrong, wrong},
    syntax::{
        Action, Block, Condition, Declaration, Exit, Expression, Handler, Label, Path, PrintItem,
        Statement, Term, Test,
    },
};

impl Compiler {
    /// Adds statements.
    pub fn block(&mut self, block: &Block) -> Result<(), Wrong> {
        block
            .iter()
            .try_for_each(|statement| self.statement(statement))
    }

    /// Adds a statement. Those that only declare something leave no operations.
    fn statement(&mut self, statement: &Statement) -> Result<(), Wrong> {
        let Statement { position, action } = statement;

        match action {
            Action::Label(name) => return self.label(*position, name),
            Action::Dim {
                is_global,
                variables,
            } => {
                if *is_global {
                    return wrong(*position, "Global is only possible outside of procedures");
                }
                return self.declare_locals(variables, false);
            }
            Action::Static(variables) => return self.declare_locals(variables, true),
            Action::Const { constants, .. } => return self.declare_local_constants(constants),
            _ => {}
        }

        self.emit(Op::Line(position.line));
        self.action(*position, action)
    }

    /// Adds what a statement does.
    fn action(&mut self, position: Position, action: &Action) -> Result<(), Wrong> {
        match action {
            Action::Assign(target, value) => self.assign(target, value),
            Action::Call(path) => self.call_statement(path),
            Action::If {
                branches,
                otherwise,
            } => self.condition(branches, otherwise),
            Action::Select {
                subject,
                cases,
                otherwise,
            } => self.select(subject, cases, otherwise),
            Action::For { .. } => self.counter(action),
            Action::Loop { .. } => self.repeat(action),
            Action::ReDim { preserve, arrays } => arrays
                .iter()
                .try_for_each(|array| self.resize(array, *preserve)),
            Action::Erase(arrays) => arrays.iter().try_for_each(|array| self.erase(array)),
            Action::Print(items) => self.print(items),
            Action::Raise(number) => {
                self.expression_as(number, Kind::Integer)?;
                self.emit(Op::Raise);
                Ok(())
            }
            Action::Randomize(seed) => self.randomize(seed.as_ref()),
            _ => self.jump(position, action),
        }
    }

    /// Adds a statement that goes on somewhere else.
    fn jump(&mut self, position: Position, action: &Action) -> Result<(), Wrong> {
        match action {
            Action::GoTo(label) => self.jump_to(Op::Jump(0), label),
            Action::GoSub(label) => self.jump_to(Op::GoSub(0), label),
            Action::OnError(handler) => self.handler(handler, Op::OnError),
            Action::Resume(handler) => self.handler(handler, Op::Resume),
            Action::Branch {
                index,
                is_sub,
                labels,
            } => {
                self.expression_as(index, Kind::Long)?;
                self.emit(Op::Branch {
                    count: small(labels.len()),
                    is_sub: *is_sub,
                });
                for label in labels {
                    self.jump_to(Op::Jump(0), label);
                }
            }
            Action::Exit(exit) => return self.exit(position, *exit),
            Action::Return => {
                self.emit(Op::ReturnSub);
            }
            Action::Stop => {
                self.emit(Op::Stop);
            }
            _ => {
                self.emit(Op::End);
            }
        }

        Ok(())
    }

    /// Remembers the place of a label.
    fn label(&mut self, position: Position, name: &str) -> Result<(), Wrong> {
        let here = self.here();

        match self.scope.labels.insert(name.into(), here) {
            None => Ok(()),
            Some(_) => wrong(position, format!("Duplicate label: {name}")),
        }
    }

    /// Adds a jump to a label, whose place may not be known yet.
    fn jump_to(&mut self, jump: Op, label: &Label) {
        let jump = self.emit(jump);

        self.scope
            .jumps
            .push((jump, label.name.clone(), label.position));
    }

    /// Adds an operation that tells where to go on after an error.
    fn handler(&mut self, handler: &Handler, op: fn(Handling) -> Op) {
        match handler {
            Handler::Same => {
                self.emit(op(Handling::None));
            }
            Handler::Next => {
                self.emit(op(Handling::Next));
            }
            Handler::At(label) => self.jump_to(op(Handling::At(0)), label),
        }
    }

    /// Adds `Exit`.
    fn exit(&mut self, position: Position, exit: Exit) -> Result<(), Wrong> {
        let is_possible = match exit {
            Exit::Sub => !self.scope.is_function,
            Exit::Function => self.scope.is_function,
            Exit::For | Exit::Do => self.scope.loops.iter().any(|(kind, _)| *kind == exit),
        };
        if !is_possible {
            return wrong(position, "There is nothing to exit");
        }

        let jump = self.emit(Op::Jump(0));
        let mut loops = self.scope.loops.iter_mut().rev();
        match loops.find(|(kind, _)| *kind == exit) {
            Some((_, jumps)) => jumps.push(jump),
            None => self.scope.exits.push(jump),
        }

        Ok(())
    }

    /// Adds `If`.
    fn condition(
        &mut self,
        branches: &[(Expression, Block)],
        otherwise: &Block,
    ) -> Result<(), Wrong> {
        let mut ends = Vec::new();

        for (index, (condition, block)) in branches.iter().enumerate() {
            if index > 0 {
                self.emit(Op::Line(condition.position.line));
            }
            self.number(condition)?;
            let skip = self.emit(Op::JumpUnless(0));
            self.block(block)?;
            ends.push(self.emit(Op::Jump(0)));
            self.land(skip);
        }
        self.block(otherwise)?;

        for end in ends {
            self.land(end);
        }

        Ok(())
    }

    /// Adds `Select Case`.
    fn select(
        &mut self,
        subject: &Expression,
        cases: &[(Vec<Test>, Block)],
        otherwise: &Block,
    ) -> Result<(), Wrong> {
        let kind = self.expression(subject)?;
        let subject = self.cell(kind);
        self.emit(Op::Store(subject));

        let mut ends = Vec::new();
        for (tests, block) in cases {
            let mut hits = Vec::new();
            for test in tests {
                self.test(subject, kind, test)?;
                hits.push(self.emit(Op::JumpIf(0)));
            }
            let skip = self.emit(Op::Jump(0));
            for hit in hits {
                self.land(hit);
            }
            self.block(block)?;
            ends.push(self.emit(Op::Jump(0)));
            self.land(skip);
        }
        self.block(otherwise)?;

        for end in ends {
            self.land(end);
        }

        Ok(())
    }

    /// Pushes whether a test of `Case` fits.
    fn test(&mut self, subject: Root, kind: Kind, test: &Test) -> Result<(), Wrong> {
        match test {
            Test::Compare(operator, value) => self.compare(subject, kind, *operator, value),
            Test::Range(first, last) => {
                self.compare(subject, kind, Binary::GreaterOrEqual, first)?;
                self.compare(subject, kind, Binary::LessOrEqual, last)?;
                self.emit(Op::Binary(Binary::And));
                Ok(())
            }
        }
    }

    /// Pushes the result of a comparison with the subject of `Select Case`.
    fn compare(
        &mut self,
        subject: Root,
        kind: Kind,
        operator: Binary,
        value: &Expression,
    ) -> Result<(), Wrong> {
        self.emit(Op::Load(subject));
        let other = self.expression(value)?;
        if kind.is_number() != other.is_number() {
            return wrong(value.position, "Type mismatch");
        }
        self.emit(Op::Binary(operator));

        Ok(())
    }

    /// Adds `For`.
    fn counter(&mut self, action: &Action) -> Result<(), Wrong> {
        let Action::For {
            variable,
            from,
            to,
            step,
            body,
            end,
        } = action
        else {
            return Ok(());
        };

        let (root, kind) = self.counting_variable(variable)?;
        let (limit, stride) = (self.cell(kind), self.cell(kind));
        self.expression_as(from, kind)?;
        self.expression_as(to, kind)?;
        self.emit(Op::Store(limit));
        if let Some(step) = step {
            self.expression_as(step, kind)?;
        } else {
            self.constant(Value::Integer(1));
            self.convert(*end, Kind::Integer, kind)?;
        }
        self.emit(Op::Store(stride));
        self.emit(Op::Store(root));

        let enter = self.emit(Op::Jump(0));
        let top = self.here();
        self.scope.loops.push((Exit::For, Vec::new()));
        self.block(body)?;

        self.emit(Op::Line(end.line));
        self.emit(Op::Load(root));
        self.emit(Op::Load(stride));
        self.emit(Op::Binary(Binary::Add));
        self.emit(Op::Store(root));
        self.land(enter);
        for part in [root, limit, stride] {
            self.emit(Op::Load(part));
        }
        self.emit(Op::Within);
        self.emit(Op::JumpIf(top));
        self.leave_loop();

        Ok(())
    }

    /// The variable of `For`, which has to be a single number.
    fn counting_variable(&mut self, path: &Path) -> Result<(Root, Kind), Wrong> {
        let variable = self.variable_or_new(path)?;

        match self.locate(path, variable)? {
            Target::Place(root, Shape::Plain(kind)) if kind.is_number() => Ok((root, kind)),
            _ => wrong(path.position, "For needs a number variable"),
        }
    }

    /// Lets everything that leaves the innermost loop lead here.
    fn leave_loop(&mut self) {
        if let Some((_, jumps)) = self.scope.loops.pop() {
            for jump in jumps {
                self.land(jump);
            }
        }
    }

    /// Adds `Do` or `While`.
    fn repeat(&mut self, action: &Action) -> Result<(), Wrong> {
        let Action::Loop {
            before,
            body,
            after,
            is_do,
            end,
        } = action
        else {
            return Ok(());
        };

        let top = self.here();
        let leave = match before {
            Some(condition) => Some(self.leave_unless(condition)?),
            None => None,
        };
        if *is_do {
            self.scope.loops.push((Exit::Do, Vec::new()));
        }
        self.block(body)?;

        self.emit(Op::Line(end.line));
        let skip = match after {
            Some(condition) => Some(self.leave_unless(condition)?),
            None => None,
        };
        self.emit(Op::Jump(top));
        for jump in leave.into_iter().chain(skip) {
            self.land(jump);
        }
        if *is_do {
            self.leave_loop();
        }

        Ok(())
    }

    /// Adds a jump that is taken when a loop does not go on.
    fn leave_unless(&mut self, condition: &Condition) -> Result<usize, Wrong> {
        self.number(&condition.expression)?;

        Ok(self.emit(if condition.until {
            Op::JumpIf(0)
        } else {
            Op::JumpUnless(0)
        }))
    }

    /// Adds `ReDim` for one array, which is declared by that if it is new.
    fn resize(&mut self, declaration: &Declaration, preserve: bool) -> Result<(), Wrong> {
        let Declaration {
            name,
            position,
            bounds,
            kind,
        } = declaration;
        let bounds = match bounds {
            Some(bounds) if (1..=super::declare::MAX_DIMENSIONS).contains(&bounds.len()) => bounds,
            _ => return wrong(*position, "Expected: size of the array"),
        };

        let variable = match self.symbol(&name.key) {
            Some(Symbol::Variable(variable)) => *variable,
            Some(Symbol::Constant(_)) => return wrong(*position, "Expected: array"),
            None => {
                let shape = self.shape(name, kind.as_ref())?;
                let variable = Variable {
                    root: self.array(shape, Vec::new(), false),
                    shape,
                    array: Some(Sizing::Dynamic),
                };
                let symbol = Symbol::Variable(variable);
                self.scope.names.insert(name.key.clone(), symbol);
                variable
            }
        };
        if !matches!(variable.array, Some(Sizing::Dynamic | Sizing::Unknown)) {
            return wrong(*position, "Only arrays without a size can be changed");
        }
        let is_typed = kind.is_some() || name.suffix.is_some();
        if is_typed && self.shape(name, kind.as_ref())? != variable.shape {
            return wrong(*position, "The array has another type");
        }

        for (first, last) in bounds {
            match first {
                Some(first) => self.expression_as(first, Kind::Long)?,
                None => self.constant(Value::Long(self.units[self.unit].base)),
            }
            self.expression_as(last, Kind::Long)?;
        }
        self.emit(Op::Dimension {
            array: variable.root,
            dimensions: dimensions(bounds.len()),
            preserve,
        });

        Ok(())
    }

    /// Adds `Erase` for one array.
    fn erase(&mut self, path: &Path) -> Result<(), Wrong> {
        let (root, _) = self.array_at(path)?;
        self.emit(Op::Erase(root));

        Ok(())
    }

    /// Adds `Randomize`. Without a number, the time is taken.
    fn randomize(&mut self, seed: Option<&Expression>) -> Result<(), Wrong> {
        if let Some(seed) = seed {
            self.expression_as(seed, Kind::Double)?;
        }
        let count = u8::from(seed.is_some());
        self.emit(Op::Function(Function::Randomize, count));
        self.emit(Op::Drop);

        Ok(())
    }

    /// Adds `Debug.Print`.
    fn print(&mut self, items: &[PrintItem]) -> Result<(), Wrong> {
        for item in items {
            match item {
                PrintItem::Nothing => {}
                PrintItem::Column => {
                    self.emit(Op::PrintColumn);
                }
                PrintItem::Value(value) => self.print_value(value)?,
            }
        }

        if matches!(items.last(), None | Some(PrintItem::Value(_))) {
            self.emit(Op::PrintEnd);
        }

        Ok(())
    }

    /// Adds a value for `Debug.Print`, or `Tab` and `Spc`, which only work there.
    fn print_value(&mut self, value: &Expression) -> Result<(), Wrong> {
        if let Term::Path(Path { parts, .. }) = &value.term
            && let [part] = &parts[..]
            && let Some([count]) = part.arguments.as_deref()
            && matches!(&*part.name.key, "tab" | "spc")
            && self.symbol(&part.name.key).is_none()
        {
            self.expression_as(count, Kind::Long)?;
            let is_column = part.name.key == "tab";
            self.emit(Op::PrintSpace { is_column });
            return Ok(());
        }

        self.expression(value)?;
        self.emit(Op::Print);

        Ok(())
    }
}
