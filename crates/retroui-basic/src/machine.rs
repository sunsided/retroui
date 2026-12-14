//! Runs an [`Image`].
//!
//! The machine keeps everything that a program is doing in its own stacks, never in those of Rust.
//! That is why it can stop after any operation and go on later:
//!
//! ```mermaid
//! stateDiagram-v2
//!     [*] --> Idle
//!     Idle --> Running: start
//!     Running --> Idle: the procedure is done
//!     Running --> Paused: Budget, Break, DoEvents
//!     Paused --> Running: run
//!     Running --> Asking: MsgBox, InputBox
//!     Asking --> Running: answer
//!     Running --> Failed: an error nobody handles
//!     Running --> Ended: End
//! ```

mod draw;
mod elements;
mod execute;
mod file;
mod flow;
mod forms;
mod function;
mod memory;
mod object;
mod print;
mod random;
mod trace;

use std::{
    collections::{BTreeSet, VecDeque},
    rc::Rc,
};

use crate::{
    Binary, Fault, Kind, Unary, Value,
    image::{Function, Image, Op, Passing, SELECTED},
    object::{Event, Object},
};

use elements::Elements;
use file::Files;
use flow::Frame;
use forms::Forms;
use memory::{Memory, Reference};
use print::Line;
use random::Random;
use trace::Trace;

pub(crate) use object::BEHIND;
pub use trace::{Place, Step};

/// What a call of a function costs in addition. Those that turn numbers into texts take long.
const FUNCTION_COST: usize = 10;

/// What a machine needs from its surroundings.
pub trait Outside {
    /// Shows what `Debug.Print` prints: whole lines that end with a line break, or parts of one if the
    /// program pauses.
    fn print(&mut self, text: &str);

    /// Date and time where the user is.
    fn time(&mut self) -> Moment;

    /// The width of a text on forms in pixels. Without a window nobody knows it: the program then pauses
    /// with [`Pause::Budget`] and tries again later.
    fn text_width(&mut self, text: &str) -> Option<f32> {
        Some(text.chars().map(|_| 8.0).sum())
    }

    /// The contents of a file of the program, or `None` if there is none with this name, which is in
    /// lower case.
    ///
    /// # Errors
    /// The error for the program, if files cannot be used or the name is not allowed.
    fn read_file(&mut self, name: &str) -> Result<Option<String>, Fault> {
        let _ = name;
        Err(Fault::DEVICE)
    }

    /// Creates or replaces such a file.
    ///
    /// # Errors
    /// The error for the program.
    fn write_file(&mut self, name: &str, text: &str) -> Result<(), Fault> {
        let _ = (name, text);
        Err(Fault::DEVICE)
    }

    /// Deletes such a file.
    ///
    /// # Errors
    /// The error for the program.
    fn remove_file(&mut self, name: &str) -> Result<(), Fault> {
        let _ = name;
        Err(Fault::DEVICE)
    }
}

/// Date and time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    /// The year, with all digits.
    pub year: i16,
    /// The month, from 1 to 12.
    pub month: u8,
    /// The day of the month, from 1 to 31.
    pub day: u8,
    /// The hour, from 0 to 23.
    pub hour: u8,
    /// The minute.
    pub minute: u8,
    /// The second.
    pub second: u8,
}

/// Why a machine does not go on by itself.
#[derive(Clone, Debug, PartialEq)]
pub enum Pause {
    /// There is nothing to do until [`Machine::start`], another event, or the end of a dialog.
    Idle,
    /// The budget is used up. Call [`Machine::run`] again soon.
    Budget,
    /// The program lets other things happen. Other procedures can start now, see
    /// [`Machine::start`], and then [`Machine::run`] goes on.
    DoEvents,
    /// The statement at this place comes next, and there is a breakpoint, or a [`Step`] ends there.
    Break(Place),
    /// The program waits for [`Machine::answer`].
    Ask(Question),
    /// There was an error that the program does not handle. The machine keeps its state for anyone
    /// who wants to look at it, but does not go on.
    Failed(Fault, Place),
    /// The program has ended itself.
    Ended,
}

/// A dialog that a program wants to show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Question {
    /// `MsgBox`
    Message {
        /// The text.
        text: Rc<str>,
        /// Which buttons and which picture there are, as in Visual Basic.
        style: i32,
        /// The title, or an empty text for the name of the program.
        title: Rc<str>,
    },
    /// `InputBox$`
    Input {
        /// The text.
        text: Rc<str>,
        /// The title, or an empty text for the name of the program.
        title: Rc<str>,
        /// What is in the field at first.
        suggestion: Rc<str>,
    },
}

/// The answer to a [`Question`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// The number of the button, as in Visual Basic.
    Button(i16),
    /// What the user typed, or an empty text if that was cancelled.
    Text(String),
}

/// Something that has happened, and waits for its procedure.
#[derive(Clone, Debug)]
struct Happening {
    /// The form or control.
    object: u32,
    /// What it was.
    event: Event,
    /// More about it, see [`Event::parameters`].
    arguments: Vec<Value>,
}

impl Happening {
    /// Whether it is this event of this object.
    fn is(&self, event: (u32, Event)) -> bool {
        (self.object, self.event) == event
    }
}

/// Why a procedure cannot start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotStarted {
    /// Another one is running, or the program is over.
    Busy,
    /// The arguments do not fit to the parameters.
    Arguments,
}

/// Runs a program.
pub struct Machine {
    /// The program.
    image: Rc<Image>,
    /// Index of the next operation.
    next: usize,
    /// The procedures that are running, the current one at the end.
    frames: Vec<Frame>,
    /// What operations work with.
    values: Vec<Value>,
    /// Places in the memory that operations work with. The parameters of procedures are here as well.
    references: Vec<Reference>,
    /// Where each `Return` leads to.
    returns: Vec<usize>,
    /// Variables and arrays.
    memory: Memory,
    /// How much work is left until the next pause.
    budget: i64,
    /// Why the machine cannot go on, if so.
    stopped: Option<Pause>,
    /// How many procedures run while others can start on top of them, which `DoEvents` allows.
    yielding: Option<usize>,
    /// The forms and controls.
    objects: Vec<Object>,
    /// How much their texts take together.
    content: usize,
    /// What has happened to them, and waits for its procedure.
    events: VecDeque<Happening>,
    /// Which forms are loaded and visible.
    forms: Forms,
    /// The control arrays.
    elements: Elements,
    /// The last error, for `Err`.
    fault: Fault,
    /// The random numbers.
    random: Random,
    /// The line that is printed.
    line: Line,
    /// The files that are open.
    files: Files,
    /// What the debugger wants.
    trace: Trace,
}

impl Machine {
    /// Prepares a program. Nothing runs until [`Machine::start`].
    #[must_use]
    pub fn new(mut image: Image) -> Self {
        Self {
            next: 0,
            frames: Vec::new(),
            values: Vec::new(),
            references: Vec::new(),
            returns: Vec::new(),
            memory: Memory::new(&image),
            budget: 0,
            stopped: None,
            yielding: None,
            content: object::contents(&image.objects),
            forms: Forms::new(&image.objects),
            elements: Elements::new(&image.controls, &image.objects),
            objects: std::mem::take(&mut image.objects),
            events: VecDeque::new(),
            fault: Fault(0),
            random: Random::default(),
            line: Line::default(),
            files: Files::default(),
            trace: Trace::default(),
            image: Rc::new(image),
        }
    }

    /// Looks for a procedure of a unit by its name in lower case.
    #[must_use]
    pub fn find(&self, unit: u32, name: &str) -> Option<u32> {
        let mut procedures = self.image.procedures.iter();
        let index = procedures.position(|known| known.unit == unit && known.name == name)?;

        u32::try_from(index).ok()
    }

    /// Whether a procedure can start now: either nothing is running, or the program has said
    /// `DoEvents`.
    #[must_use]
    pub fn can_start(&self) -> bool {
        let depth = self.frames.len();

        self.stopped.is_none() && (depth == 0 || self.yielding == Some(depth))
    }

    /// Whether there is nothing to do: no procedure is running, unless it waits for a dialog, and no
    /// event waits for one.
    #[must_use]
    pub fn is_idle(&self) -> bool {
        self.events.is_empty() && (self.frames.is_empty() || self.is_waiting())
    }

    /// Starts a procedure that [`Machine::find`] has found. It runs with the next
    /// [`Machine::run`], and before what was interrupted by `DoEvents`.
    ///
    /// # Errors
    /// Nothing happens then:
    ///
    /// - [`NotStarted::Busy`] if [`Machine::can_start`] is false, or too many procedures run already.
    /// - [`NotStarted::Arguments`] if the arguments do not fit.
    pub fn start(&mut self, procedure: u32, arguments: Vec<Value>) -> Result<(), NotStarted> {
        if !self.can_start() {
            return Err(NotStarted::Busy);
        }

        let image = self.image.clone();
        let called = image
            .procedures
            .get(procedure as usize)
            .ok_or(NotStarted::Arguments)?;
        if called.parameters.len() != arguments.len() {
            return Err(NotStarted::Arguments);
        }

        let mut values = Vec::new();
        for (passing, argument) in called.parameters.iter().zip(arguments) {
            let (Passing::Value(kind) | Passing::Reference(kind)) = passing else {
                return Err(NotStarted::Arguments);
            };
            let value = argument.convert(*kind);
            values.push(value.map_err(|_| NotStarted::Arguments)?);
        }

        self.enter_event(procedure as usize, called, values, None)
            .map_err(|_| NotStarted::Busy)
    }

    /// Answers the question of the last [`Pause::Ask`]. Does nothing if there is none, or if it is of
    /// the other kind.
    pub fn answer(&mut self, reply: Reply) {
        let Some(Pause::Ask(question)) = &self.stopped else {
            return;
        };

        let value = match (question, reply) {
            (Question::Message { .. }, Reply::Button(number)) => Value::Integer(number),
            (Question::Input { .. }, Reply::Text(text)) => {
                Value::from_text(text).unwrap_or_else(|_| "".into())
            }
            _ => return,
        };
        self.values.push(value);
        self.stopped = None;
    }

    /// Goes on until there is a reason to pause. Each operation costs at least one of the `budget`,
    /// and those that handle long texts or large arrays cost more.
    pub fn run(&mut self, budget: u32, outside: &mut dyn Outside) -> Pause {
        self.budget = budget.into();

        let pause = loop {
            if let Some(stopped) = &self.stopped {
                break stopped.clone();
            }
            if self.budget <= 0 && !self.frames.is_empty() {
                break Pause::Budget;
            }
            if self.can_start() {
                if self.begin_event() {
                    continue;
                }
                if self.frames.is_empty() {
                    break Pause::Idle;
                }
                self.yielding = None;
            }

            match self.step(outside) {
                Ok(None) => {}
                Ok(Some(pause)) => break pause,
                Err(fault) => self.handle(fault),
            }
        };
        self.line.flush(outside);

        pause
    }

    /// Sets the places where the program pauses.
    pub fn set_breakpoints(&mut self, places: BTreeSet<Place>) {
        self.trace.set_breakpoints(places);
    }

    /// Lets the program pause again after a part of the next [`Machine::run`]. This also is how to
    /// interrupt a program that is running: with [`Step::Into`].
    pub fn pause_after(&mut self, step: Step) {
        self.trace.pause_after(step, self.frames.len());
    }

    /// The places of the statements that are running, the innermost one first.
    #[must_use]
    pub fn places(&self) -> Vec<Place> {
        let frames = self.frames.iter().rev();

        frames.map(|frame| self.place(frame)).collect()
    }

    /// Carries out the next operation. Returns why to pause, if so.
    ///
    /// As a module, the machine runs in an interpreter that counts every instruction, and for a `match`
    /// it counts those of all arms, whichever is taken. So this one, and those it calls, only choose
    /// between functions that must not become a part of them.
    fn step(&mut self, outside: &mut dyn Outside) -> Result<Option<Pause>, Fault> {
        let op = self.image.code[self.next];
        self.next += 1;
        self.budget -= 1;

        match op {
            Op::Line(line) => return Ok(self.begin_statement(line)),
            Op::Constant(index) => self.push_constant(index),
            Op::Load(root) => self.load(root)?,
            Op::Store(root) => self.store(root)?,
            Op::Binary(operator) => self.combine(operator)?,
            Op::Jump(goal) => self.next = goal as usize,
            Op::JumpIf(goal) => self.jump_if(goal, true)?,
            Op::JumpUnless(goal) => self.jump_if(goal, false)?,
            Op::Function(..)
            | Op::Message
            | Op::Input
            | Op::DoEvents
            | Op::Stop
            | Op::End
            | Op::File(_)
            | Op::Show(_)
            | Op::Print(_)
            | Op::PrintColumn(_)
            | Op::PrintSpace { .. }
            | Op::PrintEnd(_) => return self.interact(op, outside),
            _ => self.compute(op)?,
        }

        Ok(None)
    }

    /// Carries out an operation that only changes the machine itself.
    #[inline(never)]
    fn compute(&mut self, op: Op) -> Result<(), Fault> {
        match op {
            Op::Convert(kind) => self.change_kind(kind),
            Op::Unary(operator) => self.change(operator),
            Op::Drop => {
                self.pop();
                Ok(())
            }
            Op::Get(object, _)
            | Op::Set(object, _)
            | Op::GetLine(object)
            | Op::SetLine(object)
            | Op::Method(object, _)
            | Op::Draw(object, _)
            | Op::Hide(object)
            | Op::LoadForm(object) => {
                if object != SELECTED && self.is_loading(object)? {
                    return Ok(());
                }
                self.use_object(op)
            }
            Op::UnloadForm(_) => self.use_form(op),
            Op::Select(array) => self.select_element(array),
            Op::LoadElement(array) => self.load_element(array),
            Op::UnloadElement(array) => self.unload_element(array),
            Op::Refer(_)
            | Op::ReferArray(_)
            | Op::Element { .. }
            | Op::Offset(_)
            | Op::Fetch
            | Op::Assign
            | Op::Copy(_)
            | Op::Dimension { .. }
            | Op::Erase(_)
            | Op::Bound { .. } => self.access(op),
            _ => self.flow(op),
        }
    }

    /// Carries out an operation that may need something from outside, or a pause.
    #[inline(never)]
    fn interact(&mut self, op: Op, outside: &mut dyn Outside) -> Result<Option<Pause>, Fault> {
        match op {
            Op::Function(function, count) => self.call_function(function, count, outside)?,
            Op::Message | Op::Input => return self.ask(op).map(Some),
            Op::DoEvents => return Ok(Some(self.yield_to_events())),
            Op::Show(form) => return self.show(form),
            Op::File(action) => self.use_file(action, outside)?,
            Op::Stop => return Ok(Some(Pause::Break(self.current_place()))),
            Op::End => self.stopped = Some(Pause::Ended),
            _ => return self.print(op, outside),
        }

        Ok(None)
    }

    /// Pushes a fixed value.
    #[inline(never)]
    fn push_constant(&mut self, index: u32) {
        let value = self.image.constants[index as usize].clone();
        self.values.push(value);
    }

    /// Changes the type of the last value.
    #[inline(never)]
    fn change_kind(&mut self, kind: Kind) -> Result<(), Fault> {
        let value = self.pop().convert(kind)?;
        self.values.push(value);

        Ok(())
    }

    /// Applies an operator to the last value.
    #[inline(never)]
    fn change(&mut self, operator: Unary) -> Result<(), Fault> {
        let value = operator.apply(&self.pop())?;
        self.values.push(value);

        Ok(())
    }

    /// Applies an operator to the last two values.
    #[inline(never)]
    fn combine(&mut self, operator: Binary) -> Result<(), Fault> {
        let (right, left) = (self.pop(), self.pop());
        self.charge_text(&left);
        self.charge_text(&right);
        self.values.push(operator.apply(&left, &right)?);

        Ok(())
    }

    /// Calls a function of the language with the last values.
    #[inline(never)]
    fn call_function(
        &mut self,
        function: Function,
        count: u8,
        outside: &mut dyn Outside,
    ) -> Result<(), Fault> {
        self.charge(FUNCTION_COST);
        let arguments = self.take(count.into());
        let value = self.function(function, &arguments, outside)?;
        self.charge_text(&value);
        self.values.push(value);

        Ok(())
    }

    /// Lets events happen, and pushes the number of loaded forms.
    #[inline(never)]
    fn yield_to_events(&mut self) -> Pause {
        let forms = self.forms.count();
        let forms = Value::Integer(i16::try_from(forms).unwrap_or(i16::MAX));
        self.values.push(forms);
        self.yielding = Some(self.frames.len());

        Pause::DoEvents
    }

    /// Takes the last value.
    ///
    /// # Panics
    /// If there is none, which the compiler makes impossible.
    fn pop(&mut self) -> Value {
        self.values.pop().expect("the operation before has left it")
    }

    /// Takes the last values, in the order in which they were added.
    fn take(&mut self, count: usize) -> Vec<Value> {
        let first = self.values.len() - count;

        self.values.split_off(first)
    }

    /// Takes the last value, which is a whole number.
    fn pop_long(&mut self) -> Result<i32, Fault> {
        self.pop().to_long()
    }

    /// Makes work with long texts more expensive.
    fn charge_text(&mut self, value: &Value) {
        if let Value::Text(text) = value {
            self.charge(text.len() / 8);
        }
    }

    /// Uses up a part of the budget.
    fn charge(&mut self, cost: usize) {
        self.budget = self
            .budget
            .saturating_sub(i64::try_from(cost).unwrap_or(i64::MAX));
    }

    /// Takes the arguments of a dialog and waits for its answer.
    #[inline(never)]
    fn ask(&mut self, op: Op) -> Result<Pause, Fault> {
        let arguments = self.take(3);

        let question = if op == Op::Input {
            Question::Input {
                text: arguments[0].to_text()?,
                title: arguments[1].to_text()?,
                suggestion: arguments[2].to_text()?,
            }
        } else {
            Question::Message {
                text: arguments[0].to_text()?,
                style: arguments[1].to_long()?,
                title: arguments[2].to_text()?,
            }
        };
        let pause = Pause::Ask(question);
        self.stopped = Some(pause.clone());

        Ok(pause)
    }
}
