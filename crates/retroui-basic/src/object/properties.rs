//! The properties of each kind of object, in alphabetical order.

use super::Property as P;

/// Those of a form.
pub const FORM: &[P] = &[
    P::BackColor,
    P::BorderStyle,
    P::Caption,
    P::CurrentX,
    P::CurrentY,
    P::DrawWidth,
    P::FillColor,
    P::FillStyle,
    P::ForeColor,
    P::Height,
    P::Tag,
    P::Width,
];

/// Those of a label.
pub const LABEL: &[P] = &[
    P::Alignment,
    P::BackColor,
    P::BorderStyle,
    P::Caption,
    P::Enabled,
    P::ForeColor,
    P::Height,
    P::Index,
    P::Left,
    P::Tag,
    P::Top,
    P::Visible,
    P::Width,
];

/// Those of a text box.
pub const TEXT_BOX: &[P] = &[
    P::Enabled,
    P::Height,
    P::Index,
    P::Left,
    P::MultiLine,
    P::Tag,
    P::Text,
    P::Top,
    P::Visible,
    P::Width,
];

/// Those of a command button.
pub const BUTTON: &[P] = &[
    P::Caption,
    P::Enabled,
    P::Height,
    P::Index,
    P::Left,
    P::Tag,
    P::Top,
    P::Visible,
    P::Width,
];

/// Those of a check box or an option button.
pub const CHECK_BOX: &[P] = &[
    P::Caption,
    P::Enabled,
    P::Height,
    P::Index,
    P::Left,
    P::Tag,
    P::Top,
    P::Value,
    P::Visible,
    P::Width,
];

/// Those of a list box.
pub const LIST_BOX: &[P] = &[
    P::Enabled,
    P::Height,
    P::Index,
    P::Left,
    P::ListCount,
    P::ListIndex,
    P::Tag,
    P::Text,
    P::Top,
    P::Visible,
    P::Width,
];

/// Those of a frame.
pub const FRAME: &[P] = &[
    P::BackColor,
    P::Caption,
    P::Enabled,
    P::ForeColor,
    P::Height,
    P::Index,
    P::Left,
    P::Tag,
    P::Top,
    P::Visible,
    P::Width,
];

/// Those of a combo box.
pub const COMBO_BOX: &[P] = &[
    P::Enabled,
    P::Height,
    P::Index,
    P::Left,
    P::ListCount,
    P::ListIndex,
    P::Style,
    P::Tag,
    P::Text,
    P::Top,
    P::Visible,
    P::Width,
];

/// Those of a scroll bar.
pub const SCROLL_BAR: &[P] = &[
    P::Enabled,
    P::Height,
    P::Index,
    P::LargeChange,
    P::Left,
    P::Max,
    P::Min,
    P::SmallChange,
    P::Tag,
    P::Top,
    P::Value,
    P::Visible,
    P::Width,
];

/// Those of a timer.
pub const TIMER: &[P] = &[P::Enabled, P::Index, P::Interval, P::Left, P::Tag, P::Top];

/// Those of a picture box.
pub const PICTURE_BOX: &[P] = &[
    P::BackColor,
    P::BorderStyle,
    P::CurrentX,
    P::CurrentY,
    P::DrawWidth,
    P::Enabled,
    P::FillColor,
    P::FillStyle,
    P::ForeColor,
    P::Height,
    P::Index,
    P::Left,
    P::Tag,
    P::Top,
    P::Visible,
    P::Width,
];

/// Those of a menu.
pub const MENU: &[P] = &[
    P::Caption,
    P::Checked,
    P::Enabled,
    P::Index,
    P::Tag,
    P::Visible,
];
