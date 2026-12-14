//! Statements that print or draw.

use std::f64::consts::TAU;

use super::{Compiler, object::Found};
use crate::{
    Kind, Value,
    image::{Figure, Op, Printer, Root, SELECTED, Start},
    problem::{Position, Wrong, wrong},
    syntax::{Drawing, Expression, Path, PrintItem, PrintTarget, Spot, Term},
};

/// Where the items of a `Print` go to.
#[derive(Clone, Copy)]
struct Output {
    /// What each operation has to know.
    printer: Printer,
    /// The variable with what they take from the last values, if so. The program finds an element of a
    /// control array only once.
    selected: Option<Root>,
}

impl Compiler {
    /// Adds `Print`.
    pub fn print(
        &mut self,
        position: Position,
        target: &PrintTarget,
        items: &[PrintItem],
    ) -> Result<(), Wrong> {
        let output = self.output(position, target)?;

        for item in items {
            match item {
                PrintItem::Nothing => {}
                PrintItem::Column => {
                    self.select_output(output);
                    self.emit(Op::PrintColumn(output.printer));
                }
                PrintItem::Value(value) => self.print_value(value, output)?,
            }
        }

        if matches!(items.last(), None | Some(PrintItem::Value(_))) {
            self.select_output(output);
            self.emit(Op::PrintEnd(output.printer));
        }

        Ok(())
    }

    /// Finds out where to print.
    fn output(&mut self, position: Position, target: &PrintTarget) -> Result<Output, Wrong> {
        let canvas = match target {
            PrintTarget::Debug => {
                return Ok(Output {
                    printer: Printer::Debug,
                    selected: None,
                });
            }
            PrintTarget::File(number) => {
                return Ok(Output {
                    printer: Printer::File,
                    selected: Some(self.file_number(number)?),
                });
            }
            PrintTarget::Canvas(canvas) => canvas.as_ref(),
        };

        let object = self.canvas(position, canvas)?;
        let selected = (object == SELECTED).then(|| {
            let cell = self.cell(Kind::Long);
            self.emit(Op::Store(cell));
            cell
        });

        Ok(Output {
            printer: Printer::Object(object),
            selected,
        })
    }

    /// Pushes what the next operation takes before everything else.
    fn select_output(&mut self, output: Output) {
        if let Some(cell) = output.selected {
            self.emit(Op::Load(cell));
        }
    }

    /// Adds a value for `Print`, or `Tab` and `Spc`, which only work there.
    fn print_value(&mut self, value: &Expression, output: Output) -> Result<(), Wrong> {
        let printer = output.printer;
        self.select_output(output);
        if let Term::Path(Path { parts, .. }) = &value.term
            && let [part] = &parts[..]
            && let Some([count]) = part.arguments.as_deref()
            && matches!(&*part.name.key, "tab" | "spc")
            && self.symbol(&part.name.key).is_none()
        {
            self.expression_as(count, Kind::Long)?;
            let is_column = part.name.key == "tab";
            self.emit(Op::PrintSpace { printer, is_column });
            return Ok(());
        }

        self.expression(value)?;
        self.emit(Op::Print(printer));

        Ok(())
    }

    /// The form or picture box that a path leads to, for an operation. Without a path it is the own form.
    fn canvas(&mut self, position: Position, path: Option<&Path>) -> Result<u32, Wrong> {
        let Some(path) = path else {
            return match self.units[self.unit].form {
                Some(form) => Ok(form),
                None => wrong(position, "Expected: form or picture box"),
            };
        };

        let found = self.object(path);
        match found.filter(|found| self.is_canvas(path, *found)) {
            Some(found) => self.select_object(path, found),
            None => wrong(position, "Expected: form or picture box"),
        }
    }

    /// Whether the whole path is an object on which programs can draw.
    fn is_canvas(&self, path: &Path, found: Found) -> bool {
        found.names == path.parts.len() && self.class(found.control).is_canvas()
    }

    /// Adds `Line`, `PSet` or `Circle`.
    pub fn draw(
        &mut self,
        position: Position,
        canvas: Option<&Path>,
        drawing: &Drawing,
        color: &Expression,
    ) -> Result<(), Wrong> {
        let object = self.canvas(position, canvas)?;

        let figure = match drawing {
            Drawing::Line { from, to, shape } => Figure::Line {
                from: match from {
                    Some(from) => self.spot(from)?,
                    None => Start::Current,
                },
                to: self.spot(to)?,
                shape: *shape,
            },
            Drawing::Point(place) => Figure::Point {
                at: self.spot(place)?,
            },
            Drawing::Circle { center, radius, .. } => {
                let at = self.spot(center)?;
                self.expression_as(radius, Kind::Single)?;
                Figure::Circle { at }
            }
        };
        self.number_or(color, Kind::Long, Value::Long(-1))?;
        if let Drawing::Circle { arc, .. } = drawing {
            for (number, usual) in arc.iter().zip([0.0, TAU, 1.0]) {
                self.number_or(number, Kind::Double, Value::Double(usual))?;
            }
        }
        self.emit(Op::Draw(object, figure));

        Ok(())
    }

    /// Pushes a place. Returns what it means.
    fn spot(&mut self, place: &Spot) -> Result<Start, Wrong> {
        self.expression_as(&place.x, Kind::Single)?;
        self.expression_as(&place.y, Kind::Single)?;

        Ok(if place.is_relative {
            Start::Step
        } else {
            Start::At
        })
    }

    /// Pushes a number, or the usual one if it is missing.
    fn number_or(&mut self, number: &Expression, kind: Kind, usual: Value) -> Result<(), Wrong> {
        if matches!(number.term, Term::Missing) {
            self.constant(usual);
            return Ok(());
        }

        self.expression_as(number, kind)
    }
}
