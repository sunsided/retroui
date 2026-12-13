//! What the parser makes of the source text.

use crate::{
    Kind, Value,
    image::{Mode, Shape},
    lexer::Word,
    problem::Position,
    value::{Binary, Unary},
};

/// Statements in order.
pub type Block = Vec<Statement>;

/// A form or module.
#[derive(Debug, Default)]
pub struct Unit {
    /// What is declared outside of procedures, in order.
    pub declarations: Vec<Statement>,
    /// Types made of others.
    pub records: Vec<Record>,
    /// The procedures.
    pub procedures: Vec<Procedure>,
    /// Types of names without any other sign of their type: first and last letter, and the type.
    pub defaults: Vec<(char, char, Kind)>,
    /// Whether all variables have to be declared.
    pub explicit: bool,
    /// The first index of arrays that do not tell it.
    pub base: i32,
}

/// A type made of others, as `Type` declares it.
#[derive(Debug)]
pub struct Record {
    /// Its name.
    pub name: Word,
    /// Where it is.
    pub position: Position,
    /// Its parts.
    pub fields: Vec<Declaration>,
}

/// A `Sub` or `Function`.
#[derive(Debug)]
pub struct Procedure {
    /// Its name.
    pub name: Word,
    /// Where it begins.
    pub position: Position,
    /// Whether it is a `Function`.
    pub is_function: bool,
    /// Whether only its own unit can call it.
    pub is_private: bool,
    /// The type after the parameters.
    pub result: Option<TypeName>,
    /// The parameters.
    pub parameters: Vec<Parameter>,
    /// What it does.
    pub body: Block,
    /// Where it ends.
    pub end: Position,
}

/// A parameter of a procedure.
#[derive(Debug)]
pub struct Parameter {
    /// Name and type.
    pub declaration: Declaration,
    /// Whether it is a copy.
    pub by_value: bool,
}

/// A variable.
#[derive(Debug)]
pub struct Declaration {
    /// Its name.
    pub name: Word,
    /// Where it is.
    pub position: Position,
    /// First and last index of each dimension if it is an array. Empty without any.
    pub bounds: Option<Vec<Bounds>>,
    /// The type after `As`.
    pub kind: Option<TypeName>,
}

/// First and last index of a dimension. The first one can be left out.
pub type Bounds = (Option<Expression>, Expression);

/// The name of a type.
#[derive(Debug)]
pub enum TypeName {
    /// A type of single values.
    Plain(Kind),
    /// A [`Record`].
    Record(Word, Position),
}

/// A statement.
#[derive(Debug)]
pub struct Statement {
    /// Where it begins.
    pub position: Position,
    /// What it does.
    pub action: Action,
}

/// What a statement does.
#[derive(Debug)]
pub enum Action {
    /// `Name:` or a number in front of a line. Jumps can lead here.
    Label(String),
    /// `Dim`, or `Global` if it is for all units.
    Dim {
        /// Whether it is for all units.
        is_global: bool,
        /// The variables.
        variables: Vec<Declaration>,
    },
    /// `Static`: variables that keep their values.
    Static(Vec<Declaration>),
    /// `Const`
    Const {
        /// Whether it is for all units.
        is_global: bool,
        /// Names and values.
        constants: Vec<(Word, Position, Expression)>,
    },
    /// `ReDim`
    ReDim {
        /// Whether the contents stay.
        preserve: bool,
        /// The arrays with their new sizes.
        arrays: Vec<Declaration>,
    },
    /// `Erase`
    Erase(Vec<Path>),
    /// `a = b`
    Assign(Path, Expression),
    /// A call of a procedure, or of a function whose result does not matter.
    Call(Path),
    /// `If`
    If {
        /// Conditions with what to do if they are the first one that is true.
        branches: Vec<(Expression, Block)>,
        /// What to do if none is.
        otherwise: Block,
    },
    /// `Select Case`
    Select {
        /// What to compare.
        subject: Expression,
        /// The cases. The first one that fits counts.
        cases: Vec<(Vec<Test>, Block)>,
        /// What to do if none fits.
        otherwise: Block,
    },
    /// `For`
    For {
        /// The variable that counts.
        variable: Path,
        /// Its first value.
        from: Expression,
        /// Its last value.
        to: Expression,
        /// How much to add, or `None` for 1.
        step: Option<Expression>,
        /// What to repeat.
        body: Block,
        /// Where `Next` is.
        end: Position,
    },
    /// `Do` or `While`
    Loop {
        /// Condition in front.
        before: Option<Condition>,
        /// What to repeat.
        body: Block,
        /// Condition at the end.
        after: Option<Condition>,
        /// Whether `Exit Do` leaves it.
        is_do: bool,
        /// Where the end is.
        end: Position,
    },
    /// `GoTo`
    GoTo(Label),
    /// `GoSub`
    GoSub(Label),
    /// `Return`
    Return,
    /// `On number GoTo` or `On number GoSub`
    Branch {
        /// Which label to take, starting with 1.
        index: Expression,
        /// Whether to come back.
        is_sub: bool,
        /// The labels.
        labels: Vec<Label>,
    },
    /// `On Error`
    OnError(Handler),
    /// `Resume`
    Resume(Handler),
    /// `Error number`
    Raise(Expression),
    /// `Exit`
    Exit(Exit),
    /// `End`
    End,
    /// `Stop`
    Stop,
    /// `Randomize`
    Randomize(Option<Expression>),
    /// `Print`
    Print(PrintTarget, Vec<PrintItem>),
    /// Something with a file.
    File(FileStatement),
    /// `Line`, `PSet` or `Circle`
    Draw {
        /// The form or picture box, or `None` for the own form.
        canvas: Option<Path>,
        /// What to draw.
        drawing: Drawing,
        /// The colour. [`Term::Missing`] is that of the object.
        color: Expression,
    },
}

/// Where to print.
#[derive(Debug)]
pub enum PrintTarget {
    /// `Debug`
    Debug,
    /// A form or picture box, or `None` for the own form.
    Canvas(Option<Path>),
    /// The file with this number.
    File(Expression),
}

/// A statement about files. Each `number` is that of a file.
#[derive(Debug)]
pub enum FileStatement {
    /// `Open`
    Open {
        /// The name of the file.
        name: Expression,
        /// What it is for.
        mode: Mode,
        /// Its number from now on.
        number: Expression,
    },
    /// `Close`, for all files if there are no numbers.
    Close(Vec<Expression>),
    /// `Kill`
    Kill(Expression),
    /// `Write`
    Write {
        /// The file.
        number: Expression,
        /// The values.
        values: Vec<Expression>,
    },
    /// `Input`, or `Line Input`
    Input {
        /// The file.
        number: Expression,
        /// The variables that get the values.
        variables: Vec<Path>,
        /// Whether a whole line is read.
        is_line: bool,
    },
}

/// Something to draw.
#[derive(Debug)]
pub enum Drawing {
    /// `Line`
    Line {
        /// The first end, or `None` for where the last figure has ended.
        from: Option<Spot>,
        /// The other end.
        to: Spot,
        /// What to draw between them.
        shape: Shape,
    },
    /// `PSet`
    Point(Spot),
    /// `Circle`
    Circle {
        /// The centre.
        center: Spot,
        /// The radius.
        radius: Expression,
        /// First and last angle, and height for each pixel of width. Any of them can be missing.
        arc: Vec<Expression>,
    },
}

/// A place in a drawing.
#[derive(Debug)]
pub struct Spot {
    /// Whether it counts from the last one, as `Step` says.
    pub is_relative: bool,
    /// Distance from the left.
    pub x: Expression,
    /// Distance from the top.
    pub y: Expression,
}

/// The target of a jump.
#[derive(Debug)]
pub struct Label {
    /// Its name in lower case, or its number.
    pub name: String,
    /// Where the jump is.
    pub position: Position,
}

/// Where to go on after an error.
#[derive(Debug)]
pub enum Handler {
    /// `GoTo 0` for `On Error`, or the same statement again for `Resume`.
    Same,
    /// The next statement.
    Next,
    /// A label.
    At(Label),
}

/// What `Exit` leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// The innermost `For`.
    For,
    /// The innermost `Do`.
    Do,
    /// The `Sub`.
    Sub,
    /// The `Function`.
    Function,
}

/// The condition of a loop.
#[derive(Debug)]
pub struct Condition {
    /// The condition.
    pub expression: Expression,
    /// Whether the loop goes on until it is true, instead of while it is.
    pub until: bool,
}

/// What a `Case` fits to.
#[derive(Debug)]
pub enum Test {
    /// `Is < 5`, or a single value with [`Binary::Equal`].
    Compare(Binary, Expression),
    /// `1 To 5`
    Range(Expression, Expression),
}

/// A part of `Debug.Print`.
#[derive(Debug)]
pub enum PrintItem {
    /// Something to show.
    Value(Expression),
    /// `;`, which adds nothing.
    Nothing,
    /// `,`, which goes on in the next column.
    Column,
}

/// Something with a value.
#[derive(Debug)]
pub struct Expression {
    /// Where it begins.
    pub position: Position,
    /// What it is.
    pub term: Term,
}

/// The kinds of expressions.
#[derive(Debug)]
pub enum Term {
    /// Nothing, where an argument was left out.
    Missing,
    /// A fixed value.
    Literal(Value),
    /// A variable or a call.
    Path(Path),
    /// Something in brackets, which is never passed by reference.
    Group(Box<Expression>),
    /// An operator in front of a value.
    Unary(Unary, Box<Expression>),
    /// An operator between two values.
    Binary(Binary, Box<[Expression; 2]>),
}

/// Names with points between them. There is at least one.
#[derive(Debug)]
pub struct Path {
    /// Where it begins.
    pub position: Position,
    /// The names.
    pub parts: Vec<Part>,
}

/// A name in a [`Path`].
#[derive(Debug)]
pub struct Part {
    /// The name.
    pub name: Word,
    /// Indices or arguments in brackets behind it.
    pub arguments: Option<Vec<Expression>>,
}
