//! What the designer and the hosts want to know about objects.

use crate::{
    Fault, Object, Value,
    object::{Class, Event, Property},
};

/// The toolbox offers all controls, and each of them has a size that can be seen.
#[test]
fn toolbox() {
    let controls: Vec<_> = Class::controls().collect();
    assert_eq!(controls.len(), 13);
    assert!(!controls.contains(&Class::Form));

    for class in controls {
        let object = Object::new(class);
        let is_visible = [Property::Width, Property::Height]
            .iter()
            .all(|property| object.number(*property) >= 16.0);
        assert_eq!(is_visible, !matches!(class, Class::Timer | Class::Menu));
        assert_eq!(class.has_place(), class != Class::Menu);
        assert_eq!(Class::named(&class.name().to_uppercase()), Some(class));
    }

    let bars = [Class::HScrollBar, Class::VScrollBar].map(|class| {
        let bar = Object::new(class);
        bar.number(Property::Width) > bar.number(Property::Height)
    });
    assert_eq!(bars, [true, false]);
}

/// Controls only are where they can be drawn.
#[test]
fn containers() {
    for class in Class::controls() {
        let is_container = matches!(class, Class::Frame | Class::PictureBox);
        assert_eq!(class.can_contain(Class::Label), is_container);
        assert_eq!(class.can_contain(Class::Menu), class == Class::Menu);
        assert!(Class::Form.can_contain(class));
        assert!(!class.can_contain(Class::Form));
    }
}

/// The designer names events, knows their parameters, and begins with the most useful one.
#[test]
fn events() {
    assert_eq!(Class::Form.main_event(), Event::Load);
    assert_eq!(Class::ComboBox.main_event(), Event::Change);
    for event in Class::Form.events() {
        assert_eq!(Event::named(&event.name().to_lowercase()), Some(*event));
        let is_shared = Class::PictureBox.events().contains(event);
        assert_eq!(event.is_of_form(), !is_shared, "{event:?}");
    }

    assert_eq!(Event::KeyDown.parameters(), ["KeyCode", "Shift"]);
    assert_eq!(Event::KeyPress.parameters(), ["KeyAscii"]);
    assert_eq!(Event::Click.parameters(), [""; 0]);
}

/// Only what the user can choose is in the list of properties.
#[test]
fn designed_properties() {
    for (class, property, expected) in [
        (Class::ListBox, Property::Text, false),
        (Class::TextBox, Property::Text, true),
        (Class::ListBox, Property::ListIndex, false),
        (Class::ListBox, Property::ListCount, false),
        (Class::Form, Property::CurrentX, false),
        (Class::Form, Property::Caption, true),
    ] {
        assert_eq!(property.is_designed(class), expected, "{class:?}");
    }
}

/// The values of new objects, as far as they are not just zero.
#[test]
fn usual_values() {
    for (class, property, expected) in [
        (Class::Form, Property::BorderStyle, 2.0),
        (Class::PictureBox, Property::BorderStyle, 1.0),
        (Class::Label, Property::BorderStyle, 0.0),
        (Class::HScrollBar, Property::Max, 32767.0),
        (Class::HScrollBar, Property::Min, 0.0),
        (Class::HScrollBar, Property::SmallChange, 1.0),
        (Class::Label, Property::Index, -1.0),
        (Class::Label, Property::Enabled, -1.0),
    ] {
        let found = Object::new(class).number(property);
        assert!((found - expected).abs() < 0.1, "{class:?} has {found}");
    }
}

/// Each property takes its least and its greatest value, but nothing beyond.
#[test]
fn limits() {
    for (class, property, least, greatest) in [
        (Class::Form, Property::BorderStyle, 1, 3),
        (Class::Label, Property::BorderStyle, 0, 1),
        (Class::Form, Property::FillStyle, 0, 1),
        (Class::Form, Property::DrawWidth, 1, 32767),
        (Class::Form, Property::BackColor, 0, 0x00FF_FFFF),
        (Class::Label, Property::Alignment, 0, 2),
        (Class::Label, Property::Index, -1, 32767),
        (Class::CheckBox, Property::Value, 0, 2),
        (Class::Timer, Property::Interval, 0, 65535),
        (Class::VScrollBar, Property::Max, -32768, 32767),
        (Class::VScrollBar, Property::Value, 0, 32767),
        (Class::ListBox, Property::ListIndex, -1, -1),
    ] {
        let mut object = Object::new(class);
        for value in [least, greatest] {
            let result = object.set(property, Value::Long(value));
            assert!(result.is_ok(), "{property:?} = {value}");
        }
        for value in [least - 1, greatest + 1] {
            let result = object.set(property, Value::Long(value));
            let is_refused = matches!(result, Err(Fault::INVALID_PROPERTY | Fault::OVERFLOW));
            assert!(is_refused, "{property:?} = {value}");
        }
    }
}

/// Every error has a description of its own.
#[test]
fn descriptions() {
    let unknown = Fault(1).message();
    let mut descriptions: Vec<_> = (2..=500)
        .map(|number| Fault(number).message())
        .filter(|text| *text != unknown)
        .collect();
    let count = descriptions.len();
    descriptions.sort_unstable();
    descriptions.dedup();

    assert_eq!((count, descriptions.len()), (26, 26));
}
