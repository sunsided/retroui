//! Single lines that somebody types while the program is paused.

use std::rc::Rc;

use super::{Machine, Outside, Pause};
use crate::{Fault, Snippet};

/// How much such a line may do. There is no pause in it.
const LINE_BUDGET: i64 = 200_000;

impl Machine {
    /// Index of the procedure that is running, if there is one. See
    /// [`Debugger::compile`](crate::Debugger::compile).
    #[must_use]
    pub fn procedure(&self) -> Option<u32> {
        let frame = self.frames.last()?;

        u32::try_from(frame.procedure).ok()
    }

    /// Carries out a line in the current procedure. Afterwards the program is where it was before,
    /// but its variables and objects may be different. Dialogs are not possible.
    ///
    /// # Errors
    /// - Any error that the line causes.
    /// - [`Fault::ILLEGAL_CALL`] if it takes too long, wants to show a dialog or to end the program, or
    ///   if no procedure is running.
    pub fn execute(&mut self, line: &Snippet, outside: &mut dyn Outside) -> Result<(), Fault> {
        let Some(paused) = self.frames.last().copied() else {
            return Err(Fault::ILLEGAL_CALL);
        };
        let depth = self.frames.len();
        let (next, fault, yielding) = (self.next, self.fault, self.yielding);
        let (stopped, trace) = (self.stopped.take(), std::mem::take(&mut self.trace));
        let (values, references) = (self.values.len(), self.references.len());
        let (cells, dialogs) = (self.memory.cells.len(), self.forms.dialogs());
        let added = line.cells.iter().map(|kind| kind.initial());
        self.memory.cells.extend(added);

        let image = Rc::make_mut(&mut self.image);
        let (code, constants) = (image.code.len(), image.constants.len());
        image.code.extend_from_slice(&line.code);
        image.constants.extend_from_slice(&line.constants);

        // Errors must not reach the paused procedure.
        self.frames[depth - 1] = paused.alone();
        self.next = code;
        self.budget = LINE_BUDGET;
        let result = self.run_line(code + line.code.len(), depth, outside);
        self.line.flush(outside);

        while self.frames.len() > depth {
            self.leave();
        }
        self.frames[depth - 1] = paused;
        self.values.truncate(values);
        self.references.truncate(references);
        self.memory.cells.truncate(cells);
        self.forms.set_dialogs(dialogs);
        (self.next, self.fault, self.yielding) = (next, fault, yielding);
        (self.stopped, self.trace) = (stopped, trace);
        let image = Rc::make_mut(&mut self.image);
        image.code.truncate(code);
        image.constants.truncate(constants);

        result
    }

    /// Works up to the operation `end` of the procedure at this depth.
    fn run_line(
        &mut self,
        end: usize,
        depth: usize,
        outside: &mut dyn Outside,
    ) -> Result<(), Fault> {
        while self.next != end || self.frames.len() > depth {
            if self.budget <= 0 {
                return Err(Fault::ILLEGAL_CALL);
            }

            match self.step(outside) {
                Ok(None | Some(Pause::DoEvents)) => {}
                Ok(Some(_)) => return Err(Fault::ILLEGAL_CALL),
                Err(fault) => self.handle(fault),
            }
            match &self.stopped {
                None => {}
                Some(Pause::Failed(fault, _)) => return Err(*fault),
                Some(_) => return Err(Fault::ILLEGAL_CALL),
            }
        }

        Ok(())
    }
}
