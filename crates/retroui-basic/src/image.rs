//! A compiled program.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    Binary, Kind, Unary, Value,
    object::{Event, Method, Object, Property},
};

/// Everything a [`Machine`](crate::Machine) needs to run a program.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Image {
    /// The name that the files of the program have in common. Without one it cannot use any.
    pub name: String,
    /// The code of all procedures, one after the other. Each one ends with a line and a return.
    pub code: Vec<Op>,
    /// The fixed values in the code.
    pub constants: Vec<Value>,
    /// The variables that exist all the time.
    pub cells: Vec<Kind>,
    /// The arrays that exist all the time.
    pub arrays: Vec<ArrayPlan>,
    /// The procedures.
    pub procedures: Vec<Procedure>,
    /// The forms and controls, as they are at first. A form is in front of its controls.
    pub objects: Vec<Object>,
    /// The control arrays.
    pub controls: Vec<ControlArray>,
    /// The procedures that run when something happens to an object. All elements of a control array
    /// have those of its first one.
    pub handlers: BTreeMap<(u32, Event), u32>,
}

/// Controls with the same name.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ControlArray {
    /// The object whose procedures all of them share.
    pub origin: u32,
    /// The objects by the numbers that the code has for them.
    pub elements: BTreeMap<i16, u32>,
}

/// The object of an operation that takes it from the last value, where [`Op::Select`] has put it, instead
/// of always using the same one. Other values that the operation takes come after it.
pub const SELECTED: u32 = u32::MAX;

/// A compiled `Sub` or `Function`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Procedure {
    /// Its name in lower case.
    pub name: String,
    /// Index of its unit.
    pub unit: u32,
    /// Index of its first operation.
    pub start: u32,
    /// The parameters, in order.
    pub parameters: Vec<Passing>,
    /// Its variables. The first ones are the parameters that are copies, in order.
    pub cells: Vec<Kind>,
    /// Its arrays.
    pub arrays: Vec<ArrayPlan>,
    /// Which of the variables is the result, if it has one.
    pub result: Option<u32>,
}

/// How a parameter reaches a procedure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Passing {
    /// As a copy with this type.
    Value(Kind),
    /// The procedure can change the variable of the caller, which has this type.
    Reference(Kind),
    /// A whole array or record, which only code can pass.
    Compound,
}

/// What an array is made of.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArrayPlan {
    /// The values of which each element consists. There is one unless it is a record.
    pub kinds: Vec<Kind>,
    /// First and last index of each dimension. Empty if only `ReDim` tells them.
    pub bounds: Vec<(i32, i32)>,
}

/// Where a variable is. All numbers are indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Root {
    /// It exists all the time.
    Global(u32),
    /// It belongs to the current call of a procedure.
    Local(u32),
    /// It belongs to the caller. This counts the parameters that are references.
    Parameter(u32),
}

/// Where to go on after an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Handling {
    /// Errors end the program.
    None,
    /// The next statement.
    Next,
    /// This operation.
    At(u32),
}

/// An operation of the [`Machine`](crate::Machine).
///
/// The machine has one stack for values and one for references, which are places in its memory.
/// Operations take their operands from there, the last one first.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Op {
    /// A statement in this line begins.
    Line(u32),
    /// Push a constant.
    Constant(u32),
    /// Push the value of a variable.
    Load(Root),
    /// Take a value and store it in a variable.
    Store(Root),
    /// Push a reference to a variable.
    Refer(Root),
    /// Push a reference to an array.
    ReferArray(Root),
    /// Take an index for each dimension and push a reference to that element.
    Element {
        /// The array.
        array: Root,
        /// How many dimensions there are.
        dimensions: u8,
    },
    /// Move the last reference to a later value of the same record.
    Offset(u32),
    /// Take a reference and push the value there.
    Fetch,
    /// Take a reference and a value, and store it there.
    Assign,
    /// Take two references, and copy as many values from the second one to the first one.
    Copy(u32),
    /// Change the type of the last value.
    Convert(Kind),
    /// Replace the last value by the result.
    Unary(Unary),
    /// Replace the last two values by the result.
    Binary(Binary),
    /// Forget the last value.
    Drop,
    /// Go on somewhere else.
    Jump(u32),
    /// Take a value and go on somewhere else if it is true.
    JumpIf(u32),
    /// Take a value and go on somewhere else unless it is true.
    JumpUnless(u32),
    /// Take a counter, its last value and the step, and push whether the loop goes on.
    Within,
    /// Take a number and skip to the jump with that position among the next ones, or behind them.
    Branch {
        /// How many jumps follow.
        count: u32,
        /// Whether `Return` comes back behind the jumps.
        is_sub: bool,
    },
    /// Call a procedure with the last values and references as arguments.
    Call(u32),
    /// Go back to the caller, and push the result if there is one.
    Return,
    /// Go on somewhere else until `Return`.
    GoSub(u32),
    /// Go back behind the last `GoSub`.
    ReturnSub,
    /// Change what happens after an error.
    OnError(Handling),
    /// Go on after an error: with the same statement for [`Handling::None`].
    Resume(Handling),
    /// Take a number and cause that error.
    Raise,
    /// Take first and last index of each dimension, and give the array that size.
    Dimension {
        /// The array.
        array: Root,
        /// How many dimensions there are.
        dimensions: u8,
        /// Whether the contents stay.
        preserve: bool,
    },
    /// Reset the elements of an array, or remove them if `ReDim` has made them.
    Erase(Root),
    /// Take the number of a dimension and push its first or last index.
    Bound {
        /// The array.
        array: Root,
        /// Whether it is the last one.
        is_upper: bool,
    },
    /// Take the arguments of a function and push its result.
    Function(Function, u8),
    /// Take title, type and text of a message, show it, and push the number of the button.
    Message,
    /// Take the suggestion, the title and the text of a question, ask it, and push the answer.
    Input,
    /// Let other things happen, and push the number of open forms.
    DoEvents,
    /// Take a number and push the object of a control array that has it.
    Select(u32),
    /// Take a number and make such an element of a control array.
    LoadElement(u32),
    /// Take a number and remove that element of a control array.
    UnloadElement(u32),
    /// Push the value of a property of an object, which can be [`SELECTED`] as for the next ones.
    Get(u32, Property),
    /// Take a value and change a property of an object.
    Set(u32, Property),
    /// Take an index and push that line of a list.
    GetLine(u32),
    /// Take a text and an index, and change that line of a list.
    SetLine(u32),
    /// Take the arguments of a method and carry it out.
    Method(u32, Method),
    /// Take whether it is a dialog, and show a form. A dialog has to be gone again before the program
    /// goes on.
    Show(u32),
    /// Make a form invisible.
    Hide(u32),
    /// Load a form.
    LoadForm(u32),
    /// Unload a form.
    UnloadForm(u32),
    /// Take the numbers of a figure and draw it on an object, which can be [`SELECTED`].
    Draw(u32, Figure),
    /// Take a value and print it. Like the next ones, this takes the object before if it is [`SELECTED`].
    Print(Printer),
    /// Go to the next column of the printed line.
    PrintColumn(Printer),
    /// Take a number and print as many spaces, or go to that column.
    PrintSpace {
        /// Where to print.
        printer: Printer,
        /// Whether it is a column.
        is_column: bool,
    },
    /// End the printed line.
    PrintEnd(Printer),
    /// Do something with a file.
    File(FileAction),
    /// Pause as at a breakpoint.
    Stop,
    /// End the program.
    End,
}

/// Where a program prints.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Printer {
    /// The debugger.
    Debug,
    /// A form or picture box, which can be [`SELECTED`].
    Object(u32),
    /// A file. Operations take its number, in front of everything else that they take.
    File,
}

/// What can be done with files. The number of the file comes before everything else.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileAction {
    /// Take a name and a number, in this order, and open a file.
    Open(Mode),
    /// Take a number and close that file.
    Close,
    /// Close all files.
    CloseAll,
    /// Take a name and delete that file.
    Kill,
    /// Take a value and write it so that [`FileAction::ReadItem`] can read it again.
    Write {
        /// Whether no comma comes before it.
        is_first: bool,
    },
    /// Push a value of this type.
    ReadItem(Kind),
    /// Push a line.
    ReadLine,
}

/// What a file is opened for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Reading.
    Input,
    /// Writing it anew.
    Output,
    /// Writing behind what is there.
    Append,
}

/// Something to draw, with the numbers that it takes. The last one is the colour, or -1 for that of the
/// object, unless something else is said.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Figure {
    /// `Line`: both ends, or only the second one if the first one is [`Start::Current`].
    Line {
        /// The first end.
        from: Start,
        /// The second end. A step counts from the first one.
        to: Start,
        /// What becomes of them.
        shape: Shape,
    },
    /// `PSet`: the place.
    Point {
        /// The place.
        at: Start,
    },
    /// `Circle`: centre, radius, colour, first and last angle, and height for each pixel of width.
    Circle {
        /// The centre.
        at: Start,
    },
}

/// What a place means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Start {
    /// It is where the last figure has ended.
    Current,
    /// It counts from the corner.
    At,
    /// `Step`: it counts from the last place.
    Step,
}

/// What is drawn between two places.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    /// A line.
    Line,
    /// `B`: a rectangle.
    Box,
    /// `BF`: a rectangle that is filled.
    Filled,
}

/// A function that is a part of the language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Function {
    /// `Abs`
    Abs,
    /// `Asc`
    Asc,
    /// `Atn`
    Atn,
    /// `Chr$`
    Chr,
    /// `Cos`
    Cos,
    /// `Date$`
    Date,
    /// `EOF`
    Eof,
    /// `Err`
    Err,
    /// `Error$`
    Error,
    /// `Exp`
    Exp,
    /// `Fix`
    Fix,
    /// `Format$`
    Format,
    /// `FreeFile`
    FreeFile,
    /// `Hex$`
    Hex,
    /// `InStr`
    InStr,
    /// `Int`
    Int,
    /// `LCase$`
    LCase,
    /// `Left$`
    Left,
    /// `Len`
    Len,
    /// `Log`
    Log,
    /// `LTrim$`
    LTrim,
    /// `Mid$`
    Mid,
    /// `Oct$`
    Oct,
    /// `QBColor`
    QBColor,
    /// `Randomize`
    Randomize,
    /// `Mid$` as a statement: replaces a part of a text, whose length stays.
    Replace,
    /// `RGB`
    Rgb,
    /// `Right$`
    Right,
    /// `Rnd`
    Rnd,
    /// `RTrim$`
    RTrim,
    /// `Sgn`
    Sgn,
    /// `Sin`
    Sin,
    /// `Space$`
    Space,
    /// `Sqr`
    Sqr,
    /// `Str$`
    Str,
    /// `String$`
    String,
    /// `Tan`
    Tan,
    /// `Time$`
    Time,
    /// `Timer`
    Timer,
    /// `Trim$`
    Trim,
    /// `UCase$`
    UCase,
    /// `Val`
    Val,
}
