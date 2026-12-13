//! The code of a form or module.

use retroui_app::{Edit, TextArea, Ui};

use crate::editor::Editor;

/// A window with code.
pub struct Code {
    /// Index of the form or module.
    pub unit: usize,
    /// What the text field has to do next.
    pub edit: Option<Edit>,
    /// The characters to select next.
    pub select: Option<[usize; 2]>,
    /// The text as it was drawn last. If it changes elsewhere, the editor has to start over.
    known: Option<String>,
    /// The selected characters.
    selection: [usize; 2],
}

impl Code {
    /// Shows the code of a form or module.
    pub const fn new(unit: usize) -> Self {
        Self {
            unit,
            edit: None,
            select: None,
            known: None,
            selection: [0, 0],
        }
    }

    /// Draws the text and lets the user change it.
    pub fn show(&mut self, editor: &mut Editor, ui: &mut Ui) {
        if ui.is_active() && editor.selection.unit != self.unit {
            editor.select(self.unit, 0);
        }

        let code = &mut editor.project.units[self.unit].code;
        let (changed, selection) = ui.text_area(TextArea {
            id: u64::try_from(self.unit).unwrap_or(0),
            rect: ui.client(),
            text: code,
            wrap: false,
            replaced: self.known.as_ref() != Some(code),
            edit: self.edit.take(),
            select: self.select.take(),
        });

        self.selection = selection;
        if let Some(text) = changed {
            *code = text;
        }
        if self.known.as_ref() != Some(code) {
            self.known = Some(code.clone());
        }
    }
}
