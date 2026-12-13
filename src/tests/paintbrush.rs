//! Draws with Paintbrush.

use eframe::egui::{Key, Modifiers, vec2};
use paintbrush::{PICTURE, Paintbrush, picture::Picture};
use retroui_app::document::Content as _;

use crate::tests;

/// A line follows the pointer until the button is released, and can be taken back.
#[test]
fn draws_by_pointer() {
    let mut harness = tests::program(Paintbrush::new(1));
    let line = tests::find(&harness, "Line").center();
    tests::click(&mut harness, line, 1);
    let thin = tests::find(&harness, "Line width 1").center();
    tests::click(&mut harness, thin, 1);
    let red = tests::find(&harness, "Color 9").center();
    tests::click(&mut harness, red, 1);

    let origin = tests::find(&harness, "Picture").min;
    tests::drag(
        &mut harness,
        origin + vec2(10.5, 20.5),
        origin + vec2(60.5, 20.5),
    );
    let canvas = &harness.state().canvas;
    let mut expected = Picture::new(PICTURE.0, PICTURE.1);
    expected.line((10, 20), (60, 20), 1, 9);
    assert_eq!(canvas.current, expected);
    assert!(canvas.is_changed());

    tests::press(&mut harness, Modifiers::COMMAND, Key::Z);
    assert!(!harness.state().canvas.is_changed());
}
