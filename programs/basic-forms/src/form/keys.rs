//! The keyboard, as forms see it.

use retroui_app::{self as app, Key, Modifiers, Ui};
use retroui_basic::{Machine, object::Event};

/// Tells the form about all keys. Text fields on it get them as well.
pub fn pass_on(machine: &mut Machine, form: u32, ui: &mut Ui) {
    // Asking for the keys takes time.
    if !machine.handles(form, Event::KeyDown) && !machine.handles(form, Event::KeyPress) {
        return;
    }

    for event in ui.events() {
        match event {
            app::Event::Text(text) => {
                for letter in text.chars() {
                    press(machine, form, i16::try_from(u32::from(letter)).ok());
                }
            }
            app::Event::Key(modifiers, key) => {
                if let Some(code) = code(key) {
                    let arguments = [code, shift(modifiers)];
                    machine.fire_with(form, Event::KeyDown, &arguments);
                }
                press(machine, form, control_character(key));
            }
            _ => {}
        }
    }
}

/// Makes the event for a character, unless it has no number in Visual Basic.
fn press(machine: &mut Machine, form: u32, character: Option<i16>) {
    if let Some(character) = character {
        machine.fire_with(form, Event::KeyPress, &[character]);
    }
}

/// The character of a key that types no visible one.
const fn control_character(key: Key) -> Option<i16> {
    Some(match key {
        Key::Backspace => 8,
        Key::Tab => 9,
        Key::Enter => 13,
        Key::Escape => 27,
        _ => return None,
    })
}

/// The number of a key in Visual Basic.
fn code(key: Key) -> Option<i16> {
    Some(match key {
        Key::Char(letter) => return i16::try_from(u32::from(letter)).ok(),
        Key::Function(number) => 111 + i16::from(number),
        Key::Space => 32,
        Key::PageUp => 33,
        Key::PageDown => 34,
        Key::End => 35,
        Key::Home => 36,
        Key::ArrowLeft => 37,
        Key::ArrowUp => 38,
        Key::ArrowRight => 39,
        Key::ArrowDown => 40,
        Key::Insert => 45,
        Key::Delete => 46,
        key => return control_character(key),
    })
}

/// The keys that are held with it: 1 for Shift, 2 for Ctrl and 4 for Alt.
fn shift(modifiers: Modifiers) -> i16 {
    i16::from(modifiers.shift) + 2 * i16::from(modifiers.command) + 4 * i16::from(modifiers.alt)
}
