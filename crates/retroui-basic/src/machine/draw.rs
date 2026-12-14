//! Drawing on forms and picture boxes. Everything is kept until `Cls`, as with `AutoRedraw`.

use std::f64::consts::TAU;

use super::{FUNCTION_COST, Machine, Outside, object::MAX_CONTENT, print::shown};
use crate::{
    Fault, Value,
    image::{Figure, Op, Shape, Start},
    object::{Mark, Object, Property},
};

/// How much a mark counts towards [`MAX_CONTENT`], in addition to its text.
const MARK_CONTENT: usize = 48;
/// The farthest place from the corner where something can be.
const FAR: f64 = 10_000.0;
/// How many lines a whole ellipse consists of.
const SEGMENTS: f64 = 48.0;
/// Width of a column of `Print`, which is that of most letters.
const COLUMN: f32 = 8.0;
/// Width of the zones that a comma leads to.
const ZONE: f32 = 14.0 * COLUMN;
/// Height of a line of text.
const LINE: f32 = 16.0;

/// How much the drawing of an object counts towards [`MAX_CONTENT`].
pub fn content(object: &Object) -> usize {
    object.marks.iter().map(size).sum()
}

/// The same for a single mark.
fn size(mark: &Mark) -> usize {
    match mark {
        Mark::Text { text, .. } => MARK_CONTENT + text.len(),
        // It is drawn with many corners.
        Mark::Disc { .. } => 4 * MARK_CONTENT,
        _ => MARK_CONTENT,
    }
}

/// What all figures use.
struct Pen {
    /// How thick lines are.
    width: f32,
    /// The colour of lines.
    color: i32,
    /// What closed figures are filled with, if so.
    fill: Option<i32>,
}

impl Pen {
    /// What an object has. A `color` below 0 stands for that of the object.
    fn new(object: &Object, color: f64) -> Result<Self, Fault> {
        let own = |property| object.get(property).to_long();
        let color = match Value::Double(color).to_long()? {
            ..=-1 => own(Property::ForeColor)?,
            color @ 0..=0x00FF_FFFF => color,
            _ => return Err(Fault::ILLEGAL_CALL),
        };
        let is_filled = own(Property::FillStyle)? == 0;

        Ok(Self {
            width: object.number(Property::DrawWidth),
            color,
            fill: is_filled.then_some(own(Property::FillColor)?),
        })
    }
}

impl Machine {
    /// Carries out `Line`, `PSet` or `Circle`, whose numbers are the last values.
    #[inline(never)]
    pub(super) fn draw(&mut self, object: u32, figure: Figure) -> Result<(), Fault> {
        self.charge(FUNCTION_COST);
        let values = self.take(figure.operands());
        let numbers = values.iter().map(Value::to_double);
        let numbers = numbers.collect::<Result<Vec<_>, _>>()?;
        let object = self.object(object)?;
        let place = &self.objects[object as usize];
        let current = place.position();

        let (marks, end) = match (figure, &numbers[..]) {
            (Figure::Line { from, to, shape }, [points @ .., color]) => {
                let (first, last) = points.split_at(points.len() - 2);
                let first = spot(from, first, current);
                let last = spot(to, last, first);
                (line([first, last], shape, &Pen::new(place, *color)?), last)
            }
            (Figure::Point { at }, [x, y, color]) => {
                let point = spot(at, &[*x, *y], current);
                (vec![dot(point, &Pen::new(place, *color)?)], point)
            }
            (Figure::Circle { at }, [x, y, radius, color, start, end, aspect]) => {
                let center = spot(at, &[*x, *y], current);
                let pen = Pen::new(place, *color)?;
                let arc = [*start, *end, *aspect];
                (circle(center, *radius, arc, &pen)?, center)
            }
            _ => return Err(Fault::ILLEGAL_CALL),
        };
        self.add_marks(object, marks)?;
        self.objects[object as usize].move_to(end);

        Ok(())
    }

    /// Adds something to a drawing, if there is room.
    fn add_marks(&mut self, object: u32, marks: Vec<Mark>) -> Result<(), Fault> {
        let content = self.content + marks.iter().map(size).sum::<usize>();
        if content > MAX_CONTENT {
            return Err(Fault::OUT_OF_MEMORY);
        }

        self.content = content;
        self.charge(marks.len());
        self.objects[object as usize].marks.extend(marks);

        Ok(())
    }

    /// Removes the whole drawing.
    pub(super) fn clear_drawing(&mut self, object: u32) {
        let object = &mut self.objects[object as usize];
        self.content -= content(object);
        object.marks.clear();
        object.move_to([0.0; 2]);
    }

    /// Carries out an operation that prints on an object. Returns `false` if it has to be repeated later,
    /// because nobody knows how wide texts are.
    pub(super) fn print_on(
        &mut self,
        object: u32,
        op: Op,
        outside: &mut dyn Outside,
    ) -> Result<bool, Fault> {
        if outside.text_width(" ").is_none() {
            return Ok(false);
        }

        self.charge(2 * FUNCTION_COST);
        let operand = match op {
            Op::Print(_) | Op::PrintSpace { .. } => Some(self.pop()),
            _ => None,
        };
        let object = self.object(object)?;
        let place = &mut self.objects[object as usize];
        let [x, y] = place.position();
        match (op, operand) {
            (Op::Print(_), Some(value)) => {
                self.charge_text(&value);
                return self.print_text(object, &shown(&value), outside);
            }
            (Op::PrintSpace { is_column, .. }, Some(count)) => {
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "far places are all the same"
                )]
                let count = count.to_double()?.clamp(0.0, FAR) as f32;
                let column = (count - 1.0).max(0.0) * COLUMN;
                place.move_to(match is_column {
                    false => [x + count * COLUMN, y],
                    true if column < x => [column, y + LINE],
                    true => [column, y],
                });
            }
            (Op::PrintColumn(_), _) => place.move_to([((x / ZONE).floor() + 1.0) * ZONE, y]),
            _ => place.move_to([0.0, y + LINE]),
        }

        Ok(true)
    }

    /// Adds a text to a drawing, which may contain line breaks.
    fn print_text(
        &mut self,
        object: u32,
        text: &str,
        outside: &mut dyn Outside,
    ) -> Result<bool, Fault> {
        for (index, line) in text.split('\n').enumerate() {
            let place = &mut self.objects[object as usize];
            if index > 0 {
                let [_, y] = place.position();
                place.move_to([0.0, y + LINE]);
            }
            if line.is_empty() {
                continue;
            }

            let corner = place.position();
            let mark = Mark::Text {
                corner,
                text: line.into(),
                color: place.get(Property::ForeColor).to_long()?,
            };
            self.add_marks(object, vec![mark])?;
            self.charge(FUNCTION_COST);
            let width = outside.text_width(line).unwrap_or_default();
            self.objects[object as usize].move_to([corner[0] + width, corner[1]]);
        }

        Ok(true)
    }
}

impl Object {
    /// Where the next figure begins if it does not tell that.
    fn position(&self) -> [f32; 2] {
        [Property::CurrentX, Property::CurrentY].map(|property| self.number(property))
    }

    /// Changes that.
    fn move_to(&mut self, place: [f32; 2]) {
        for (property, number) in [Property::CurrentX, Property::CurrentY]
            .into_iter()
            .zip(place)
        {
            // Places that are too far away stay at the edge.
            let _ = self.set(property, Value::Single(limited(number.into())));
        }
    }
}

impl Figure {
    /// How many numbers it needs.
    const fn operands(self) -> usize {
        match self {
            Self::Line {
                from: Start::Current,
                ..
            }
            | Self::Point { .. } => 3,
            Self::Line { .. } => 5,
            Self::Circle { .. } => 7,
        }
    }
}

/// A number that is not too far away. Anything that is no number is 0.
fn limited(number: f64) -> f32 {
    #[expect(clippy::cast_possible_truncation, reason = "it was made small enough")]
    let number = number.clamp(-FAR, FAR) as f32;

    if number.is_nan() { 0.0 } else { number }
}

/// The place that two numbers describe.
fn spot(start: Start, numbers: &[f64], current: [f32; 2]) -> [f32; 2] {
    match (start, numbers) {
        (Start::At, [x, y]) => [limited(*x), limited(*y)],
        (Start::Step, [x, y]) => [
            limited(f64::from(current[0]) + x),
            limited(f64::from(current[1]) + y),
        ],
        _ => current,
    }
}

/// The marks for `PSet`.
fn dot(point: [f32; 2], pen: &Pen) -> Mark {
    let before = ((pen.width - 1.0) / 2.0).floor();
    let first = point.map(|number| number - before);

    Mark::Area {
        corners: [first, first.map(|number| number + pen.width - 1.0)],
        color: pen.color,
    }
}

/// The marks for `Line`.
fn line(ends: [[f32; 2]; 2], shape: Shape, pen: &Pen) -> Vec<Mark> {
    let Pen { width, color, fill } = *pen;

    match shape {
        Shape::Line => vec![Mark::Line { ends, width, color }],
        Shape::Filled => vec![Mark::Area {
            corners: ends,
            color,
        }],
        Shape::Box => {
            let inside = fill.map(|color| Mark::Area {
                corners: ends,
                color,
            });
            let border = Mark::Outline {
                corners: ends,
                width,
                color,
            };
            inside.into_iter().chain([border]).collect()
        }
    }
}

/// The marks for `Circle` with its first and last angle, and how much higher it is than wide.
fn circle(
    center: [f32; 2],
    radius: f64,
    [start, end, aspect]: [f64; 3],
    pen: &Pen,
) -> Result<Vec<Mark>, Fault> {
    let is_angle = |angle: f64| angle.abs() <= TAU + 1e-4;
    let is_valid = radius >= 0.0 && aspect > 0.0 && is_angle(start) && is_angle(end);
    if !is_valid {
        return Err(Fault::ILLEGAL_CALL);
    }

    let Pen { width, color, fill } = *pen;
    let axes = [radius / aspect.max(1.0), radius * aspect.min(1.0)];
    #[expect(clippy::float_cmp, reason = "these are the usual numbers")]
    let [is_whole, is_round] = [start == 0.0 && end == TAU, aspect == 1.0];
    // shortcut: arcs are never filled, until somebody needs pie charts.
    let inside = fill.filter(|_| is_whole).map(|color| Mark::Disc {
        center,
        radii: axes.map(limited),
        color,
    });
    let mut marks: Vec<_> = inside.into_iter().collect();
    if is_whole && is_round {
        marks.push(Mark::Circle {
            center,
            radius: limited(radius),
            width,
            color,
        });
        return Ok(marks);
    }

    let (first, last) = (start.abs(), end.abs());
    let sweep = if last > first {
        last - first
    } else {
        last - first + TAU
    };
    let at = |angle: f64| {
        let x = f64::from(center[0]) + axes[0] * angle.cos();
        let y = f64::from(center[1]) - axes[1] * angle.sin();
        [limited(x), limited(y)]
    };

    // Angles are rarely exact, which is no reason for another line.
    let count = (sweep / TAU * SEGMENTS - 1e-4).ceil().max(1.0);
    let corners = (0..)
        .map(f64::from)
        .take_while(|index| *index <= count)
        .map(|index| at(first + sweep * index / count));
    let mut corners: Vec<_> = corners.collect();
    // Below 0, an angle also has a line to the centre.
    if start < 0.0 {
        corners.insert(0, center);
    }
    if end < 0.0 {
        corners.push(center);
    }

    let ends = corners.windows(2).map(|ends| Mark::Line {
        ends: [ends[0], ends[1]],
        width,
        color,
    });

    marks.extend(ends);

    Ok(marks)
}
