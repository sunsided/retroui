//! Controls that several programs and dialogs share: text fields, lists and scroll bars.

mod scroll;

use eframe::egui::{
    Align, Align2, AsIdSalt, Event, Frame, Id, Margin, Rect, Response, Sense, TextEdit, Ui,
    WidgetInfo, accesskit::Role, text::CCursor, text_edit::TextEditState,
    text_selection::CCursorRange, vec2,
};

use retroui_app::{Bars, LINE, Picked};

use crate::theme;

pub use scroll::scroll_view;

/// A text field for one line. It takes the keyboard when its window becomes `active`, and whenever
/// nothing else has it. The tabulator leads to other controls.
///
/// At first its text is selected, so that typing replaces it.
pub fn text_field(ui: &mut Ui, id: Id, rect: Rect, text: &mut String, active: bool) -> Response {
    theme::field(ui.painter(), rect);

    take_keyboard(ui, id, active);

    if TextEditState::load(ui.ctx(), id).is_none() {
        let mut state = TextEditState::default();
        let end = CCursor::new(text.chars().count());
        let all = CCursorRange::two(CCursor::new(0), end);
        state.cursor.set_char_range(Some(all));
        state.store(ui.ctx(), id);
    }

    ui.put(
        rect.shrink(1.0),
        TextEdit::singleline(text)
            .id(id)
            .frame(Frame::NONE.inner_margin(Margin::symmetric(4, 2)))
            .interactive(active || takes_clicks_only(ui, active))
            .desired_width(rect.width() - 10.0),
    )
}

/// Whether a text in an inactive window reacts to the pointer at the moment.
///
/// egui offers the keyboard to whatever can be clicked. So while a key is pressed the text reacts
/// to nothing, or it would take the tabulator and the arrow keys from the active window.
pub fn takes_clicks_only(ui: &Ui, active: bool) -> bool {
    let is_key = |event: &Event| matches!(event, Event::Key { .. });

    !active && !ui.input(|input| input.events.iter().any(is_key))
}

/// Gives the keyboard to a text field, unless the user has moved on to something else in its window.
///
/// When the window becomes active, the field gets it that had it last, or else the first one.
pub fn take_keyboard(ui: &Ui, id: Id, active: bool) {
    if !active {
        ui.memory_mut(|memory| memory.surrender_focus(id));
        return;
    }

    let now = ui.ctx().cumulative_pass_nr();
    let (is_new, favourite) = ui.data_mut(|data| {
        let last = data.get_temp_mut_or(id.with("active"), 0);
        let is_new = std::mem::replace(last, now) + 1 < now;
        let favourite = *data.get_temp_mut_or(ui.scope_id().with("keyboard"), id);

        (is_new, favourite)
    });

    ui.memory_mut(|memory| {
        if (is_new && favourite == id) || memory.focused().is_none() {
            memory.request_focus(id);
        }
    });

    if ui.memory(|memory| memory.has_focus(id)) {
        ui.data_mut(|data| data.insert_temp(ui.scope_id().with("keyboard"), id));
    }
}

/// A white box with lines of text, one of which can be `selected`.
pub fn list_box<'a>(
    ui: &mut Ui,
    salt: impl AsIdSalt + Copy,
    rect: Rect,
    lines: impl ExactSizeIterator<Item = &'a str>,
    selected: Option<usize>,
) -> Option<Picked> {
    theme::field(ui.painter(), rect);
    let shown = ui.scope_id().with((salt, "shown"));
    let lines_id = ui.scope_id().with((salt, "lines"));
    let mut picked = None;

    scroll_view(
        ui,
        salt,
        rect.shrink(1.0),
        [Bars::Never, Bars::Auto],
        |ui| {
            let width = ui.available_width();
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            for (index, text) in lines.enumerate() {
                let (line, _) = ui.allocate_exact_size(vec2(width, LINE), Sense::hover());
                // The numbers that egui gives to its widgets depend on the order of the windows, and
                // a click may change that.
                let response = ui.interact(line, lines_id.with(index), Sense::CLICK);
                let is_selected = selected == Some(index);
                response
                    .widget_info(|| WidgetInfo::selected(Role::ListItem, true, is_selected, text));
                paint_line(ui, line, text, is_selected);

                if response.clicked() {
                    picked = Some(Picked {
                        index,
                        confirmed: response.double_clicked(),
                    });
                }

                // Follow the selection, but let the user scroll away from it.
                let last = ui.data(|data| data.get_temp::<usize>(shown));
                if is_selected && last != Some(index) {
                    ui.scroll_to_rect(line, None);
                    ui.data_mut(|data| data.insert_temp(shown, index));
                }
            }
        },
    );

    picked
}

/// A box to check with a label. Returns what happens to it, but does not change `checked`. While
/// the window is `active`, the tabulator reaches it, and then the space bar works like a click.
pub fn check_box(
    ui: &Ui,
    id: Id,
    rect: Rect,
    label: &str,
    checked: bool,
    active: bool,
) -> Response {
    let response = theme::focusable(ui, id, rect, active);
    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, checked, label));

    let square = Rect::from_min_size(rect.min + vec2(0.0, 2.0), vec2(13.0, 13.0));
    theme::field(ui.painter(), square);

    // The check mark of 3.1 is a cross.
    if checked {
        let cross = square.shrink(1.0);
        for step in (0..11u8).map(f32::from) {
            for x in [step, 10.0 - step] {
                let pixel = Rect::from_min_size(cross.min + vec2(x, step), vec2(1.0, 1.0));
                theme::fill(ui.painter(), pixel, theme::BLACK);
            }
        }
    }

    ui.painter().text(
        rect.min + vec2(19.0, 0.0),
        Align2::LEFT_TOP,
        label,
        theme::system_font(),
        theme::BLACK,
    );

    if response.has_focus() {
        theme::focus_outline(ui.painter(), rect.with_min_x(rect.left() + 16.0));
    }

    response
}

/// Draws one line of a list.
fn paint_line(ui: &Ui, rect: Rect, text: &str, selected: bool) {
    let color = if selected {
        theme::fill(ui.painter(), rect, theme::NAVY);
        theme::WHITE
    } else {
        theme::BLACK
    };

    ui.painter_at(rect).text(
        rect.min + vec2(4.0, 0.0),
        Align2([Align::Min, Align::Min]),
        text,
        theme::system_font(),
        color,
    );
}
