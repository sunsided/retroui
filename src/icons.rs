//! The 32×32 icons in the 16 VGA colours.
//!
//! Each icon is a text file with one hexadecimal palette index per pixel and `.` for
//! transparency, so it can be edited and reviewed as text.

use eframe::egui::{
    self, Align, Color32, ColorImage, Context, Id, Painter, Pos2, Rect, Response, Sense,
    TextureHandle, TextureOptions, Ui, Vec2, WidgetInfo, pos2, text::LayoutJob, vec2,
};

use crate::theme;

/// Edge length of an icon, in pixels.
pub const SIZE: usize = 32;
/// Grid cell of an icon with its label, as spaced by Program Manager.
pub const CELL: Vec2 = vec2(76.0, 72.0);

/// The VGA palette in the order of the hexadecimal digits in the icon files.
const PALETTE: [Color32; 16] = [
    Color32::from_rgb(0x00, 0x00, 0x00),
    Color32::from_rgb(0x80, 0x00, 0x00),
    Color32::from_rgb(0x00, 0x80, 0x00),
    Color32::from_rgb(0x80, 0x80, 0x00),
    Color32::from_rgb(0x00, 0x00, 0x80),
    Color32::from_rgb(0x80, 0x00, 0x80),
    Color32::from_rgb(0x00, 0x80, 0x80),
    Color32::from_rgb(0xC0, 0xC0, 0xC0),
    Color32::from_rgb(0x80, 0x80, 0x80),
    Color32::from_rgb(0xFF, 0x00, 0x00),
    Color32::from_rgb(0x00, 0xFF, 0x00),
    Color32::from_rgb(0xFF, 0xFF, 0x00),
    Color32::from_rgb(0x00, 0x00, 0xFF),
    Color32::from_rgb(0xFF, 0x00, 0xFF),
    Color32::from_rgb(0x00, 0xFF, 0xFF),
    Color32::from_rgb(0xFF, 0xFF, 0xFF),
];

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
    /// A window full of icons.
    ProgramManager,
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
            Self::ProgramManager => include_str!("../assets/icons/program_manager.txt"),
            Self::TaskList => include_str!("../assets/icons/task_list.txt"),
        }
    }

    /// Decodes the text into an image.
    fn decode(self) -> ColorImage {
        let pixels = self
            .source()
            .lines()
            .flat_map(str::chars)
            .map(|digit| {
                digit
                    .to_digit(16)
                    .map_or(Color32::TRANSPARENT, |index| PALETTE[index as usize])
            })
            .collect();

        ColorImage::new([SIZE, SIZE], pixels)
    }

    /// The texture of this icon, uploaded on first use.
    fn texture(self, ctx: &Context) -> TextureHandle {
        let id = Id::unique(("retro-icon", self));

        if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
            return texture;
        }

        let texture = ctx.load_texture(format!("{self:?}"), self.decode(), TextureOptions::NEAREST);
        ctx.data_mut(|data| data.insert_temp(id, texture.clone()));

        texture
    }

    /// Draws the icon with its top left corner at `position`.
    pub fn paint(self, painter: &Painter, position: Pos2) {
        painter.image(
            self.texture(painter.ctx()).id(),
            Rect::from_min_size(position, Vec2::splat(32.0)),
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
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
            Icon::ProgramManager,
            Icon::TaskList,
        ] {
            let lines: Vec<_> = icon.source().lines().collect();
            assert_eq!(lines.len(), SIZE, "{icon:?}");
            assert!(lines.iter().all(|line| line.len() == SIZE), "{icon:?}");
        }
    }
}
