//! The 32×32 icons of programs and windows, see [`Image`] for their format.

use eframe::egui::{
    self, Align, Id, Rect, Response, Sense, Ui, Vec2, WidgetInfo, pos2, text::LayoutJob, vec2,
};

use retroui_app::Image;

use crate::{sprite, theme};

/// Grid cell of an icon with its label, as spaced by Program Manager.
pub const CELL: Vec2 = vec2(76.0, 72.0);

/// A pocket calculator.
pub const CALCULATOR: Image = Image::new(include_str!("../assets/icons/calculator.txt"));
/// A wall clock.
pub const CLOCK: Image = Image::new(include_str!("../assets/icons/clock.txt"));
/// A program group window.
pub const GROUP: Image = Image::new(include_str!("../assets/icons/group.txt"));
/// A pad and a pencil.
pub const NOTEPAD: Image = Image::new(include_str!("../assets/icons/notepad.txt"));
/// A palette and a brush.
pub const PAINTBRUSH: Image = Image::new(include_str!("../assets/icons/paintbrush.txt"));
/// A window full of icons.
pub const PROGRAM_MANAGER: Image = Image::new(include_str!("../assets/icons/program_manager.txt"));
/// Two playing cards.
pub const SOLITAIRE: Image = Image::new(include_str!("../assets/icons/solitaire.txt"));
/// A list in a window.
pub const TASK_LIST: Image = Image::new(include_str!("../assets/icons/task_list.txt"));

/// An icon above its label, as in program groups and for minimized windows.
///
/// `cell` is usually [`CELL`] large; the icon sits centred at its top.
pub fn labelled(
    ui: &Ui,
    id: Id,
    cell: Rect,
    icon: &Image,
    label: &str,
    selected: bool,
) -> Response {
    let response = ui.interact(cell, id, Sense::CLICK);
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
            CALCULATOR,
            CLOCK,
            GROUP,
            minesweeper::ICON,
            NOTEPAD,
            PAINTBRUSH,
            PROGRAM_MANAGER,
            SOLITAIRE,
            TASK_LIST,
            retroui_app::dialogs::INFORMATION,
        ] {
            let pixels = icon.pixels();
            assert_eq!(icon.size(), vec2(32.0, 32.0));
            assert_eq!((pixels.width, pixels.height()), (32, 32));
        }
    }
}
