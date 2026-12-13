//! Statements that draw, which have their own signs between the arguments.

use super::Parser;
use crate::{
    image::Shape,
    problem::Wrong,
    syntax::{Action, Drawing, Expression, Path, PrintTarget, Spot, Term},
};

impl Parser {
    /// Reads `Print`, `Line`, `PSet` or `Circle`, perhaps after an object, if that is next.
    pub(super) fn drawing(&mut self) -> Result<Option<Action>, Wrong> {
        let start = self.at;
        let mut path = self.called_path()?;
        let method = path.parts.pop().map(|part| part.name.key);
        let method = method.unwrap_or_default();
        let is_drawing = matches!(&*method, "print" | "line" | "pset" | "circle");
        // Variables can have these names.
        if !is_drawing || self.is_symbol("=") {
            self.at = start;
            return Ok(None);
        }

        let canvas = Some(path).filter(|path| !path.parts.is_empty());
        Ok(Some(match &*method {
            "print" if canvas.is_none() && self.is_symbol("#") => {
                let file = PrintTarget::File(self.file_number()?);
                if !self.is_at_end() {
                    self.expect_symbol(",")?;
                }
                Action::Print(file, self.print_items()?)
            }
            "print" => Action::Print(PrintTarget::Canvas(canvas), self.print_items()?),
            "line" => self.line(canvas)?,
            "pset" => {
                let drawing = Drawing::Point(self.spot()?);
                let color = self.next_argument()?;
                Action::Draw {
                    canvas,
                    drawing,
                    color,
                }
            }
            _ => self.circle(canvas)?,
        }))
    }

    /// Reads what follows `Line`.
    fn line(&mut self, canvas: Option<Path>) -> Result<Action, Wrong> {
        let from = if self.is_symbol("-") {
            None
        } else {
            Some(self.spot()?)
        };
        self.expect_symbol("-")?;
        let to = self.spot()?;
        let color = self.next_argument()?;
        let shape = if !self.take_symbol(",") {
            Shape::Line
        } else if self.take_word("b") {
            Shape::Box
        } else if self.take_word("bf") {
            Shape::Filled
        } else {
            return self.expected("B or BF");
        };

        Ok(Action::Draw {
            canvas,
            drawing: Drawing::Line { from, to, shape },
            color,
        })
    }

    /// Reads what follows `Circle`.
    fn circle(&mut self, canvas: Option<Path>) -> Result<Action, Wrong> {
        let center = self.spot()?;
        self.expect_symbol(",")?;
        let radius = self.expression()?;
        let color = self.next_argument()?;
        let arc = vec![
            self.next_argument()?,
            self.next_argument()?,
            self.next_argument()?,
        ];

        Ok(Action::Draw {
            canvas,
            drawing: Drawing::Circle {
                center,
                radius,
                arc,
            },
            color,
        })
    }

    /// Reads a place: `(x, y)` or `Step (x, y)`.
    fn spot(&mut self) -> Result<Spot, Wrong> {
        let is_relative = self.take_word("step");
        self.expect_symbol("(")?;
        let x = self.expression()?;
        self.expect_symbol(",")?;
        let y = self.expression()?;
        self.expect_symbol(")")?;

        Ok(Spot { is_relative, x, y })
    }

    /// Reads a comma and an argument, if there is one.
    fn next_argument(&mut self) -> Result<Expression, Wrong> {
        if self.take_symbol(",") {
            return self.argument();
        }

        Ok(Expression {
            position: self.position(),
            term: Term::Missing,
        })
    }
}
