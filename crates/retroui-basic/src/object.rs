//! Forms and controls: what they are made of and what can happen to them.

mod mark;
mod properties;

pub use mark::Mark;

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
    /// One of several buttons of which only one is chosen: those on the same form or frame.
    OptionButton,
    /// A group of other controls, which move with it.
    Frame,
    /// A text with a list to choose from.
    ComboBox,
    /// A horizontal scroll bar.
    HScrollBar,
    /// A vertical scroll bar.
    VScrollBar,
    /// A title in the menu bar, or an entry below one.
    Menu,
    /// An area to draw on, which can contain other controls.
    PictureBox,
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
    /// The text that the user cannot change. A menu entry with `-` is a line between others.
    Caption,
    /// Whether a menu entry has a check mark.
    Checked,
    /// Where the next figure begins, counted from the left.
    CurrentX,
    /// The same from the top.
    CurrentY,
    /// How thick lines are drawn, in pixels.
    DrawWidth,
    /// Whether it reacts to the user.
    Enabled,
    /// What circles and boxes are filled with.
    FillColor,
    /// Whether they are: 0 if so, or 1.
    FillStyle,
    /// Colour of the text, and of figures without another one.
    ForeColor,
    /// Height in pixels, without the frame of a window.
    Height,
    /// The number of a control in an array of controls with the same name, or -1 if it is on its own.
    Index,
    /// Milliseconds between two events of a timer, or 0 for none.
    Interval,
    /// How much a click between arrow and thumb changes a scroll bar.
    LargeChange,
    /// Distance to the left side of the form or frame.
    Left,
    /// Number of lines in a list.
    ListCount,
    /// The selected line of a list, starting with 0, or -1.
    ListIndex,
    /// The value of a scroll bar at its right or lower end.
    Max,
    /// The value of a scroll bar at its left or upper end.
    Min,
    /// Whether a text can have several lines.
    MultiLine,
    /// How much an arrow changes a scroll bar.
    SmallChange,
    /// What the list of a combo box looks like: it opens if it is 0 or 2, and is always there if it is 1.
    /// With 2, only its lines can be chosen.
    Style,
    /// Anything the program wants to keep here.
    Tag,
    /// The text that the user can change, or the selected line of a list.
    Text,
    /// Distance to the top of the form or frame.
    Top,
    /// Whether a box is checked or an option is chosen, or the place of a scroll bar.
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
    /// A key went down while the form is active.
    KeyDown,
    /// A character was typed while the form is active.
    KeyPress,
    /// The form is about to appear.
    Load,
    /// The button of the mouse went down.
    MouseDown,
    /// The mouse has moved, above it or since the button went down there.
    MouseMove,
    /// The button that went down there is up again.
    MouseUp,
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
    /// Remove everything that was drawn.
    Cls,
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
    /// The frame or menu that contains it, or 0 for the form itself. This counts the objects of the form from
    /// there on, and is less than its own number.
    pub parent: u32,
    /// All values that are not the usual ones.
    values: BTreeMap<Property, Value>,
    /// The lines of a list.
    pub lines: Vec<Rc<str>>,
    /// What the program has drawn on it, from back to front.
    #[serde(skip)]
    pub marks: Vec<Mark>,
}

impl Class {
    /// All of them with their names.
    const NAMES: [(Self, &'static str); 14] = [
        (Self::Form, "Form"),
        (Self::Label, "Label"),
        (Self::TextBox, "TextBox"),
        (Self::CommandButton, "CommandButton"),
        (Self::CheckBox, "CheckBox"),
        (Self::ListBox, "ListBox"),
        (Self::OptionButton, "OptionButton"),
        (Self::Frame, "Frame"),
        (Self::ComboBox, "ComboBox"),
        (Self::HScrollBar, "HScrollBar"),
        (Self::VScrollBar, "VScrollBar"),
        (Self::PictureBox, "PictureBox"),
        (Self::Timer, "Timer"),
        (Self::Menu, "Menu"),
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

    /// Whether it is a window or an area with other controls on it.
    #[must_use]
    pub const fn is_container(self) -> bool {
        matches!(self, Self::Form | Self::Frame | Self::PictureBox)
    }

    /// Whether programs can draw on it.
    #[must_use]
    pub const fn is_canvas(self) -> bool {
        matches!(self, Self::Form | Self::PictureBox)
    }

    /// Whether it can contain a control of another kind.
    #[must_use]
    pub fn can_contain(self, control: Self) -> bool {
        match control {
            Self::Form => false,
            Self::Menu => matches!(self, Self::Form | Self::Menu),
            _ => self.is_container(),
        }
    }

    /// Whether it has a place on its form, even if only the designer shows it.
    #[must_use]
    pub const fn has_place(self) -> bool {
        !matches!(self, Self::Menu)
    }

    /// The properties that such an object has.
    #[must_use]
    pub const fn properties(self) -> &'static [Property] {
        match self {
            Self::Form => properties::FORM,
            Self::Label => properties::LABEL,
            Self::TextBox => properties::TEXT_BOX,
            Self::CommandButton => properties::BUTTON,
            Self::CheckBox | Self::OptionButton => properties::CHECK_BOX,
            Self::ListBox => properties::LIST_BOX,
            Self::Frame => properties::FRAME,
            Self::ComboBox => properties::COMBO_BOX,
            Self::HScrollBar | Self::VScrollBar => properties::SCROLL_BAR,
            Self::Timer => properties::TIMER,
            Self::Menu => properties::MENU,
            Self::PictureBox => properties::PICTURE_BOX,
        }
    }

    /// The property that the name of an object alone stands for.
    #[must_use]
    pub const fn main_property(self) -> Option<Property> {
        match self {
            Self::Form | Self::CommandButton | Self::Menu | Self::PictureBox => None,
            Self::Label | Self::Frame => Some(Property::Caption),
            Self::TextBox | Self::ListBox | Self::ComboBox => Some(Property::Text),
            Self::CheckBox | Self::OptionButton | Self::HScrollBar | Self::VScrollBar => {
                Some(Property::Value)
            }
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
                Event::KeyDown,
                Event::KeyPress,
                Event::Load,
                Event::MouseDown,
                Event::MouseMove,
                Event::MouseUp,
                Event::Resize,
                Event::Unload,
            ],
            Self::Label | Self::ListBox | Self::OptionButton | Self::Frame => {
                &[Event::Click, Event::DblClick]
            }
            Self::TextBox | Self::HScrollBar | Self::VScrollBar => &[Event::Change],
            Self::ComboBox => &[Event::Change, Event::Click],
            Self::CommandButton | Self::CheckBox | Self::Menu => &[Event::Click],
            Self::PictureBox => &[
                Event::Click,
                Event::DblClick,
                Event::MouseDown,
                Event::MouseMove,
                Event::MouseUp,
            ],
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
            Self::Form => &[Method::Cls, Method::Hide, Method::Show],
            Self::PictureBox => &[Method::Cls],
            Self::ListBox | Self::ComboBox => &[Method::AddItem, Method::Clear, Method::RemoveItem],
            _ => &[],
        }
    }

    /// Width and height unless something else is known.
    const fn size(self) -> (f32, f32) {
        match self {
            Self::Form => (320.0, 200.0),
            Self::Label => (80.0, 16.0),
            Self::TextBox | Self::ComboBox => (120.0, 22.0),
            Self::CommandButton => (80.0, 26.0),
            Self::CheckBox | Self::OptionButton => (120.0, 18.0),
            Self::Frame | Self::PictureBox => (160.0, 100.0),
            Self::HScrollBar => (120.0, 17.0),
            Self::VScrollBar => (17.0, 120.0),
            Self::ListBox => (120.0, 80.0),
            Self::Timer | Self::Menu => (0.0, 0.0),
        }
    }
}

impl Property {
    /// All of them with their names, and the type of their values.
    const NAMES: [(Self, &'static str, Kind); 30] = [
        (Self::Alignment, "Alignment", Kind::Integer),
        (Self::BackColor, "BackColor", Kind::Long),
        (Self::BorderStyle, "BorderStyle", Kind::Integer),
        (Self::Caption, "Caption", Kind::Text),
        (Self::Checked, "Checked", Kind::Integer),
        (Self::CurrentX, "CurrentX", Kind::Single),
        (Self::CurrentY, "CurrentY", Kind::Single),
        (Self::DrawWidth, "DrawWidth", Kind::Integer),
        (Self::Enabled, "Enabled", Kind::Integer),
        (Self::FillColor, "FillColor", Kind::Long),
        (Self::FillStyle, "FillStyle", Kind::Integer),
        (Self::ForeColor, "ForeColor", Kind::Long),
        (Self::Height, "Height", Kind::Single),
        (Self::Index, "Index", Kind::Integer),
        (Self::Interval, "Interval", Kind::Long),
        (Self::LargeChange, "LargeChange", Kind::Integer),
        (Self::Left, "Left", Kind::Single),
        (Self::ListCount, "ListCount", Kind::Integer),
        (Self::ListIndex, "ListIndex", Kind::Integer),
        (Self::Max, "Max", Kind::Integer),
        (Self::Min, "Min", Kind::Integer),
        (Self::MultiLine, "MultiLine", Kind::Integer),
        (Self::SmallChange, "SmallChange", Kind::Integer),
        (Self::Style, "Style", Kind::Integer),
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
        matches!(
            self,
            Self::Checked | Self::Enabled | Self::MultiLine | Self::Visible
        )
    }

    /// Whether it is a colour.
    #[must_use]
    pub const fn is_color(self) -> bool {
        matches!(self, Self::BackColor | Self::FillColor | Self::ForeColor)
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
        !self.is_computed(class)
            && !matches!(self, Self::CurrentX | Self::CurrentY | Self::ListIndex)
    }

    /// Whether it stays as the form was designed.
    #[must_use]
    pub const fn is_fixed(self) -> bool {
        matches!(
            self,
            Self::BorderStyle | Self::Index | Self::MultiLine | Self::Style
        )
    }
}

impl Event {
    /// The whole numbers that its procedure can have as parameters.
    #[must_use]
    pub const fn parameters(self) -> &'static [&'static str] {
        match self {
            Self::KeyDown => &["KeyCode", "Shift"],
            Self::KeyPress => &["KeyAscii"],
            Self::MouseDown | Self::MouseMove | Self::MouseUp => &["Button", "Shift", "X", "Y"],
            Self::Unload => &["Cancel"],
            _ => &[],
        }
    }

    /// Whether only forms have it.
    #[must_use]
    pub const fn is_of_form(self) -> bool {
        matches!(
            self,
            Self::KeyDown | Self::KeyPress | Self::Load | Self::Resize | Self::Unload
        )
    }

    /// All of them with their names.
    const NAMES: [(Self, &'static str); 12] = [
        (Self::Change, "Change"),
        (Self::Click, "Click"),
        (Self::DblClick, "DblClick"),
        (Self::KeyDown, "KeyDown"),
        (Self::KeyPress, "KeyPress"),
        (Self::Load, "Load"),
        (Self::MouseDown, "MouseDown"),
        (Self::MouseMove, "MouseMove"),
        (Self::MouseUp, "MouseUp"),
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
            "cls" => Self::Cls,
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
            parent: 0,
            values: BTreeMap::new(),
            lines: Vec::new(),
            marks: Vec::new(),
        }
    }

    /// The value of a property.
    #[must_use]
    pub fn get(&self, property: Property) -> Value {
        match (self.class, property) {
            (_, Property::ListCount) => {
                Value::Integer(i16::try_from(self.lines.len()).unwrap_or(i16::MAX))
            }
            (Class::ListBox | Class::ComboBox, Property::Text) if self.has_fixed_text() => {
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
            Property::BorderStyle if self.class == Class::PictureBox => Value::Integer(1),
            Property::DrawWidth
            | Property::FillStyle
            | Property::LargeChange
            | Property::SmallChange => Value::Integer(1),
            Property::Index | Property::ListIndex => Value::Integer(-1),
            Property::Max => Value::Integer(i16::MAX),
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
        if self.get(property) == value {
            return Ok(false);
        }
        self.values.insert(property, value);
        self.adapt(property);

        Ok(true)
    }

    /// Changes what follows from a property that has another value now.
    fn adapt(&mut self, property: Property) {
        match (self.class, property) {
            (Class::ComboBox, Property::ListIndex) => {
                let line = self.selected().and_then(|index| self.lines.get(index));
                if let Some(text) = line.cloned() {
                    self.values.insert(Property::Text, Value::Text(text));
                }
            }
            (Class::ComboBox, Property::Text) => self.select(None),
            (Class::HScrollBar | Class::VScrollBar, Property::Min | Property::Max) => {
                let [first, last] = self.range();
                let value = self.number(Property::Value).clamp(first, last);
                self.values.insert(
                    Property::Value,
                    Value::Single(value)
                        .convert(Kind::Integer)
                        .unwrap_or(Value::Integer(0)),
                );
            }
            _ => {}
        }
    }

    /// The least and the greatest value of a scroll bar, which can be at either end.
    fn range(&self) -> [f32; 2] {
        let ends = [Property::Min, Property::Max].map(|end| self.number(end));

        [ends[0].min(ends[1]), ends[0].max(ends[1])]
    }

    /// Whether the text is that of the selected line.
    #[must_use]
    pub fn has_fixed_text(&self) -> bool {
        self.class == Class::ListBox
            || (self.class == Class::ComboBox
                && self.values.get(&Property::Style) == Some(&Value::Integer(2)))
    }

    /// A value as the property keeps it.
    fn checked(&self, property: Property, value: Value) -> Result<Value, Fault> {
        if let Value::Text(text) = &value {
            if property == Property::Text && self.has_fixed_text() {
                return Err(Fault::INVALID_PROPERTY);
            }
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
            Property::Value if self.class == Class::OptionButton => {
                return Ok(Value::flag(number != 0.0));
            }
            Property::Value if self.class != Class::CheckBox => {
                let [first, last] = self.range();
                f64::from(first)..=f64::from(last)
            }
            Property::Alignment | Property::Style | Property::Value => 0.0..=2.0,
            Property::DrawWidth | Property::LargeChange | Property::SmallChange => {
                1.0..=f64::from(i16::MAX)
            }
            Property::Max | Property::Min => f64::from(i16::MIN)..=f64::from(i16::MAX),
            color if color.is_color() => 0.0..=f64::from(0x00FF_FFFF),
            Property::BorderStyle if self.class == Class::Form => 1.0..=3.0,
            Property::BorderStyle | Property::FillStyle => 0.0..=1.0,
            Property::Height | Property::Width => 0.0..=MAX_SIZE,
            Property::Index => -1.0..=f64::from(i16::MAX),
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
