//! A dialog that asks for one line of text.

use eframe::egui::{Align2, Key, Modifiers, Rect, Sense, Ui, WidgetInfo, accesskit::Role, vec2};

use crate::{
    controls,
    icons::Icon,
    program::{Border, Closing, Layout, Program, Reply, Shell},
    theme,
};

/// The dialog. It answers with [`Reply::Text`].
pub struct Prompt {
    /// Title of the window.
    title: &'static str,
    /// Explains above the text field what to type.
    message: String,
    /// What was typed so far.
    text: String,
    /// Label and state of a check box below the text field.
    check: Option<(&'static str, bool)>,
}

impl Prompt {
    /// Asks for a text and suggests `text`.
    pub fn new(title: &'static str, message: impl Into<String>, text: impl Into<String>) -> Self {
        Self {
            title,
            message: message.into(),
            text: text.into(),
            check: None,
        }
    }

    /// Adds a check box.
    pub const fn check_box(mut self, label: &'static str, checked: bool) -> Self {
        self.check = Some((label, checked));
        self
    }

    /// Draws the check box and toggles it when clicked.
    fn show_check_box(&mut self, ui: &Ui, rect: Rect) {
        let Some((label, checked)) = &mut self.check else {
            return;
        };

        let response = ui.interact(rect, ui.scope_id().with("check"), Sense::CLICK);
        if response.clicked() {
            *checked = !*checked;
        }

        response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *checked, *label));

        let square = Rect::from_min_size(rect.min + vec2(0.0, 2.0), vec2(13.0, 13.0));
        theme::field(ui.painter(), square);

        // The check mark of 3.1 is a cross.
        if *checked {
            let cross = square.shrink(1.0);
            for step in (0..11u8).map(f32::from) {
                let pixel = Rect::from_min_size(cross.min + vec2(step, step), vec2(1.0, 1.0));
                let mirrored = cross.min + vec2(10.0 - step, step);
                theme::fill(ui.painter(), pixel, theme::BLACK);
                theme::fill(
                    ui.painter(),
                    Rect::from_min_size(mirrored, vec2(1.0, 1.0)),
                    theme::BLACK,
                );
            }
        }

        ui.painter().text(
            rect.min + vec2(19.0, 0.0),
            Align2::LEFT_TOP,
            *label,
            theme::system_font(),
            theme::BLACK,
        );
    }
}

impl Program for Prompt {
    fn title(&self) -> String {
        self.title.into()
    }

    fn icon(&self) -> Icon {
        Icon::Information
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Dialog, vec2(320.0, 124.0))
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let origin = ui.max_rect().min;
        let mut answer = None;

        // Before the text field, which would swallow the keys.
        if shell.active {
            let pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
            if pressed(Key::Enter) {
                answer = Some(true);
            } else if pressed(Key::Escape) {
                answer = Some(false);
            }
        }

        ui.painter().text(
            origin + vec2(12.0, 10.0),
            Align2::LEFT_TOP,
            &self.message,
            theme::system_font(),
            theme::BLACK,
        );

        let field = Rect::from_min_size(origin + vec2(12.0, 32.0), vec2(296.0, 22.0));
        let id = ui.scope_id().with("text");
        controls::text_field(ui, id, field, &mut self.text, shell.active);

        let check = Rect::from_min_size(origin + vec2(12.0, 62.0), vec2(200.0, 18.0));
        self.show_check_box(ui, check);

        for (label, left, value) in [("OK", 74.0, true), ("Cancel", 166.0, false)] {
            let rect = Rect::from_min_size(origin + vec2(left, 88.0), vec2(80.0, 26.0));
            let id = ui.scope_id().with(label);
            if theme::push_button(ui, id, rect, label, theme::BLACK).clicked() {
                answer = Some(value);
            }
        }

        match answer {
            Some(true) => shell.reply(Reply::Text {
                text: std::mem::take(&mut self.text),
                checked: self.check.is_some_and(|(_, checked)| checked),
            }),
            Some(false) => shell.reply(Reply::Dismissed),
            None => {}
        }
    }

    fn on_close(&mut self, shell: &mut Shell) -> Closing {
        shell.reply(Reply::Dismissed);

        Closing::Keep
    }
}
