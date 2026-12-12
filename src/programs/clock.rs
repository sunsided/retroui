//! The clock, with an analog and a digital face that scale with the window.

use std::{f32::consts::TAU, time::Duration};

use eframe::egui::{
    Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Ui, Vec2, WidgetInfo,
    accesskit::Role, vec2,
};
use jiff::{ZonedDateTime, civil::Time};

use super::MessageBox;
use crate::{
    icons::Icon,
    menu::{self, Entry, Menu},
    program::{Border, Command, Layout, Program, Shell},
    theme,
};

/// The clock program.
pub struct Clock {
    /// Shows hands instead of digits.
    analog: bool,
    /// Shows the seconds.
    seconds: bool,
    /// Shows the date: in the title of the analog clock, below the digits otherwise.
    date: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Self {
            analog: true,
            seconds: true,
            date: true,
        }
    }
}

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Show hands.
    Analog,
    /// Show digits.
    Digital,
    /// Turn the seconds on or off.
    ToggleSeconds,
    /// Turn the date on or off.
    ToggleDate,
    /// Show the version.
    About,
}

impl Clock {
    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 1] {
        [Menu {
            title: "&Settings",
            entries: vec![
                Entry::new("&Analog", Action::Analog).checked(self.analog),
                Entry::new("&Digital", Action::Digital).checked(!self.analog),
                Entry::separator(),
                Entry::new("&Seconds", Action::ToggleSeconds).checked(self.seconds),
                Entry::new("Da&te", Action::ToggleDate).checked(self.date),
                Entry::separator(),
                Entry::new("A&bout Clock...", Action::About),
            ],
        }]
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, shell: &mut Shell) {
        match action {
            Action::Analog => self.analog = true,
            Action::Digital => self.analog = false,
            Action::ToggleSeconds => self.seconds = !self.seconds,
            Action::ToggleDate => self.date = !self.date,
            Action::About => {
                shell.send(Command::Launch(Box::new(MessageBox::about("Clock"))));
            }
        }
    }

    /// Draws the digits in the largest whole multiple of the pixel font that fits.
    fn paint_digital(&self, painter: &Painter, face: Rect, now: &ZonedDateTime) {
        let format = if self.seconds { "%H:%M:%S" } else { "%H:%M" };
        let time = now.strftime(format).to_string();
        let width = painter
            .layout_no_wrap(time.clone(), theme::system_font(), theme::BLACK)
            .size()
            .x;

        let lines = if self.date { 2.0 } else { 1.0 };
        let scale = (face.width() / (width + 8.0))
            .min(face.height() / (lines * theme::SYSTEM_SIZE))
            .floor()
            .max(1.0);
        let font =
            |scale: f32| FontId::new(theme::SYSTEM_SIZE * scale, theme::system_font().family);

        if !self.date {
            let center = face.center().round();
            painter.text(
                center,
                Align2::CENTER_CENTER,
                time,
                font(scale),
                theme::BLACK,
            );
            return;
        }

        let date_scale = (scale / 2.0).floor().max(1.0);
        let height = theme::SYSTEM_SIZE * (scale + date_scale);
        let top = (face.center() - vec2(0.0, height / 2.0)).round();
        painter.text(top, Align2::CENTER_TOP, time, font(scale), theme::BLACK);
        painter.text(
            top + vec2(0.0, theme::SYSTEM_SIZE * scale),
            Align2::CENTER_TOP,
            now.strftime("%Y-%m-%d"),
            font(date_scale),
            theme::BLACK,
        );
    }
}

impl Program for Clock {
    fn title(&self) -> String {
        if self.analog && self.date {
            format!("Clock - {}", ZonedDateTime::now().strftime("%Y-%m-%d"))
        } else {
            "Clock".into()
        }
    }

    fn icon(&self) -> Icon {
        Icon::Clock
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(220.0, 239.0),
            min_client: vec2(100.0, 80.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let client = ui.max_rect();
        let bar = client.with_max_y(client.top() + menu::HEIGHT);

        if let Some(action) = menu::bar(ui, bar, &self.menus(), shell.active) {
            self.run(action, shell);
        }

        let face = client.with_min_y(bar.bottom() + 1.0);
        let painter = ui.painter_at(face);
        let now = ZonedDateTime::now();
        theme::fill(&painter, face, theme::FACE);

        if self.analog {
            paint_analog(&painter, face, now.time(), self.seconds);
        } else {
            self.paint_digital(&painter, face, &now);
        }

        ui.interact(
            face,
            ui.scope_id().with("face"),
            eframe::egui::Sense::hover(),
        )
        .widget_info(|| WidgetInfo::labeled(Role::Label, true, now.strftime("%H:%M")));

        // Wake up right after the next full second.
        let millis = u64::try_from(now.millisecond()).unwrap_or(0);
        ui.ctx()
            .request_repaint_after(Duration::from_millis(1001 - millis.min(1000)));
    }
}

/// Angles of the hour, minute and second hand as fractions of a full turn from the top.
fn hands(time: Time) -> [f32; 3] {
    let [hour, minute, second] = [time.hour(), time.minute(), time.second()].map(f32::from);

    [
        (hour % 12.0 + minute / 60.0) / 12.0,
        (minute + second / 60.0) / 60.0,
        second / 60.0,
    ]
}

/// The unit vector that points at `turn`, a fraction of a full turn clockwise from the top.
fn direction(turn: f32) -> Vec2 {
    let (sin, cos) = (turn * TAU).sin_cos();

    vec2(sin, -cos)
}

/// Draws the marks and hands of the analog clock.
fn paint_analog(painter: &Painter, face: Rect, time: Time, seconds: bool) {
    let center = face.center().round();
    let radius = (face.size().min_elem() / 2.0 - 6.0).max(10.0);

    for minute in 0..60u8 {
        let mark = (center + direction(f32::from(minute) / 60.0) * radius).round();
        paint_mark(painter, mark, radius, minute % 5 == 0);
    }

    let [hour, minute, second] = hands(time);
    paint_hand(
        painter,
        center,
        direction(hour),
        radius * 0.6,
        radius * 0.07,
    );
    paint_hand(
        painter,
        center,
        direction(minute),
        radius * 0.85,
        radius * 0.05,
    );

    if seconds {
        let tip = center + direction(second) * radius * 0.85;
        painter.line_segment([center, tip], Stroke::new(1.0, theme::BLACK));
    }
}

/// Draws the bevelled square of an hour or the dot of a minute.
fn paint_mark(painter: &Painter, center: Pos2, radius: f32, hour: bool) {
    if !hour {
        let dot = Rect::from_min_size(center, vec2(1.0, 1.0));
        theme::fill(painter, dot, theme::SHADOW);
        theme::fill(painter, dot.translate(vec2(1.0, 1.0)), theme::WHITE);
        return;
    }

    let half = (radius * 0.035).round().max(2.0);
    let square = Rect::from_center_size(center, Vec2::splat(2.0 * half));
    theme::fill(painter, square.translate(vec2(1.0, 1.0)), theme::BLACK);
    theme::fill(painter, square, theme::TEAL);
    theme::hline(painter, square.min, square.width(), theme::WHITE);
    theme::vline(painter, square.min, square.height(), theme::WHITE);
}

/// Draws a hand as a long diamond, lit from the top left.
fn paint_hand(painter: &Painter, center: Pos2, direction: Vec2, length: f32, width: f32) {
    let side = direction.rot90() * width.max(2.0);
    let corners = [
        center + direction * length,
        center + side,
        center - direction * length * 0.2,
        center - side,
    ];
    painter.add(Shape::convex_polygon(
        corners.to_vec(),
        theme::TEAL,
        Stroke::NONE,
    ));

    for (index, from) in corners.into_iter().enumerate() {
        let to = corners[(index + 1) % corners.len()];
        let middle = from + (to - from) / 2.0;
        let outwards = middle - (center + direction * length * 0.4);
        let color: Color32 = if outwards.x + outwards.y < 0.0 {
            theme::WHITE
        } else {
            theme::BLACK
        };
        painter.line_segment([from, to], Stroke::new(1.0, color));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At half past three in the afternoon the hour hand is between the three and the four.
    #[test]
    fn hands_point_at_the_time() {
        let [hour, minute, second] = hands(jiff::civil::time(15, 30, 0, 0));

        assert!((hour - 3.5 / 12.0).abs() < 1e-6);
        assert!((minute - 0.5).abs() < 1e-6);
        assert!(second.abs() < 1e-6);
        assert!((direction(0.25) - vec2(1.0, 0.0)).length() < 1e-6);
    }
}
