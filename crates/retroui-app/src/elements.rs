//! Components in rows and columns that follow the size of the window.
//!
//! An [`Element`] describes a part of the window. It is made anew in every frame from the state
//! of the program, and knows nothing of the last one. What the user does comes back as messages
//! of a type that the program chooses.
//!
//! ```
//! use retroui_app::{Ui, elements::{button, column, row, space, text_field}};
//!
//! #[derive(Clone)]
//! enum Message {
//!     Name(String),
//!     Ok,
//! }
//!
//! fn show(name: &mut String, ui: &mut Ui) {
//!     let content = column([
//!         text_field("name", name.as_str(), Message::Name),
//!         space().grow(),
//!         row([space().grow(), button("OK", Message::Ok)]),
//!     ]);
//!
//!     for message in ui.show(ui.client(), content.padding(12.0, 12.0)) {
//!         match message {
//!             Message::Name(text) => *name = text,
//!             Message::Ok => ui.close(),
//!         }
//!     }
//! }
//! ```
//!
//! Along a row or column, elements have their own size, and those that [grow](Element::grow)
//! share the room that is left. Across it, fields, lists, rows and columns fill the whole room,
//! while buttons and texts keep their size. Everything lies on whole pixels.

use std::borrow::Cow;

use emath::{Align2, Rect, Vec2, vec2};

use crate::{Area, Color, Picked, Role, Sense, TEXT_HEIGHT, Ui, input::hash};

/// Size of a button, unless its label needs more.
const BUTTON: Vec2 = vec2(80.0, 26.0);
/// Space for the box in front of the label of a check box.
const CHECK: f32 = 19.0;

/// A part of a window. `M` is the type of the messages.
pub struct Element<'a, M> {
    /// What it is.
    kind: Kind<'a, M>,
    /// Fixed width and height.
    size: [Option<f32>; 2],
    /// Whether it takes a share of the room that is left.
    grows: bool,
}

/// Turns the result of a component into a message.
type Message<'a, T, M> = Box<dyn FnOnce(T) -> M + 'a>;

/// The kinds of elements.
enum Kind<'a, M> {
    /// Elements side by side (axis 0) or on top of each other (axis 1).
    Stack {
        /// Direction.
        axis: usize,
        /// The elements.
        children: Vec<Element<'a, M>>,
        /// Space between them.
        gap: f32,
        /// Space around them, on each side.
        padding: Vec2,
    },
    /// Nothing.
    Space,
    /// A line of text.
    Label(Cow<'a, str>),
    /// A push button.
    Button(Cow<'a, str>, M),
    /// A check box.
    CheckBox(Cow<'a, str>, bool, Message<'a, bool, M>),
    /// A field for one line of text.
    TextField(u64, Cow<'a, str>, Message<'a, String, M>),
    /// A list.
    ListBox {
        /// Identifies it.
        id: u64,
        /// The lines.
        lines: Vec<&'a str>,
        /// The highlighted line.
        selected: Option<usize>,
        /// Called with the clicked line.
        message: Message<'a, Picked, M>,
    },
    /// Anything the program draws by itself.
    Canvas(Canvas<'a, M>),
}

/// Draws into a rectangle.
type Canvas<'a, M> = Box<dyn FnOnce(&mut Ui<'_>, Rect) -> Option<M> + 'a>;

impl<'a, M> Element<'a, M> {
    /// An element of its natural size.
    const fn new(kind: Kind<'a, M>) -> Self {
        Self {
            kind,
            size: [None, None],
            grows: false,
        }
    }

    /// Gives it a fixed width.
    #[must_use]
    pub const fn width(mut self, width: f32) -> Self {
        self.size[0] = Some(width);
        self
    }

    /// Gives it a fixed height.
    #[must_use]
    pub const fn height(mut self, height: f32) -> Self {
        self.size[1] = Some(height);
        self
    }

    /// Lets it take the room that is left in its row or column. If there are several, they share.
    #[must_use]
    pub const fn grow(mut self) -> Self {
        self.grows = true;
        self
    }

    /// Puts space between the parts of a row or column. Does nothing to other elements.
    #[must_use]
    pub const fn gap(mut self, space: f32) -> Self {
        if let Kind::Stack { gap, .. } = &mut self.kind {
            *gap = space;
        }

        self
    }

    /// Puts space around the parts of a row or column: left and right, above and below. Does
    /// nothing to other elements.
    #[must_use]
    pub const fn padding(mut self, x: f32, y: f32) -> Self {
        if let Kind::Stack { padding, .. } = &mut self.kind {
            *padding = vec2(x, y);
        }

        self
    }
}

/// Elements side by side.
pub fn row<'a, M>(children: impl IntoIterator<Item = Element<'a, M>>) -> Element<'a, M> {
    stack(0, children)
}

/// Elements on top of each other.
pub fn column<'a, M>(children: impl IntoIterator<Item = Element<'a, M>>) -> Element<'a, M> {
    stack(1, children)
}

/// Elements along an axis.
fn stack<'a, M>(axis: usize, children: impl IntoIterator<Item = Element<'a, M>>) -> Element<'a, M> {
    Element::new(Kind::Stack {
        axis,
        children: children.into_iter().collect(),
        gap: 0.0,
        padding: Vec2::ZERO,
    })
}

/// Empty room. Takes none unless it has a size or grows.
#[must_use]
pub const fn space<'a, M>() -> Element<'a, M> {
    Element::new(Kind::Space)
}

/// A line of text.
pub fn label<'a, M>(text: impl Into<Cow<'a, str>>) -> Element<'a, M> {
    Element::new(Kind::Label(text.into()))
}

/// A push button that sends `message`. Its label must be unique in the window.
pub fn button<'a, M>(label: impl Into<Cow<'a, str>>, message: M) -> Element<'a, M> {
    Element::new(Kind::Button(label.into(), message))
}

/// A check box that sends its new state. Its label must be unique in the window.
pub fn check_box<'a, M>(
    label: impl Into<Cow<'a, str>>,
    checked: bool,
    message: impl FnOnce(bool) -> M + 'a,
) -> Element<'a, M> {
    Element::new(Kind::CheckBox(label.into(), checked, Box::new(message)))
}

/// A field for one line of text that sends the new text, see [`Ui::text_field`].
pub fn text_field<'a, M>(
    id: &str,
    text: impl Into<Cow<'a, str>>,
    message: impl FnOnce(String) -> M + 'a,
) -> Element<'a, M> {
    Element::new(Kind::TextField(hash(id), text.into(), Box::new(message)))
}

/// A list that sends the clicked line.
pub fn list_box<'a, M>(
    id: &str,
    lines: impl IntoIterator<Item = &'a str>,
    selected: Option<usize>,
    message: impl FnOnce(Picked) -> M + 'a,
) -> Element<'a, M> {
    Element::new(Kind::ListBox {
        id: hash(id),
        lines: lines.into_iter().collect(),
        selected,
        message: Box::new(message),
    })
}

/// Anything the program draws by itself into the rectangle it gets. Needs a size, or to grow.
pub fn canvas<'a, M>(draw: impl FnOnce(&mut Ui<'_>, Rect) -> Option<M> + 'a) -> Element<'a, M> {
    Element::new(Kind::Canvas(Box::new(draw)))
}

/// Shows an element and everything in it. Returns the messages in order.
pub fn show<M>(ui: &mut Ui<'_>, rect: Rect, element: Element<'_, M>) -> Vec<M> {
    let mut messages = Vec::new();
    place(ui, rect, element, &mut messages);

    messages
}

/// The size an element needs, see [`Element::grow`] for more.
fn measure<M>(ui: &mut Ui<'_>, element: &Element<'_, M>) -> Vec2 {
    let natural = match &element.kind {
        Kind::Space | Kind::Canvas(_) => Vec2::ZERO,
        Kind::Label(text) => vec2(ui.text_width(text), TEXT_HEIGHT),
        Kind::Button(label, _) => vec2((ui.text_width(label) + 24.0).max(BUTTON.x), BUTTON.y),
        Kind::CheckBox(label, ..) => vec2(CHECK + ui.text_width(label), 18.0),
        Kind::TextField(..) => vec2(100.0, 22.0),
        Kind::ListBox { .. } => vec2(100.0, 60.0),
        Kind::Stack {
            axis,
            children,
            gap,
            padding,
        } => {
            let mut size = Vec2::ZERO;
            for child in children {
                let child = measure(ui, child);
                size[*axis] += child[*axis];
                size[1 - axis] = size[1 - axis].max(child[1 - axis]);
            }
            size[*axis] += gaps(children.len(), *gap);

            size + 2.0 * *padding
        }
    };

    vec2(
        element.size[0].unwrap_or(natural.x),
        element.size[1].unwrap_or(natural.y),
    )
    .ceil()
}

/// The sum of the gaps between `count` elements.
fn gaps(count: usize, gap: f32) -> f32 {
    (1..count).map(|_| gap).sum()
}

/// Shows an element at the place that its parent has for it.
fn place<M>(ui: &mut Ui<'_>, room: Rect, element: Element<'_, M>, messages: &mut Vec<M>) {
    let natural = measure(ui, &element);
    let rect = Rect::from_min_size(
        room.min,
        vec2(
            element.size[0].unwrap_or(room.width()),
            element.size[1].unwrap_or(room.height()),
        ),
    );
    // What does not fill its room. Buttons may be given a larger size, though.
    let compact = Rect::from_min_size(
        room.min,
        vec2(
            element.size[0].unwrap_or(natural.x),
            element.size[1].unwrap_or(natural.y),
        ),
    );

    match element.kind {
        Kind::Space => {}
        Kind::Label(text) => {
            let id = ("label", rect.min.x.to_bits(), rect.min.y.to_bits());
            ui.area(Area::new(id, rect, Role::Label, &text).sense(Sense::Nothing));
            ui.text(rect.min, Align2::LEFT_TOP, &text, Color::BLACK);
        }
        Kind::Button(label, message) => {
            if ui.button(compact, &label) {
                messages.push(message);
            }
        }
        Kind::CheckBox(label, mut checked, message) => {
            if ui.check_box(compact, &label, &mut checked) {
                messages.push(message(checked));
            }
        }
        Kind::TextField(id, text, message) => {
            let mut text = text.into_owned();
            if ui.text_field(id, rect, &mut text) {
                messages.push(message(text));
            }
        }
        Kind::ListBox {
            id,
            lines,
            selected,
            message,
        } => messages.extend(ui.list_box(id, rect, lines, selected).map(message)),
        Kind::Canvas(draw) => messages.extend(draw(ui, rect)),
        Kind::Stack {
            axis,
            children,
            gap,
            padding,
        } => {
            let inner = rect.shrink2(padding);
            for (room, child) in divide(ui, inner, axis, gap, children) {
                place(ui, room, child, messages);
            }
        }
    }
}

/// Gives each child of a row or column its room.
fn divide<'a, M>(
    ui: &mut Ui<'_>,
    rect: Rect,
    axis: usize,
    gap: f32,
    children: Vec<Element<'a, M>>,
) -> Vec<(Rect, Element<'a, M>)> {
    let lengths: Vec<_> = children
        .iter()
        .map(|child| measure(ui, child)[axis])
        .collect();
    let used = lengths.iter().sum::<f32>() + gaps(children.len(), gap);
    let mut left = (rect.size()[axis] - used).max(0.0);
    let mut growing = children.iter().filter(|child| child.grows).count();
    let mut start = rect.min[axis];

    children
        .into_iter()
        .zip(lengths)
        .map(|(child, mut length)| {
            if child.grows {
                let share = (left / f32::from(u16::try_from(growing).unwrap_or(u16::MAX))).round();
                left -= share;
                growing -= 1;
                length += share;
            }

            let mut room = rect;
            room.min[axis] = start.round();
            room.max[axis] = (start + length).round();
            start += length + gap;

            (room, child)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use emath::pos2;

    use super::*;
    use crate::{
        Frame, Host, Interaction,
        request::{Answer, Request},
    };

    /// A host where every letter is 8 pixels wide, and that clicks whatever is at a position.
    struct Fake {
        /// Where the pointer clicks.
        click: emath::Pos2,
        /// Where the components are, by label.
        places: Vec<(String, Rect)>,
    }

    impl Host for Fake {
        fn call(&mut self, request: Request<'_>) -> Answer {
            match request {
                Request::MeasureText(text) => Answer::Width(text.chars().map(|_| 8.0).sum()),
                Request::Button { rect, label, .. } | Request::CheckBox { rect, label, .. } => {
                    self.places.push((label.into(), rect));
                    Answer::Interaction(Interaction {
                        clicks: u8::from(rect.contains(self.click)),
                        ..Interaction::default()
                    })
                }
                Request::TextField { rect, text, .. } => {
                    self.places.push((text.into(), rect));
                    Answer::Text(None)
                }
                _ => Answer::Done,
            }
        }
    }

    /// Shows an element in an area of 200x100 while clicking at a position.
    fn run<M>(element: Element<'_, M>, x: f32, y: f32) -> (Vec<(String, Rect)>, Vec<M>) {
        let mut host = Fake {
            click: pos2(x, y),
            places: Vec::new(),
        };
        let area = Rect::from_min_size(pos2(10.0, 20.0), vec2(200.0, 100.0));
        let messages = show(&mut Ui::new(&mut host, Frame::default()), area, element);

        (host.places, messages)
    }

    /// Fixed sizes are kept, fields fill the width, and growing elements share what is left.
    #[test]
    fn sizes() {
        let element = column([
            text_field("a", "field", |_| ()),
            space().grow(),
            row([
                space().grow(),
                button("OK", ()),
                button("A longer label", ()),
            ])
            .gap(5.0),
        ])
        .padding(4.0, 6.0);
        let (places, _) = run(element, 0.0, 0.0);
        let rect =
            |left, top, right, bottom| Rect::from_min_max(pos2(left, top), pos2(right, bottom));

        // The row does not fit, so nothing is left for the space, and the gap remains.
        assert_eq!(
            places,
            [
                ("field".into(), rect(14.0, 26.0, 206.0, 48.0)),
                ("OK".into(), rect(19.0, 88.0, 99.0, 114.0)),
                ("A longer label".into(), rect(104.0, 88.0, 240.0, 114.0)),
            ]
        );
    }

    /// Two equal spaces put something into the middle, on whole pixels.
    #[test]
    fn centred() {
        let element = row([space().grow(), button("OK", ()).width(77.0), space().grow()]);
        let (places, _) = run(element, 0.0, 0.0);

        assert_eq!(places[0].1.min, pos2(72.0, 20.0));
        assert_eq!(places[0].1.size(), vec2(77.0, 26.0));
    }

    /// Components answer with the message they were given.
    #[test]
    fn messages() {
        let element = || {
            column([
                button("OK", "ok"),
                check_box("Case", true, |checked| if checked { "on" } else { "off" }),
                canvas(|_, rect| rect.contains(pos2(10.0, 119.0)).then_some("canvas")).grow(),
            ])
        };

        assert_eq!(run(element(), 12.0, 22.0).1, ["ok", "canvas"]);
        assert_eq!(run(element(), 12.0, 50.0).1, ["off", "canvas"]);
    }
}
