//! A dialog that asks for one line of text.

use emath::vec2;

use super::INFORMATION;
use crate::{
    Application, Border, Closing, Image, Key, Layout, Modifiers, Reply, System, Ui,
    elements::{button, check_box, column, label, row, space, text_field},
};

/// The dialog. It answers with [`Reply::Text`].
pub struct Prompt {
    /// Title of the window.
    title: String,
    /// Explains above the text field what to type.
    message: String,
    /// What was typed so far.
    text: String,
    /// Label and state of a check box below the text field.
    check: Option<(&'static str, bool)>,
}

impl Prompt {
    /// Asks for a text and suggests `text`.
    #[must_use]
    pub fn new(
        title: impl Into<String>,
        message: impl Into<String>,
        text: impl Into<String>,
    ) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            text: text.into(),
            check: None,
        }
    }

    /// Adds a check box.
    #[must_use]
    pub fn check_box(mut self, label: &'static str, checked: bool) -> Self {
        self.check = Some((label, checked));
        self
    }
}

/// What the user does.
#[derive(Clone)]
enum Message {
    /// Change the text.
    Text(String),
    /// Check or uncheck the box.
    Check(bool),
    /// Answer with the text.
    Ok,
    /// Do not answer.
    Cancel,
}

impl Application for Prompt {
    fn title(&self) -> String {
        self.title.clone()
    }

    fn icon(&self) -> Image {
        INFORMATION
    }

    fn layout(&self) -> Layout {
        Layout::fixed(Border::Dialog, vec2(320.0, 124.0))
    }

    fn ui(&mut self, ui: &mut Ui) {
        // Before the text field, which would swallow the keys.
        let key = if ui.pressed(Modifiers::NONE, Key::Enter) {
            Some(Message::Ok)
        } else if ui.pressed(Modifiers::NONE, Key::Escape) {
            Some(Message::Cancel)
        } else {
            None
        };

        let check = match self.check {
            Some((label, checked)) => check_box(label, checked, Message::Check).width(200.0),
            None => space(),
        };
        let content = column([
            label(self.message.as_str()).height(22.0),
            text_field("text", self.text.as_str(), Message::Text),
            space().height(8.0),
            check.height(18.0),
            space().height(8.0),
            row([
                space().grow(),
                button("OK", Message::Ok),
                button("Cancel", Message::Cancel),
                space().grow(),
            ])
            .gap(12.0),
        ])
        .padding(12.0, 10.0);

        for message in ui.show(ui.client(), content).into_iter().chain(key) {
            match message {
                Message::Text(text) => self.text = text,
                Message::Check(checked) => {
                    self.check = self.check.map(|(label, _)| (label, checked));
                }
                Message::Ok => ui.reply(Reply::Text {
                    text: std::mem::take(&mut self.text),
                    checked: self.check.is_some_and(|(_, checked)| checked),
                }),
                Message::Cancel => ui.reply(Reply::Dismissed),
            }
        }
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        system.reply(Reply::Dismissed);

        Closing::Keep
    }
}
