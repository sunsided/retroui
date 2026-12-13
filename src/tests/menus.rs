//! Menus of programs that change them at a bad time.

use super::*;
use retroui_app::{Border, Entry, Image, Layout, Menu, Ui};

/// A program whose menu bar can shrink.
struct Shrinking {
    /// Number of menus.
    menus: usize,
    /// Number of entries in each of them.
    entries: usize,
}

impl Application for Shrinking {
    fn title(&self) -> String {
        "Shrinking".into()
    }

    fn icon(&self) -> Image {
        Image::new("0")
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Fixed, vec2(300.0, 200.0))
    }

    fn ui(&mut self, ui: &mut Ui) {
        let menu = || Menu {
            title: "&File",
            entries: vec![Entry::new("Entry", ()); self.entries],
        };
        let menus: Vec<_> = (0..self.menus).map(|_| menu()).collect();

        ui.menu_bar(&menus);
    }
}

/// An open menu may lose entries, or go away with the whole bar, whatever key is pressed next.
#[test]
fn menus_can_shrink() {
    for (menus, entries) in [(0, 0), (1, 0), (1, 1)] {
        for key in [
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::ArrowUp,
            Key::ArrowDown,
            Key::Enter,
        ] {
            let mut harness = program(Shrinking {
                menus: 2,
                entries: 3,
            });
            press(&mut harness, Modifiers::ALT, Key::F);
            assert!(exists(&harness, "Entry"));
            for _ in 0..3 {
                press(&mut harness, Modifiers::NONE, Key::ArrowDown);
            }

            harness.state_mut().menus = menus;
            harness.state_mut().entries = entries;
            press(&mut harness, Modifiers::NONE, key);
        }
    }
}
