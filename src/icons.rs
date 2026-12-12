//! The 32×32 icons of programs and windows, see [`sprite`] for their format.

use eframe::egui::{
    self, Align, Id, Painter, Pos2, Rect, Response, Sense, Ui, Vec2, WidgetInfo, pos2,
    text::LayoutJob, vec2,
};

use crate::{sprite, theme};

/// Edge length of an icon, in pixels.
#[cfg(test)]
const SIZE: usize = 32;
/// Grid cell of an icon with its label, as spaced by Program Manager.
pub const CELL: Vec2 = vec2(76.0, 72.0);

/// The built-in icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    /// A pocket calculator.
    Calculator,
    /// A wall clock.
    Clock,
    /// A program group window.
    Group,
    /// The blue "i" of message boxes.
    Information,
    /// A naval mine.
    Minesweeper,
    /// A pad and a pencil.
    Notepad,
    /// A palette and a brush.
    Paintbrush,
    /// A window full of icons.
    ProgramManager,
    /// Two playing cards.
    Solitaire,
    /// A list in a window.
    TaskList,
}

impl Icon {
    /// The pixels as text.
    fn source(self) -> &'static str {
        match self {
            Self::Calculator => include_str!("../assets/icons/calculator.txt"),
            Self::Clock => include_str!("../assets/icons/clock.txt"),
            Self::Group => include_str!("../assets/icons/group.txt"),
            Self::Information => include_str!("../assets/icons/information.txt"),
            Self::Minesweeper => include_str!("../assets/icons/minesweeper.txt"),
            Self::Notepad => include_str!("../assets/icons/notepad.txt"),
            Self::Paintbrush => include_str!("../assets/icons/paintbrush.txt"),
            Self::ProgramManager => include_str!("../assets/icons/program_manager.txt"),
            Self::Solitaire => include_str!("../assets/icons/solitaire.txt"),
            Self::TaskList => include_str!("../assets/icons/task_list.txt"),
        }
    }

    /// Draws the icon with its top left corner at `position`.
    pub fn paint(self, painter: &Painter, position: Pos2) {
        let texture = sprite::texture(painter.ctx(), &format!("icon-{self:?}"), || {
            sprite::decode(self.source())
        });
        sprite::paint_texture(painter, &texture, position);
    }
}

/// An icon above its label, as in program groups and for minimized windows.
///
/// `cell` is usually [`CELL`] large; the icon sits centred at its top.
pub fn labelled(ui: &Ui, id: Id, cell: Rect, icon: Icon, label: &str, selected: bool) -> Response {
    let response = ui.interact(cell, id, Sense::CLICK);
    response
        .widget_info(|| WidgetInfo::selected(egui::accesskit::Role::Button, true, selected, label));

    let color = if selected { theme::WHITE } else { theme::BLACK };
    let mut job = LayoutJob::simple(label.to_owned(), theme::sans_font(), color, cell.width());
    job.halign = Align::Center;
    job.wrap.max_rows = 2;

    let painter = ui.painter();
    let left = (cell.center().x - 16.0).round();
    icon.paint(painter, pos2(left, cell.top() + 2.0));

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

    /// A malformed icon file would otherwise panic only when its icon is first drawn.
    #[test]
    fn icons_are_square() {
        for icon in [
            Icon::Calculator,
            Icon::Clock,
            Icon::Group,
            Icon::Information,
            Icon::Minesweeper,
            Icon::Notepad,
            Icon::Paintbrush,
            Icon::ProgramManager,
            Icon::Solitaire,
            Icon::TaskList,
        ] {
            let lines: Vec<_> = icon.source().lines().collect();
            assert_eq!(lines.len(), SIZE, "{icon:?}");
            assert!(lines.iter().all(|line| line.len() == SIZE), "{icon:?}");
        }
    }
}
