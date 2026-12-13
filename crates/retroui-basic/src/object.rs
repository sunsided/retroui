//! Forms and controls: what they are made of and what can happen to them.

use std::{collections::BTreeMap, rc::Rc};

use serde::{Deserialize, Serialize};

use crate::{Fault, Kind, Value};

/// No position or size is larger than this many pixels.
const MAX_SIZE: f64 = 10_000.0;

/// What kind of object something is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Class {
    /// A window.
    Form,
    /// A text that only the program changes.
    Label,
    /// A field or editor for a text.
    TextBox,
    /// A button.
    CommandButton,
    /// A box to check.
    CheckBox,
    /// A list of lines, one of which can be selected.
    ListBox,
    /// Something invisible that makes an event again and again.
    Timer,
}

/// Something about an object that has a value.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Property {
    /// Where the text of a label is: 0 for left, 1 for right, 2 for centred.
    Alignment,
    /// Colour behind everything, see `RGB`.
    BackColor,
    /// The border: 0 or 1 for a label. For a form, 1 is a fixed size, 2 a variable one and 3 a dialog.
    BorderStyle,
    /// The text that the user cannot change.
    Caption,
    /// Whether it reacts to the user.
    Enabled,
    /// Colour of the text.
    ForeColor,
    /// Height in pixels, without the frame of a window.
    Height,
    /// Milliseconds between two events of a timer, or 0 for none.
    Interval,
    /// Distance to the left side of the form.
    Left,
    /// Number of lines in a list.
    ListCount,
    /// The selected line of a list, starting with 0, or -1.
    ListIndex,
    /// Whether a text can have several lines.
    MultiLine,
    /// Anything the program wants to keep here.
    Tag,
    /// The text that the user can change, or the selected line of a list.
    Text,
    /// Distance to the top of the form.
    Top,
    /// Whether a box is checked.
    Value,
    /// Whether it is there for the user.
    Visible,
    /// Width in pixels, without the frame of a window.
    Width,
}

/// Something that happens to an object.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Event {
    /// The text is another one now.
    Change,
    /// It was clicked, or another line was selected.
    Click,
    /// It was clicked twice.
    DblClick,
    /// The form is about to appear.
    Load,
    /// The form has another size.
    Resize,
    /// The time is over.
    Timer,
    /// The form is about to close.
    Unload,
}

/// Something an object can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Method {
    /// Add a line to a list.
    AddItem,
    /// Remove all lines of a list.
    Clear,
    /// Make a form invisible.
    Hide,
    /// Remove a line of a list.
    RemoveItem,
    /// Make a form visible.
    Show,
}

/// A form or a control, as it is at the moment.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Object {
    /// What it is.
    pub class: Class,
    /// All values that are not the usual ones.
    values: BTreeMap<Property, Value>,
    /// The lines of a list.
    pub lines: Vec<Rc<str>>,
}

impl Class {
    /// All of them with their names.
    const NAMES: [(Self, &'static str); 7] = [
        (Self::Form, "Form"),
        (Self::Label, "Label"),
        (Self::TextBox, "TextBox"),
        (Self::CommandButton, "CommandButton"),
        (Self::CheckBox, "CheckBox"),
        (Self::ListBox, "ListBox"),
        (Self::Timer, "Timer"),
    ];

    /// The class with this name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let mut names = Self::NAMES.iter();

        names
            .find(|(_, known)| known.eq_ignore_ascii_case(name))
            .map(|(class, _)| *class)
    }

    /// Its name.
    #[must_use]
    pub fn name(self) -> &'static str {
        let mut names = Self::NAMES.iter();

        names
            .find(|(class, _)| *class == self)
            .map_or("", |(_, name)| name)
    }

    /// All classes of controls.
    pub fn controls() -> impl Iterator<Item = Self> {
        let classes = Self::NAMES.iter().map(|(class, _)| *class);

        classes.filter(|class| *class != Self::Form)
    }

    /// The properties that such an object has.
    #[must_use]
    pub const fn properties(self) -> &'static [Property] {
        use Property as P;

        match self {
            Self::Form => &[
                P::BackColor,
                P::BorderStyle,
                P::Caption,
                P::Height,
                P::Tag,
                P::Width,
            ],
            Self::Label => &[
                P::Alignment,
                P::BackColor,
                P::BorderStyle,
                P::Caption,
                P::Enabled,
                P::ForeColor,
                P::Height,
                P::Left,
                P::Tag,
                P::Top,
                P::Visible,
                P::Width,
            ],
            Self::TextBox => &[
                P::Enabled,
                P::Height,
                P::Left,
                P::MultiLine,
                P::Tag,
                P::Text,
                P::Top,
                P::Visible,
                P::Width,
            ],
            Self::CommandButton => &[
                P::Caption,
                P::Enabled,
                P::Height,
                P::Left,
                P::Tag,
                P::Top,
                P::Visible,
                P::Width,
            ],
            Self::CheckBox => &[
                P::Caption,
                P::Enabled,
                P::Height,
                P::Left,
                P::Tag,
                P::Top,
                P::Value,
                P::Visible,
                P::Width,
            ],
            Self::ListBox => &[
                P::Enabled,
                P::Height,
                P::Left,
                P::ListCount,
                P::ListIndex,
                P::Tag,
                P::Text,
                P::Top,
                P::Visible,
                P::Width,
            ],
            Self::Timer => &[P::Enabled, P::Interval, P::Left, P::Tag, P::Top],
        }
    }

    /// The property that the name of an object alone stands for.
    #[must_use]
    pub const fn main_property(self) -> Option<Property> {
        match self {
            Self::Form | Self::CommandButton => None,
            Self::Label => Some(Property::Caption),
            Self::TextBox | Self::ListBox => Some(Property::Text),
            Self::CheckBox => Some(Property::Value),
            Self::Timer => Some(Property::Enabled),
        }
    }

    /// The events that such an object has.
    #[must_use]
    pub const fn events(self) -> &'static [Event] {
        match self {
            Self::Form => &[
                Event::Click,
                Event::DblClick,
                Event::Load,
                Event::Resize,
                Event::Unload,
            ],
            Self::Label | Self::ListBox => &[Event::Click, Event::DblClick],
            Self::TextBox => &[Event::Change],
            Self::CommandButton | Self::CheckBox => &[Event::Click],
            Self::Timer => &[Event::Timer],
        }
    }

    /// The event that most programs want to handle.
    #[must_use]
    pub fn main_event(self) -> Event {
        match self {
            Self::Form => Event::Load,
            _ => self.events()[0],
        }
    }

    /// The methods that such an object has.
    #[must_use]
    pub const fn methods(self) -> &'static [Method] {
        match self {
            Self::Form => &[Method::Hide, Method::Show],
            Self::ListBox => &[Method::AddItem, Method::Clear, Method::RemoveItem],
            _ => &[],
        }
    }

    /// Width and height unless something else is known.
    const fn size(self) -> (f32, f32) {
        match self {
            Self::Form => (320.0, 200.0),
            Self::Label => (80.0, 16.0),
            Self::TextBox => (120.0, 22.0),
            Self::CommandButton => (80.0, 26.0),
            Self::CheckBox => (120.0, 18.0),
            Self::ListBox => (120.0, 80.0),
            Self::Timer => (0.0, 0.0),
        }
    }
}

impl Property {
    /// All of them with their names, and the type of their values.
    const NAMES: [(Self, &'static str, Kind); 18] = [
        (Self::Alignment, "Alignment", Kind::Integer),
        (Self::BackColor, "BackColor", Kind::Long),
        (Self::BorderStyle, "BorderStyle", Kind::Integer),
        (Self::Caption, "Caption", Kind::Text),
        (Self::Enabled, "Enabled", Kind::Integer),
        (Self::ForeColor, "ForeColor", Kind::Long),
        (Self::Height, "Height", Kind::Single),
        (Self::Interval, "Interval", Kind::Long),
        (Self::Left, "Left", Kind::Single),
        (Self::ListCount, "ListCount", Kind::Integer),
        (Self::ListIndex, "ListIndex", Kind::Integer),
        (Self::MultiLine, "MultiLine", Kind::Integer),
        (Self::Tag, "Tag", Kind::Text),
        (Self::Text, "Text", Kind::Text),
        (Self::Top, "Top", Kind::Single),
        (Self::Value, "Value", Kind::Integer),
        (Self::Visible, "Visible", Kind::Integer),
        (Self::Width, "Width", Kind::Single),
    ];

    /// The property with this name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let mut names = Self::NAMES.iter();

        names
            .find(|(_, known, _)| known.eq_ignore_ascii_case(name))
            .map(|(property, ..)| *property)
    }

    /// Its name.
    #[must_use]
    pub fn name(self) -> &'static str {
        let mut names = Self::NAMES.iter();

        names
            .find(|(property, ..)| *property == self)
            .map_or("", |(_, name, _)| name)
    }

    /// Whether it is either true or false.
    #[must_use]
    pub const fn is_flag(self) -> bool {
        matches!(self, Self::Enabled | Self::MultiLine | Self::Visible)
    }

    /// Whether it is a colour.
    #[must_use]
    pub const fn is_color(self) -> bool {
        matches!(self, Self::BackColor | Self::ForeColor)
    }

    /// The type of its values.
    #[must_use]
    pub fn kind(self) -> Kind {
        let mut names = Self::NAMES.iter();
        let found = names.find(|(property, ..)| *property == self);

        found.map_or(Kind::Integer, |(.., kind)| *kind)
    }

    /// Whether it follows from others, so that nothing can change it.
    #[must_use]
    pub const fn is_computed(self, class: Class) -> bool {
        matches!(
            (class, self),
            (_, Self::ListCount) | (Class::ListBox, Self::Text)
        )
    }

    /// Whether it can be chosen while a form is designed.
    #[must_use]
    pub const fn is_designed(self, class: Class) -> bool {
        !self.is_computed(class) && !matches!(self, Self::ListIndex)
    }

    /// Whether it stays as the form was designed.
    #[must_use]
    pub const fn is_fixed(self) -> bool {
        matches!(self, Self::BorderStyle | Self::MultiLine)
    }
}

impl Event {
    /// How many whole numbers its procedure can have as parameters.
    #[must_use]
    pub const fn parameters(self) -> usize {
        match self {
            Self::Unload => 1,
            _ => 0,
        }
    }

    /// All of them with their names.
    const NAMES: [(Self, &'static str); 7] = [
        (Self::Change, "Change"),
        (Self::Click, "Click"),
        (Self::DblClick, "DblClick"),
        (Self::Load, "Load"),
        (Self::Resize, "Resize"),
        (Self::Timer, "Timer"),
        (Self::Unload, "Unload"),
    ];

    /// The event with this name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let mut names = Self::NAMES.iter();

        names
            .find(|(_, known)| known.eq_ignore_ascii_case(name))
            .map(|(event, _)| *event)
    }

    /// Its name.
    #[must_use]
    pub fn name(self) -> &'static str {
        let mut names = Self::NAMES.iter();

        names
            .find(|(event, _)| *event == self)
            .map_or("", |(_, name)| name)
    }
}

impl Method {
    /// The method with this name.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "additem" => Self::AddItem,
            "clear" => Self::Clear,
            "hide" => Self::Hide,
            "removeitem" => Self::RemoveItem,
            "show" => Self::Show,
            _ => return None,
        })
    }
}

impl Object {
    /// An object with the usual values.
    #[must_use]
    pub const fn new(class: Class) -> Self {
        Self {
            class,
            values: BTreeMap::new(),
            lines: Vec::new(),
        }
    }

    /// The value of a property.
    #[must_use]
    pub fn get(&self, property: Property) -> Value {
        match (self.class, property) {
            (_, Property::ListCount) => {
                Value::Integer(i16::try_from(self.lines.len()).unwrap_or(i16::MAX))
            }
            (Class::ListBox, Property::Text) => {
                let line = self.selected().and_then(|index| self.lines.get(index));
                Value::Text(line.cloned().unwrap_or_default())
            }
            _ => match self.values.get(&property) {
                Some(value) => value.clone(),
                None => self.usual(property),
            },
        }
    }

    /// The properties that the file of a form has to mention, because they are not as usual.
    pub fn changed(&self) -> impl Iterator<Item = Property> {
        let properties = self.class.properties().iter().copied();

        properties.filter(|property| {
            property.is_designed(self.class) && self.get(*property) != self.usual(*property)
        })
    }

    /// The value of a property as long as nothing has changed it.
    fn usual(&self, property: Property) -> Value {
        let (width, height) = self.class.size();

        match property {
            Property::BackColor => Value::Long(0x00FF_FFFF),
            Property::BorderStyle if self.class == Class::Form => Value::Integer(2),
            Property::Enabled | Property::Visible => Value::flag(true),
            Property::Height => Value::Single(height),
            Property::ListIndex => Value::Integer(-1),
            Property::Width => Value::Single(width),
            _ => property.kind().initial(),
        }
    }

    /// Changes a property. Returns whether the value was another one before.
    ///
    /// # Errors
    /// - [`Fault::INVALID_PROPERTY`] if it cannot have this value.
    /// - The faults of [`Value::convert`].
    pub fn set(&mut self, property: Property, value: Value) -> Result<bool, Fault> {
        let value = self.checked(property, value.convert(property.kind())?)?;
        let is_new = self.get(property) != value;
        if is_new {
            self.values.insert(property, value);
        }

        Ok(is_new)
    }

    /// A value as the property keeps it.
    fn checked(&self, property: Property, value: Value) -> Result<Value, Fault> {
        if let Value::Text(text) = &value {
            // Lines end with a single character here.
            return Ok(if text.contains('\r') {
                Value::Text(text.replace('\r', "").into())
            } else {
                value
            });
        }

        let number = value.to_double()?;
        let range = match property {
            flag if flag.is_flag() => return Ok(Value::flag(number != 0.0)),
            Property::Alignment | Property::Value => 0.0..=2.0,
            Property::BackColor | Property::ForeColor => 0.0..=f64::from(0x00FF_FFFF),
            Property::BorderStyle if self.class == Class::Form => 1.0..=3.0,
            Property::BorderStyle => 0.0..=1.0,
            Property::Height | Property::Width => 0.0..=MAX_SIZE,
            Property::Interval => 0.0..=65535.0,
            Property::ListIndex => -1.0..=self.get(Property::ListCount).to_double()? - 1.0,
            _ => -MAX_SIZE..=MAX_SIZE,
        };

        if range.contains(&number) {
            Ok(value)
        } else {
            Err(Fault::INVALID_PROPERTY)
        }
    }

    /// The text of a property, or an empty one if it is a number.
    #[must_use]
    pub fn text(&self, property: Property) -> Rc<str> {
        self.get(property).to_text().unwrap_or_default()
    }

    /// The number of a property, or 0 if it is a text.
    #[must_use]
    pub fn number(&self, property: Property) -> f32 {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "properties are small numbers"
        )]
        let number = self.get(property).to_double().unwrap_or(0.0) as f32;

        number
    }

    /// Whether a property is neither 0 nor a text.
    #[must_use]
    pub fn is(&self, property: Property) -> bool {
        self.get(property).is_true().unwrap_or(false)
    }

    /// The selected line of a list.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        let index = self.get(Property::ListIndex).to_long().ok()?;

        usize::try_from(index).ok()
    }

    /// Selects a line without checking it.
    pub(crate) fn select(&mut self, line: Option<usize>) {
        let index = line.and_then(|index| i16::try_from(index).ok());
        let value = Value::Integer(index.unwrap_or(-1));
        self.values.insert(Property::ListIndex, value);
    }
}
