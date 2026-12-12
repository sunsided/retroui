//! Scroll bars with arrow buttons and a thumb of fixed size.
//!
//! egui does the scrolling; only its scroll bars are replaced.

use eframe::egui::{
    Id, Rect, ScrollArea, Sense, Ui, UiBuilder, Vec2, pos2, scroll_area::ScrollBarVisibility, vec2,
};

use crate::theme;

/// Thickness of a scroll bar, including the black line next to the content.
const THICKNESS: f32 = 17.0;
/// Length of the arrow buttons and of the thumb.
const BUTTON: f32 = 16.0;
/// How far one click on an arrow scrolls, in pixels.
const STEP: f32 = 16.0;
/// How fast a held arrow scrolls, in pixels per second.
const SPEED: f32 = 240.0;

/// When to show a scroll bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bars {
    /// The content does not scroll in this direction.
    Never,
    /// Only while the content does not fit.
    Auto,
    /// Even if there is nothing to scroll.
    Always,
}

/// Shows `add_contents` in `rect` with scroll bars, given for x and y.
pub fn scroll_view<R>(
    ui: &mut Ui,
    salt: &str,
    rect: Rect,
    bars: [Bars; 2],
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let id = ui.scope_id().with((salt, "scroll"));
    let content = ui
        .data(|data| data.get_temp::<Vec2>(id))
        .unwrap_or_default();
    let shown = [0, 1].map(|axis| match bars[axis] {
        Bars::Never => false,
        Bars::Auto => content[axis] > rect.size()[axis],
        Bars::Always => true,
    });

    let room = |shown| if shown { THICKNESS } else { 0.0 };
    let view = rect
        .with_max_x(rect.right() - room(shown[1]))
        .with_max_y(rect.bottom() - room(shown[0]));
    let mut child = ui.new_child(UiBuilder::new().id_salt(salt).max_rect(view));
    child.shrink_clip_rect(view);

    let mut area = ScrollArea::new(bars.map(|bars| bars != Bars::Never))
        .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
        .auto_shrink(false)
        .animated(false);

    // The bars are drawn after the content, so their changes wait here for the next frame.
    let moved = id.with("moved");
    if let Some(offset) = ui.data_mut(|data| data.remove_temp::<Vec2>(moved)) {
        area = area.scroll_offset(offset);
    }

    let output = area.show(&mut child, add_contents);

    if output.content_size != content {
        ui.data_mut(|data| data.insert_temp(id, output.content_size));
        ui.ctx().request_repaint();
    }

    let mut offset = output.state.clamped_offset();
    for axis in [0, 1].into_iter().filter(|axis| shown[*axis]) {
        let bar = if axis == 0 {
            rect.with_min_y(view.bottom()).with_max_x(view.right())
        } else {
            rect.with_min_x(view.right()).with_max_y(view.bottom())
        };
        let max = (output.content_size[axis] - view.size()[axis]).max(0.0);
        offset[axis] = scroll_bar(ui, id.with(axis), bar, axis, offset[axis], max);
    }

    if shown == [true, true] {
        theme::fill(
            ui.painter(),
            Rect::from_min_max(view.max, rect.max),
            theme::FACE,
        );
    }

    if offset != output.state.clamped_offset() {
        ui.data_mut(|data| data.insert_temp(moved, offset));
        ui.ctx().request_repaint();
    }

    output.inner
}

/// Draws a scroll bar along `axis` and returns the new offset between 0 and `max`.
fn scroll_bar(ui: &Ui, id: Id, rect: Rect, axis: usize, offset: f32, max: f32) -> f32 {
    theme::fill(ui.painter(), rect, theme::BLACK);

    // Leave out the line towards the content.
    let rect = if axis == 0 {
        rect.with_min_y(rect.top() + 1.0)
    } else {
        rect.with_min_x(rect.left() + 1.0)
    };
    let part = |from: f32, to: f32| {
        if axis == 0 {
            rect.with_min_x(from).with_max_x(to)
        } else {
            rect.with_min_y(from).with_max_y(to)
        }
    };

    let (start, end) = (rect.min[axis], rect.max[axis]);
    let mut offset = offset;
    offset -= arrow(
        ui,
        id.with("less"),
        part(start, start + BUTTON),
        axis,
        false,
    );
    offset += arrow(ui, id.with("more"), part(end - BUTTON, end), axis, true);

    let track = part(start + BUTTON + 1.0, end - BUTTON - 1.0);
    if track.is_positive() {
        offset = thumb(ui, id.with("track"), track, axis, offset, max);
    }

    offset.clamp(0.0, max)
}

/// Draws an arrow button and returns how far it scrolls in this frame.
fn arrow(ui: &Ui, id: Id, rect: Rect, axis: usize, forward: bool) -> f32 {
    let response = ui.interact(rect, id, Sense::CLICK);
    let held = response.is_pointer_button_down_on();
    theme::bevel(ui.painter(), rect, 1, held);

    // An arrow with a stem, 7 pixels wide and 7 long.
    let center = rect.min + Vec2::splat(if held { 8.0 } else { 7.0 });
    for (line, half) in [0.0_f32, 1.0, 2.0, 3.0, 1.0, 1.0, 1.0]
        .into_iter()
        .enumerate()
    {
        let along = [-3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0][line] * if forward { -1.0 } else { 1.0 };
        let length = 2.0 * half + 1.0;

        if axis == 0 {
            theme::vline(
                ui.painter(),
                center + vec2(along, -half),
                length,
                theme::BLACK,
            );
        } else {
            theme::hline(
                ui.painter(),
                center + vec2(-half, along),
                length,
                theme::BLACK,
            );
        }
    }

    if !held {
        return 0.0;
    }

    ui.ctx().request_repaint();

    ui.input(|input| {
        if input.pointer.any_pressed() {
            STEP
        } else {
            (input.stable_dt.min(0.1) * SPEED).round()
        }
    })
}

/// Draws the track with the thumb. Pressing or dragging moves the thumb to the pointer.
fn thumb(ui: &Ui, id: Id, track: Rect, axis: usize, offset: f32, max: f32) -> f32 {
    theme::fill(ui.painter(), track, theme::FACE);
    let response = ui.interact(track, id, Sense::CLICK | Sense::DRAG);
    let travel = track.size()[axis] - BUTTON;

    if max <= 0.0 || travel <= 0.0 {
        return offset;
    }

    let mut offset = offset;
    if response.is_pointer_button_down_on()
        && let Some(pointer) = response.interact_pointer_pos()
    {
        let position = (pointer[axis] - track.min[axis] - BUTTON / 2.0) / travel;
        offset = (position.clamp(0.0, 1.0) * max).round();
    }

    let start = (track.min[axis] + offset.clamp(0.0, max) / max * travel).round();
    let thumb = if axis == 0 {
        Rect::from_min_size(pos2(start, track.top()), vec2(BUTTON, track.height()))
    } else {
        Rect::from_min_size(pos2(track.left(), start), vec2(track.width(), BUTTON))
    };
    theme::fill(
        ui.painter(),
        if axis == 0 {
            thumb.expand2(vec2(1.0, 0.0))
        } else {
            thumb.expand2(vec2(0.0, 1.0))
        },
        theme::BLACK,
    );
    theme::bevel(ui.painter(), thumb, 1, false);

    offset
}
