//! The 32×32 icons of programs and windows, see [`Image`] for their format.

use eframe::egui::{
    self, Align, Id, Rect, Response, Sense, TextureHandle, Ui, WidgetInfo, pos2, text::LayoutJob,
    vec2,
};

use retroui_app::Image;

use crate::{sprite, theme};

/// A list in a window.
pub const TASK_LIST: Image = Image::new(include_str!("../assets/icons/task_list.txt"));

/// An icon above its label, as in program groups and for minimized windows.
///
/// `cell` is usually [`ICON_CELL`](retroui_app::windows::ICON_CELL) large; the icon sits centred at its top.
/// `sense` is what it reacts to.
pub fn labelled(
    ui: &Ui,
    (id, sense): (Id, Sense),
    cell: Rect,
    icon: &TextureHandle,
    label: &str,
    selected: bool,
) -> Response {
    let response = ui.interact(cell, id, sense);
    response
        .widget_info(|| WidgetInfo::selected(egui::accesskit::Role::Button, true, selected, label));

    let color = if selected { theme::WHITE } else { theme::BLACK };
    let mut job = LayoutJob::simple(label.to_owned(), theme::sans_font(), color, cell.width());
    job.halign = Align::Center;
    job.wrap.max_rows = 2;

    let painter = ui.painter();
    let left = (cell.center().x - 16.0).round();
    sprite::paint(painter, icon, pos2(left, cell.top() + 2.0));

    let galley = painter.layout_job(job);
    let anchor = pos2(cell.center().x.round(), cell.top() + 38.0);

    if selected {
        let background = galley
            .rect
            .translate(anchor.to_vec2())
            .expand2(vec2(2.0, 0.0));
        theme::fill(painter, background.round(), theme::NAVY);
    }

    painter.galley(anchor, galley, color);

    response
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A malformed icon file would otherwise only show when its icon is first drawn.
    #[test]
    fn icons_are_square() {
        for icon in [
            calculator::ICON,
            clock::ICON,
            dungeon::ICON,
            mastermind::ICON,
            minesweeper::ICON,
            mouse::ICON,
            reversi::ICON,
            notepad::ICON,
            paintbrush::ICON,
            program_manager::GROUP,
            program_manager::ICON,
            solitaire::ICON,
            tiles::ICON,
            walls::ICON,
            TASK_LIST,
            retroui_app::dialogs::INFORMATION,
        ] {
            let pixels = icon.pixels();
            assert_eq!(icon.size(), vec2(32.0, 32.0));
            assert_eq!((pixels.width, pixels.height()), (32, 32));
        }
    }
}
