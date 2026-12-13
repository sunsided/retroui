//! Sends messages from a module to the desktop.

use eframe::egui::{Key, Modifiers, vec2};

use crate::tests;

/// The module gets the list of programs, and starts one once the user agrees. After a refusal
/// the user is left alone.
#[test]
fn module_runs_programs() {
    let mut harness = tests::desktop(vec2(1024.0, 768.0));
    tests::drop_file(&mut harness, "runner.wasm", &tests::module("runner"));
    harness.run_steps(5);

    // Minesweeper is the first in the list.
    tests::press(&mut harness, Modifiers::NONE, Key::Enter);
    harness.run_steps(5);
    assert!(!tests::exists(&harness, "Mine field"));
    tests::press(&mut harness, Modifiers::NONE, Key::Enter);
    assert!(tests::exists(&harness, "Mine field"));

    tests::press(&mut harness, Modifiers::CTRL, Key::F4);
    assert!(!tests::exists(&harness, "Mine field"));

    let ask = |harness: &mut _| {
        let run = tests::find(harness, "Run").center();
        tests::click(harness, run, 1);
        harness.run_steps(5);
    };
    ask(&mut harness);
    assert!(tests::exists(&harness, "Cancel"));
    tests::press(&mut harness, Modifiers::NONE, Key::Escape);
    ask(&mut harness);
    assert!(!tests::exists(&harness, "Cancel"));
    assert!(!tests::exists(&harness, "Mine field"));
}
