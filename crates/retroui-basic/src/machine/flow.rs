//! Jumps, calls and errors.

use super::{Machine, NotStarted, Pause, Place, memory::Reference};
use crate::{
    Fault, Value,
    image::{Handling, Op, Passing, Procedure},
    object::Event,
};

/// How many procedures can call each other.
const MAX_FRAMES: usize = 1000;
/// How many `GoSub` can wait for their `Return`.
const MAX_RETURNS: usize = 10_000;

/// A running procedure.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// Index of the procedure.
    pub procedure: usize,
    /// Where its variables begin.
    pub cells: usize,
    /// Where its arrays begin.
    pub arrays: usize,
    /// Where the references begin that are its parameters.
    pub references: usize,
    /// How many variables there were before.
    floor: usize,
    /// How many values there were before.
    values: usize,
    /// How many returns of `GoSub` there were before.
    returns: usize,
    /// Where its caller goes on.
    caller: usize,
    /// Whether it was started from outside. Errors do not reach what it has interrupted.
    is_event: bool,
    /// The object and the event it runs for, if so.
    pub event: Option<(u32, Event)>,
    /// Index of the operation with which the current statement begins.
    statement: usize,
    /// The line of that statement.
    line: u32,
    /// What to do after an error.
    handling: Handling,
    /// The statement with the error that is being handled.
    failed: Option<usize>,
}

impl Frame {
    /// The same, but it handles no errors, and neither do its callers.
    pub const fn alone(self) -> Self {
        Self {
            is_event: true,
            handling: Handling::None,
            ..self
        }
    }
}

impl Machine {
    /// The procedure that is running.
    ///
    /// # Panics
    /// If there is none. Operations only run inside of procedures.
    pub(super) fn frame(&self) -> &Frame {
        self.frames.last().expect("a procedure is running")
    }

    /// The same for changing it.
    fn frame_mut(&mut self) -> &mut Frame {
        self.frames.last_mut().expect("a procedure is running")
    }

    /// Where a procedure is in the source text.
    pub(super) fn place(&self, frame: &Frame) -> Place {
        Place {
            unit: self.image.procedures[frame.procedure].unit,
            line: frame.line,
        }
    }

    /// Where the current statement is in the source text.
    pub(super) fn current_place(&self) -> Place {
        self.place(self.frame())
    }

    /// Remembers the statement that begins. Returns why to pause in front of it, if so.
    #[inline(never)]
    pub(super) fn begin_statement(&mut self, line: u32) -> Option<Pause> {
        let statement = self.next - 1;
        let depth = self.frames.len();
        let frame = self.frame_mut();
        frame.statement = statement;
        frame.line = line;

        if !self.trace.is_active() {
            return None;
        }
        let place = self.current_place();

        self.trace
            .stops_at(place, depth)
            .then_some(Pause::Break(place))
    }

    /// Takes a value and goes on somewhere else if it is `wanted`.
    #[inline(never)]
    pub(super) fn jump_if(&mut self, goal: u32, wanted: bool) -> Result<(), Fault> {
        if self.pop().is_true()? == wanted {
            self.next = goal as usize;
        }

        Ok(())
    }

    /// Carries out any other operation that changes what comes next.
    #[inline(never)]
    pub(super) fn flow(&mut self, op: Op) -> Result<(), Fault> {
        match op {
            Op::Within => self.check_counter()?,
            Op::Branch { count, is_sub } => self.branch(count, is_sub)?,
            Op::Call(procedure) => self.call(procedure as usize)?,
            Op::Return => self.leave_with_result(),
            Op::GoSub(goal) => {
                self.go_sub(self.next)?;
                self.next = goal as usize;
            }
            Op::ReturnSub => self.return_sub()?,
            Op::OnError(handling) => self.frame_mut().handling = handling,
            Op::Resume(handling) => self.resume(handling)?,
            Op::Raise => return Err(self.raise()?),
            _ => unreachable!("there are no other operations"),
        }

        Ok(())
    }

    /// Takes a counter, its last value and the step. Pushes whether the last one is not passed yet.
    #[inline(never)]
    fn check_counter(&mut self) -> Result<(), Fault> {
        let (step, limit, counter) = (self.pop(), self.pop(), self.pop());
        let (limit, counter) = (limit.to_double()?, counter.to_double()?);

        let is_within = if step.to_double()? < 0.0 {
            counter >= limit
        } else {
            counter <= limit
        };
        self.values.push(Value::flag(is_within));

        Ok(())
    }

    /// Goes back behind the last `GoSub` of this procedure.
    #[inline(never)]
    fn return_sub(&mut self) -> Result<(), Fault> {
        if self.returns.len() <= self.frame().returns {
            return Err(Fault::RETURN_WITHOUT_GOSUB);
        }
        self.next = self.returns.pop().ok_or(Fault::RETURN_WITHOUT_GOSUB)?;

        Ok(())
    }

    /// The error with the number that was the last value.
    #[inline(never)]
    fn raise(&mut self) -> Result<Fault, Fault> {
        let number = i16::try_from(self.pop_long()?).map_err(|_| Fault::OVERFLOW)?;

        if number > 0 {
            Ok(Fault(number))
        } else {
            Err(Fault::ILLEGAL_CALL)
        }
    }

    /// Goes on with one of the next `count` jumps, or behind them.
    #[inline(never)]
    fn branch(&mut self, count: u32, is_sub: bool) -> Result<(), Fault> {
        let index = self.pop_long()?;
        let behind = self.next + count as usize;

        match u32::try_from(index) {
            Err(_) => Err(Fault::ILLEGAL_CALL),
            Ok(index) if (1..=count).contains(&index) => {
                if is_sub {
                    self.go_sub(behind)?;
                }
                self.next += index as usize - 1;
                Ok(())
            }
            Ok(_) => {
                self.next = behind;
                Ok(())
            }
        }
    }

    /// Remembers where the next `Return` leads to.
    #[inline(never)]
    fn go_sub(&mut self, next: usize) -> Result<(), Fault> {
        if self.returns.len() >= MAX_RETURNS {
            return Err(Fault::STACK);
        }
        self.returns.push(next);

        Ok(())
    }

    /// Calls a procedure. Its arguments are the last values and references.
    #[inline(never)]
    fn call(&mut self, index: usize) -> Result<(), Fault> {
        let image = self.image.clone();
        let procedure = &image.procedures[index];
        let copies = procedure
            .parameters
            .iter()
            .filter(|passing| matches!(passing, Passing::Value(_)))
            .count();
        let references = procedure.parameters.len() - copies;

        let arguments = self.take(copies);
        let frame = Frame {
            references: self.references.len() - references,
            floor: self.memory.cells.len(),
            is_event: false,
            ..self.new_frame(index)
        };

        self.enter(frame, procedure, arguments)
    }

    /// Starts a procedure from outside. Arguments that are references get a place of their own.
    pub(super) fn enter_event(
        &mut self,
        index: usize,
        procedure: &Procedure,
        arguments: Vec<Value>,
        event: Option<(u32, Event)>,
    ) -> Result<(), NotStarted> {
        let floor = self.memory.cells.len();
        let frame = Frame {
            floor,
            is_event: true,
            event,
            ..self.new_frame(index)
        };

        let mut copies = Vec::new();
        for (passing, argument) in procedure.parameters.iter().zip(arguments) {
            if matches!(passing, Passing::Value(_)) {
                copies.push(argument);
            } else {
                let place = Reference::Cell(self.memory.cells.len());
                self.references.push(place);
                self.memory.cells.push(argument);
            }
        }

        self.enter(frame, procedure, copies).map_err(|_| {
            self.memory.cells.truncate(floor);
            self.references.truncate(frame.references);
            NotStarted::Busy
        })
    }

    /// A procedure that begins now and has no arguments.
    fn new_frame(&self, procedure: usize) -> Frame {
        Frame {
            procedure,
            cells: 0,
            arrays: self.memory.arrays.len(),
            references: self.references.len(),
            floor: 0,
            values: self.values.len(),
            returns: self.returns.len(),
            caller: self.next,
            is_event: false,
            event: None,
            statement: 0,
            line: 0,
            handling: Handling::None,
            failed: None,
        }
    }

    /// Makes room for the variables of a procedure and goes on there.
    #[inline(never)]
    fn enter(
        &mut self,
        frame: Frame,
        procedure: &Procedure,
        copies: Vec<Value>,
    ) -> Result<(), Fault> {
        if self.frames.len() >= MAX_FRAMES {
            return Err(Fault::STACK);
        }

        let cells = self.memory.cells.len();
        let arrays = self.memory.arrays.len();
        match self.memory.enter(&procedure.cells, &procedure.arrays) {
            Ok(count) => self.charge(count / 4),
            Err(fault) => {
                self.memory.arrays.truncate(arrays);
                return Err(fault);
            }
        }
        for (cell, copy) in self.memory.cells[cells..].iter_mut().zip(copies) {
            *cell = copy;
        }

        self.frames.push(Frame { cells, ..frame });
        self.next = procedure.start as usize;

        Ok(())
    }

    /// Goes back to the caller with the result, if there is one.
    #[inline(never)]
    fn leave_with_result(&mut self) {
        let frame = *self.frame();
        let result = self.image.procedures[frame.procedure].result;
        let result = result.map(|index| self.memory.cells[frame.cells + index as usize].clone());
        if let Some((form, Event::Unload)) = frame.event {
            let image = self.image.clone();
            self.finish_unload(form, &image.procedures[frame.procedure], frame.floor);
        }
        self.leave();

        if !frame.is_event {
            self.values.extend(result);
        }
    }

    /// Forgets the current procedure and goes back to its caller.
    pub(super) fn leave(&mut self) {
        let Some(frame) = self.frames.pop() else {
            return;
        };

        self.memory.cells.truncate(frame.floor);
        self.memory.arrays.truncate(frame.arrays);
        self.references.truncate(frame.references);
        self.values.truncate(frame.values);
        self.returns.truncate(frame.returns);
        self.next = frame.caller;
    }

    /// Goes on after an error was handled.
    #[inline(never)]
    fn resume(&mut self, handling: Handling) -> Result<(), Fault> {
        let failed = self.frame_mut().failed.take().ok_or(Fault::RESUME)?;
        self.fault = Fault(0);
        self.next = match handling {
            Handling::None => failed,
            Handling::Next => self.next_statement(failed),
            Handling::At(goal) => goal as usize,
        };

        Ok(())
    }

    /// The operation with which the statement behind another one begins. Each procedure ends with
    /// such an operation.
    fn next_statement(&self, statement: usize) -> usize {
        let code = &self.image.code[statement + 1..];
        let distance = code.iter().position(|op| matches!(op, Op::Line(_)));

        statement + 1 + distance.unwrap_or(0)
    }

    /// Lets the program handle an error: in the current procedure, or else in the innermost caller
    /// that does. If there is none, the program stops, and everything stays as it is.
    #[inline(never)]
    pub(super) fn handle(&mut self, fault: Fault) {
        self.fault = fault;

        let Some(depth) = self.handler() else {
            self.stopped = Some(Pause::Failed(fault, self.current_place()));
            return;
        };
        while self.frames.len() > depth {
            self.leave();
        }

        let frame = *self.frame();
        let parameters = &self.image.procedures[frame.procedure].parameters;
        let is_reference = |passing: &&Passing| !matches!(passing, Passing::Value(_));
        let references = parameters.iter().filter(is_reference).count();
        self.values.truncate(frame.values);
        self.references.truncate(frame.references + references);

        if let Handling::At(goal) = frame.handling {
            self.frame_mut().failed = Some(frame.statement);
            self.next = goal as usize;
        } else {
            self.next = self.next_statement(frame.statement);
        }
    }

    /// How many procedures are left when the innermost one that handles errors is the current one.
    fn handler(&self) -> Option<usize> {
        for (index, frame) in self.frames.iter().enumerate().rev() {
            // A handler does not handle its own errors.
            if frame.failed.is_none() && frame.handling != Handling::None {
                return Some(index + 1);
            }
            if frame.is_event {
                return None;
            }
        }

        None
    }
}
