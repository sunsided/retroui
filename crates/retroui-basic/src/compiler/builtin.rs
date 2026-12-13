//! Functions that are a part of the language.

use super::Compiler;
use crate::{
    Kind, Value,
    image::{Function, Op},
    lexer::Word,
    problem::{Position, Wrong, wrong},
    syntax::{Expression, Term},
};

/// What an argument has to be.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Need {
    /// A number of any type.
    Number,
    /// A value that is converted to this type.
    Exactly(Kind),
}

/// A text.
const TEXT: Need = Need::Exactly(Kind::Text);
/// A whole number.
const LONG: Need = Need::Exactly(Kind::Long);
/// A number with a fraction.
const DOUBLE: Need = Need::Exactly(Kind::Double);

/// The result has the type of the argument.
const SAME: Option<Kind> = None;

/// A function: its name, what it needs, how many arguments have to be there, and its result.
type Entry = (&'static str, Function, &'static [Need], usize, Option<Kind>);

/// All functions that only compute.
const FUNCTIONS: [Entry; 40] = [
    ("abs", Function::Abs, &[Need::Number], 1, SAME),
    ("asc", Function::Asc, &[TEXT], 1, Some(Kind::Long)),
    ("atn", Function::Atn, &[DOUBLE], 1, Some(Kind::Double)),
    ("chr", Function::Chr, &[LONG], 1, Some(Kind::Text)),
    ("cos", Function::Cos, &[DOUBLE], 1, Some(Kind::Double)),
    ("date", Function::Date, &[], 0, Some(Kind::Text)),
    ("eof", Function::Eof, &[LONG], 1, Some(Kind::Integer)),
    ("err", Function::Err, &[], 0, Some(Kind::Integer)),
    ("error", Function::Error, &[LONG], 0, Some(Kind::Text)),
    ("exp", Function::Exp, &[DOUBLE], 1, Some(Kind::Double)),
    ("fix", Function::Fix, &[Need::Number], 1, SAME),
    (
        "format",
        Function::Format,
        &[Need::Number, TEXT],
        1,
        Some(Kind::Text),
    ),
    ("freefile", Function::FreeFile, &[], 0, Some(Kind::Integer)),
    ("hex", Function::Hex, &[Need::Number], 1, Some(Kind::Text)),
    (
        "instr",
        Function::InStr,
        &[LONG, TEXT, TEXT],
        3,
        Some(Kind::Long),
    ),
    ("int", Function::Int, &[Need::Number], 1, SAME),
    ("lcase", Function::LCase, &[TEXT], 1, Some(Kind::Text)),
    ("left", Function::Left, &[TEXT, LONG], 2, Some(Kind::Text)),
    ("len", Function::Len, &[TEXT], 1, Some(Kind::Long)),
    ("log", Function::Log, &[DOUBLE], 1, Some(Kind::Double)),
    ("ltrim", Function::LTrim, &[TEXT], 1, Some(Kind::Text)),
    (
        "mid",
        Function::Mid,
        &[TEXT, LONG, LONG],
        2,
        Some(Kind::Text),
    ),
    ("oct", Function::Oct, &[Need::Number], 1, Some(Kind::Text)),
    ("qbcolor", Function::QBColor, &[LONG], 1, Some(Kind::Long)),
    (
        "rgb",
        Function::Rgb,
        &[LONG, LONG, LONG],
        3,
        Some(Kind::Long),
    ),
    ("right", Function::Right, &[TEXT, LONG], 2, Some(Kind::Text)),
    ("rnd", Function::Rnd, &[DOUBLE], 0, Some(Kind::Single)),
    ("rtrim", Function::RTrim, &[TEXT], 1, Some(Kind::Text)),
    (
        "sgn",
        Function::Sgn,
        &[Need::Number],
        1,
        Some(Kind::Integer),
    ),
    ("sin", Function::Sin, &[DOUBLE], 1, Some(Kind::Double)),
    ("space", Function::Space, &[LONG], 1, Some(Kind::Text)),
    ("sqr", Function::Sqr, &[DOUBLE], 1, Some(Kind::Double)),
    ("str", Function::Str, &[Need::Number], 1, Some(Kind::Text)),
    ("tan", Function::Tan, &[DOUBLE], 1, Some(Kind::Double)),
    ("time", Function::Time, &[], 0, Some(Kind::Text)),
    ("timer", Function::Timer, &[], 0, Some(Kind::Single)),
    ("trim", Function::Trim, &[TEXT], 1, Some(Kind::Text)),
    ("ucase", Function::UCase, &[TEXT], 1, Some(Kind::Text)),
    ("val", Function::Val, &[TEXT], 1, Some(Kind::Double)),
    (
        "string",
        Function::String,
        &[LONG, TEXT],
        2,
        Some(Kind::Text),
    ),
];

/// Functions that only change the type.
const CONVERSIONS: [(&str, Kind); 4] = [
    ("cint", Kind::Integer),
    ("clng", Kind::Long),
    ("csng", Kind::Single),
    ("cdbl", Kind::Double),
];

/// Functions that are more than a computation, and whether they return a text.
const SPECIAL: [(&str, bool); 5] = [
    ("doevents", false),
    ("inputbox", true),
    ("lbound", false),
    ("msgbox", false),
    ("ubound", false),
];

/// Whether a name is that of a function. A `$` at the end is allowed if it returns a text.
pub fn is_function(name: &Word) -> bool {
    let text = [None, Some(Kind::Text)].contains(&name.suffix);
    let plain = name.suffix.is_none();

    FUNCTIONS
        .iter()
        .any(|entry| entry.0 == name.key && (plain || (text && entry.4 == Some(Kind::Text))))
        || CONVERSIONS.iter().any(|(key, _)| *key == name.key && plain)
        || SPECIAL
            .iter()
            .any(|(key, is_text)| *key == name.key && (plain || (text && *is_text)))
}

impl Compiler {
    /// Adds a call of a function for which [`is_function`] is true. Returns the type of its result.
    pub fn builtin(
        &mut self,
        position: Position,
        name: &Word,
        arguments: &[Expression],
    ) -> Result<Kind, Wrong> {
        match &*name.key {
            "lbound" => return self.bound(position, arguments, false),
            "ubound" => return self.bound(position, arguments, true),
            "msgbox" => {
                let defaults = ["".into(), Value::Long(0), "".into()];
                self.dialog(position, arguments, defaults)?;
                self.emit(Op::Message);
                return Ok(Kind::Integer);
            }
            "inputbox" => {
                let defaults = ["".into(), "".into(), "".into()];
                self.dialog(position, arguments, defaults)?;
                self.emit(Op::Input);
                return Ok(Kind::Text);
            }
            "doevents" if arguments.is_empty() => {
                self.emit(Op::DoEvents);
                return Ok(Kind::Integer);
            }
            _ => {}
        }

        if let Some((_, kind)) = CONVERSIONS.iter().find(|(key, _)| *key == name.key) {
            let [argument] = arguments else {
                return wrong(position, "Wrong number of arguments");
            };
            self.expression_as(argument, *kind)?;
            return Ok(*kind);
        }

        match FUNCTIONS.iter().find(|entry| entry.0 == name.key) {
            Some(entry) => self.computation(position, entry, arguments),
            None => wrong(position, "Wrong number of arguments"),
        }
    }

    /// Adds a function that only computes.
    fn computation(
        &mut self,
        position: Position,
        &(_, function, needs, required, result): &Entry,
        arguments: &[Expression],
    ) -> Result<Kind, Wrong> {
        // The first argument of `InStr` is the one that can be left out.
        let skipped = usize::from(function == Function::InStr && arguments.len() == 2);
        if skipped > 0 {
            self.constant(Value::Long(1));
        }

        let count = arguments.len() + skipped;
        if !(required..=needs.len()).contains(&count) {
            return wrong(position, "Wrong number of arguments");
        }

        let mut first = None;
        for (argument, need) in arguments.iter().zip(&needs[skipped..]) {
            let kind = match need {
                Need::Number => self.number(argument)?,
                Need::Exactly(kind) => self.needed(function, argument, *kind)?,
            };
            first = first.or(Some(kind));
        }
        let count = u8::try_from(count).expect("no function has many parameters");
        self.emit(Op::Function(function, count));

        Ok(result.or(first).unwrap_or(Kind::Integer))
    }

    /// Adds an argument of a certain type.
    fn needed(
        &mut self,
        function: Function,
        argument: &Expression,
        kind: Kind,
    ) -> Result<Kind, Wrong> {
        let found = self.expression(argument)?;

        // `String$` takes the number of a character as well.
        if function == Function::String && kind == Kind::Text && found.is_number() {
            self.convert(argument.position, found, Kind::Long)?;
            self.emit(Op::Function(Function::Chr, 1));
        } else {
            self.convert(argument.position, found, kind)?;
        }

        Ok(kind)
    }

    /// Adds the arguments of a dialog. Only the first one has to be there.
    fn dialog(
        &mut self,
        position: Position,
        arguments: &[Expression],
        defaults: [Value; 3],
    ) -> Result<(), Wrong> {
        let is_complete = matches!(arguments, [first, ..] if !matches!(first.term, Term::Missing));
        if !is_complete || arguments.len() > defaults.len() {
            return wrong(position, "Wrong number of arguments");
        }

        for (index, default) in defaults.into_iter().enumerate() {
            match arguments.get(index) {
                Some(argument) if !matches!(argument.term, Term::Missing) => {
                    self.expression_as(argument, default.kind())?;
                }
                _ => self.constant(default),
            }
        }

        Ok(())
    }
}
