//! A whole program as a text file.
//!
//! Forms and modules follow each other. Each one begins with its description, and then comes its
//! code:
//!
//! ```text
//! Begin Form Form1
//!   Caption = "Counter"
//!   Begin CommandButton Command1
//!     Caption = "More"
//!     Left = 10
//!   End
//! End
//!
//! Sub Command1_Click ()
//!   Count = Count + 1
//! End Sub
//!
//! Begin Module Module1
//! End
//!
//! Global Count
//! ```
//!
//! The first form is the one that opens. Forms and modules begin at the very left.

mod write;

pub use write::shown;

use crate::{
    Debugger, Image, Problem, Value,
    compiler::{Item, Source, compile, compile_for_debugger},
    lexer::{self, Token, Word},
    object::{Class, Object, Property},
    parser::is_reserved,
    problem::{Position, Wrong, wrong},
};

/// Most forms of a program. Each of them can have a window, and a module has at most 32.
const MAX_FORMS: usize = 24;
/// Most objects on a form.
pub const MAX_ITEMS: usize = 256;

/// The forms and modules of a program.
#[derive(Clone, Debug, Default)]
pub struct Project {
    /// All of them, in order.
    pub units: Vec<Unit>,
}

/// A form or module.
#[derive(Clone, Debug)]
pub struct Unit {
    /// Its name.
    pub name: String,
    /// The form, and then its controls. Empty for a module.
    pub items: Vec<Item>,
    /// The code.
    pub code: String,
    /// The line of the file in which the code begins.
    pub line: u32,
}

impl Project {
    /// Reads a file.
    ///
    /// # Errors
    /// Describes the first thing that is wrong with the descriptions. Nobody looks into the code yet.
    pub fn parse(text: &str) -> Result<Self, Problem> {
        let mut reader = Reader {
            // Other systems end lines with more than `\n`.
            lines: text
                .lines()
                .map(|line| line.trim_end_matches('\r'))
                .collect(),
            at: 0,
        };
        let mut units: Vec<Unit> = Vec::new();

        loop {
            let unit = reader.unit().map_err(|(position, text)| Problem {
                unit: units.len(),
                position,
                text,
            })?;
            match unit {
                Some(unit) => units.push(unit),
                None => return Ok(Self { units }),
            }
        }
    }

    /// Compiles everything. All lines are those of the file.
    ///
    /// # Errors
    /// Describes the first problem.
    pub fn compile(&self) -> Result<Image, Problem> {
        compile(&self.sources()?)
    }

    /// The same, with what a debugger needs.
    ///
    /// # Errors
    /// Describes the first problem.
    pub fn compile_for_debugger(&self) -> Result<(Image, Debugger), Problem> {
        compile_for_debugger(&self.sources()?)
    }

    /// The units for the compiler. One of them has to be a form.
    fn sources(&self) -> Result<Vec<Source<'_>>, Problem> {
        if self.units.iter().all(|unit| unit.items.is_empty()) {
            return Err(Problem {
                unit: 0,
                position: Position { line: 1, column: 1 },
                text: "A program needs a form".into(),
            });
        }
        let forms = self.units.iter().enumerate();
        let mut forms = forms.filter(|(_, unit)| !unit.items.is_empty());
        if let Some((unit, _)) = forms.nth(MAX_FORMS) {
            return Err(Problem {
                unit,
                position: Position { line: 1, column: 1 },
                text: "Too many forms".into(),
            });
        }

        let sources = self.units.iter().map(|unit| Source {
            text: &unit.code,
            line: unit.line,
            items: &unit.items,
        });

        Ok(sources.collect())
    }
}

/// Reads a file line by line.
struct Reader<'a> {
    /// All lines.
    lines: Vec<&'a str>,
    /// Index of the next one.
    at: usize,
}

/// What a line of a description says.
enum Line {
    /// `Begin Label Label1`
    Begin(Word, Word),
    /// `Caption = "Name"`
    Assign(Word, Value),
    /// `End`
    End,
}

impl Reader<'_> {
    /// Reads a form or module, unless the file is at its end.
    fn unit(&mut self) -> Result<Option<Unit>, Wrong> {
        let Some((position, line)) = self.line()? else {
            return Ok(None);
        };
        let (name, items) = match line {
            Line::Begin(class, name) if class.key == "form" => {
                let items = self.form(&name)?;
                (name, items)
            }
            Line::Begin(class, name) if class.key == "module" => match self.line()? {
                Some((_, Line::End)) => (name, Vec::new()),
                _ => return wrong(self.position(), "Expected: End"),
            },
            _ => return wrong(position, "Expected: Begin Form or Begin Module"),
        };

        let first = self.at;
        while self.at < self.lines.len() && !begins_unit(self.lines[self.at]) {
            self.at += 1;
        }

        Ok(Some(Unit {
            name: name.text,
            items,
            code: self.lines[first..self.at].join("\n"),
            line: number(first),
        }))
    }

    /// Reads the description of a form up to its end.
    fn form(&mut self, name: &Word) -> Result<Vec<Item>, Wrong> {
        let mut items = vec![Item {
            name: name.text.clone(),
            object: Object::new(Class::Form),
        }];
        // The objects that are not at their end yet. The form is always there.
        let mut open = vec![(0, self.position())];

        while let Some((position, line)) = self.line()? {
            let (current, begin) = open[open.len() - 1];
            match line {
                Line::Begin(class, name) => {
                    let mut item = control(position, &class, name, &items)?;
                    let container = &items[current].object;
                    let is_entry = container.class == Class::Menu && container.parent > 0;
                    if is_entry || !container.class.can_contain(item.object.class) {
                        return wrong(position, "This control cannot contain others");
                    }
                    item.object.parent = u32::try_from(current).unwrap_or(0);
                    open.push((items.len(), position));
                    items.push(item);
                }
                Line::Assign(property, value) => {
                    assign(position, &mut items[current].object, &property, value)?;
                }
                Line::End => {
                    open.pop();
                    if !is_unique(&items, current) {
                        let text = format!("Duplicate definition: {}", items[current].name);
                        return wrong(begin, text);
                    }
                    if open.is_empty() {
                        return Ok(items);
                    }
                }
            }
        }

        wrong(self.position(), "Expected: End")
    }

    /// Where the next line begins.
    fn position(&self) -> Position {
        Position {
            line: number(self.at),
            column: 1,
        }
    }

    /// Reads the next line of a description that is not empty.
    fn line(&mut self) -> Result<Option<(Position, Line)>, Wrong> {
        while let Some(text) = self.lines.get(self.at) {
            let mut tokens = lexer::split(text, number(self.at))?;
            self.at += 1;
            tokens.retain(|(token, _)| *token != Token::End);
            let Some((_, position)) = tokens.first() else {
                continue;
            };

            let position = *position;
            let tokens: Vec<_> = tokens.into_iter().map(|(token, _)| token).collect();
            return match line(&tokens) {
                Some(line) => Ok(Some((position, line))),
                None => wrong(position, "Expected: Begin, End or a property"),
            };
        }

        Ok(None)
    }
}

/// The number of the line with this index.
fn number(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(u32::MAX)
}

/// Whether a line of code is none, but the beginning of the next form or module. It has to be at the
/// very left, so that a space makes a difference.
fn begins_unit(line: &str) -> bool {
    if line.starts_with(char::is_whitespace) {
        return false;
    }
    let mut words = line.split_whitespace().map(str::to_ascii_lowercase);

    words.next().as_deref() == Some("begin")
        && matches!(words.next().as_deref(), Some("form" | "module"))
}

/// What a line of a description says, if that is something.
fn line(tokens: &[Token]) -> Option<Line> {
    match tokens {
        [Token::Word(begin), Token::Word(class), Token::Word(name)]
            if begin.key == "begin" && name.suffix.is_none() && !is_reserved(name) =>
        {
            Some(Line::Begin(class.clone(), name.clone()))
        }
        [Token::Word(end)] if end.key == "end" => Some(Line::End),
        [Token::Word(property), Token::Symbol("="), value @ ..] => {
            Some(Line::Assign(property.clone(), constant(value)?))
        }
        _ => None,
    }
}

/// The value of a property in a description.
fn constant(tokens: &[Token]) -> Option<Value> {
    match tokens {
        [Token::Literal(value)] => Some(value.clone()),
        [Token::Symbol("-"), Token::Literal(value)] => crate::Unary::Negate.apply(value).ok(),
        [Token::Word(word)] if word.key == "true" => Some(Value::flag(true)),
        [Token::Word(word)] if word.key == "false" => Some(Value::flag(false)),
        _ => None,
    }
}

/// The value that somebody has typed for a property, if it is one. Texts need no quotes.
#[must_use]
pub fn typed(property: Property, text: &str) -> Option<Value> {
    if property.kind() == crate::Kind::Text {
        return Some(Value::Text(text.into()));
    }

    let tokens = lexer::split(text, 1).ok()?.into_iter();
    let tokens: Vec<_> = tokens
        .map(|(token, _)| token)
        .filter(|token| *token != Token::End)
        .collect();

    constant(&tokens)
}

/// Whether a form, module or control can be called like this.
#[must_use]
pub fn is_name(text: &str) -> bool {
    let tokens = lexer::split(text, 1).unwrap_or_default();

    match &tokens[..] {
        [(Token::Word(word), _), rest @ ..] => {
            word.text == text
                && word.suffix.is_none()
                && !is_reserved(word)
                && word.key != "form"
                && rest.iter().all(|(token, _)| *token == Token::End)
        }
        _ => false,
    }
}

/// Whether nothing on a form has the same name as an object, or they are in the same control array.
#[must_use]
pub fn is_unique(items: &[Item], index: usize) -> bool {
    let Item { name, object } = &items[index];
    let number = |object: &Object| object.number(Property::Index);
    let is_conflict = |other: &Item| {
        #[expect(clippy::float_cmp, reason = "they are whole numbers")]
        let is_same = number(&other.object) == number(object);
        let is_array = number(object) >= 0.0 && number(&other.object) >= 0.0;

        other.name.to_lowercase() == name.to_lowercase()
            && (!is_array || is_same || other.object.class != object.class)
    };
    let others = items
        .iter()
        .enumerate()
        .filter(|(other, _)| *other != index);

    !others.map(|(_, other)| other).any(is_conflict)
}

/// A new control, whose name must not be that of the form.
fn control(position: Position, class: &Word, name: Word, others: &[Item]) -> Result<Item, Wrong> {
    let found = Class::named(&class.key).filter(|class| *class != Class::Form);
    let Some(class) = found else {
        return wrong(position, format!("Unknown control: {}", class.text));
    };
    // The others may have the same name if they are in an array, but not the form.
    let form = others.first().map(|form| form.name.to_lowercase());
    if name.key == "form" || form.as_ref() == Some(&name.key) {
        return wrong(position, format!("Duplicate definition: {}", name.text));
    }
    if others.len() >= MAX_ITEMS {
        return wrong(position, "Too many controls");
    }

    Ok(Item {
        name: name.text,
        object: Object::new(class),
    })
}

/// Changes a property of an object while it is described.
fn assign(position: Position, object: &mut Object, name: &Word, value: Value) -> Result<(), Wrong> {
    let property = Property::named(&name.key).filter(|property| {
        object.class.properties().contains(property) && !property.is_computed(object.class)
    });
    let Some(property) = property else {
        return wrong(position, format!("Property not found: {}", name.text));
    };

    match object.set(property, value) {
        Ok(_) => Ok(()),
        Err(fault) => wrong(position, fault.message()),
    }
}
