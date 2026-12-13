//! The text editor that programs can show.

use eframe::egui::{
    Align, Event, Frame, Id, Key, Margin, Modifiers, Rect, TextEdit, Ui, ViewportCommand,
    text::CCursor, text_edit::TextEditState, text_selection::CCursorRange, vec2,
};
use retroui_app::{Bars, Edit, TextArea};

use crate::{
    controls::{scroll_view, take_keyboard, takes_clicks_only},
    menu, theme,
};

/// Draws the text with its scroll bars. Returns the new text if it was changed, and the selected
/// characters.
///
/// The editor has the keyboard while its window is `active` and no menu is open.
pub fn show(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    active: bool,
    area: TextArea<'_>,
) -> (Option<String>, [usize; 2]) {
    let has_keyboard = active && !menu::is_open(ui.ctx());

    // Keep the focus, so that menus act on the selection.
    if has_keyboard {
        ui.memory_mut(|memory| memory.request_focus(id));
    } else if !active {
        // Answering a dialog by letter must not type into the text behind it.
        ui.memory_mut(|memory| memory.surrender_focus(id));
    }

    edit(ui, id, rect, active, area, true)
}

/// The same for a window with other controls, which can have the keyboard instead.
pub fn show_shared(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    active: bool,
    area: TextArea<'_>,
) -> (Option<String>, [usize; 2]) {
    take_keyboard(ui, id, active);

    edit(ui, id, rect, active, area, false)
}

/// Draws the text and lets the user change it. `keeps_tabs` tells whether the tabulator is a part of
/// the text.
fn edit(
    ui: &mut Ui,
    id: Id,
    rect: Rect,
    active: bool,
    area: TextArea<'_>,
    keeps_tabs: bool,
) -> (Option<String>, [usize; 2]) {
    let has_keyboard = active && !menu::is_open(ui.ctx());
    theme::fill(ui.painter(), rect, theme::WHITE);

    if area.replaced {
        TextEditState::default().store(ui.ctx(), id);
    }

    if let Some(edit) = area.edit {
        send(edit, ui);
    }

    if let Some(range) = area.select {
        select(ui, id, range);
    }

    let mut text = area.text.to_owned();
    let horizontal = if area.wrap { Bars::Never } else { Bars::Always };
    let changed = scroll_view(ui, ("scroll", id), rect, [horizontal, Bars::Always], |ui| {
        let view = ui.available_size();
        let width = if area.wrap { view.x } else { f32::INFINITY };
        let output = TextEdit::multiline(&mut text)
            .id(id)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(4, 2)))
            .min_size(view)
            .desired_width(width)
            .lock_focus(keeps_tabs)
            .interactive(has_keyboard || takes_clicks_only(ui, active))
            .show(ui);

        if area.select.is_some()
            && let Some(range) = output.cursor_range
        {
            let cursor = output.galley.pos_from_cursor(range.primary);
            let place = cursor.translate(output.galley_pos.to_vec2());
            ui.scroll_to_rect(place.expand2(vec2(40.0, 0.0)), Some(Align::Center));
        }

        output.response.changed()
    });

    (changed.then_some(text), selection(ui, id))
}

/// The selected characters.
fn selection(ui: &Ui, id: Id) -> [usize; 2] {
    TextEditState::load(ui.ctx(), id)
        .and_then(|state| state.cursor.char_range())
        .map_or([0, 0], |range| {
            let range = range.as_sorted_char_range();
            [range.start.into(), range.end.into()]
        })
}

/// Selects characters.
fn select(ui: &Ui, id: Id, [start, end]: [usize; 2]) {
    let mut state = TextEditState::load(ui.ctx(), id).unwrap_or_default();
    let range = CCursorRange::two(CCursor::new(start), CCursor::new(end));
    state.cursor.set_char_range(Some(range));
    state.store(ui.ctx(), id);
}

/// Sends a command to the text field, which has to be drawn afterwards.
fn send(edit: Edit, ui: &Ui) {
    let key = |key, modifiers| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    let event = match edit {
        Edit::Undo => key(Key::Z, Modifiers::COMMAND),
        Edit::Cut => Event::Cut,
        Edit::Copy => Event::Copy,
        Edit::Delete => key(Key::Delete, Modifiers::NONE),
        Edit::SelectAll => key(Key::A, Modifiers::COMMAND),
        Edit::Insert(text) => Event::Text(text),
        Edit::Paste => {
            ui.ctx().send_viewport_cmd(ViewportCommand::RequestPaste);
            return;
        }
    };

    ui.input_mut(|input| input.events.push(event));
}
