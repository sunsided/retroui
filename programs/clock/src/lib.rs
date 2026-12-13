//! The clock, with an analog and a digital face that scale with the window.

#![forbid(unsafe_code)]

use std::f32::consts::TAU;

use retroui_app::{
    Align2, Application, Area, Border, Color, Entry, Image, Layout, LocalTime, Menu, Pos2, Rect,
    Role, Sense, System, TEXT_HEIGHT, Ui, Vec2, vec2,
};

/// The icon of the program: a wall clock.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// The clock program.
pub struct Clock {
    /// Shows hands instead of digits.
    analog: bool,
    /// Shows the seconds.
    seconds: bool,
    /// Shows the date: in the title of the analog clock, below the digits otherwise.
    date: bool,
    /// The time at the last frame.
    now: LocalTime,
}

impl Clock {
    /// Starts with hands that show the current time.
    pub fn new(system: &mut System) -> Self {
        Self {
            now: system.time(),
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
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::Analog => self.analog = true,
            Action::Digital => self.analog = false,
            Action::ToggleSeconds => self.seconds = !self.seconds,
            Action::ToggleDate => self.date = !self.date,
            Action::About => {
                system.about("Clock");
            }
        }
    }

    /// Draws the digits in the largest whole multiple of the pixel font that fits.
    fn paint_digital(&self, ui: &mut Ui, face: Rect) {
        let time = if self.seconds {
            self.now.seconds()
        } else {
            self.now.minutes()
        };
        let width = ui.text_width(&time);

        let lines = if self.date { 2.0 } else { 1.0 };
        let scale = (face.width() / (width + 8.0))
            .min(face.height() / (lines * TEXT_HEIGHT))
            .floor()
            .max(1.0);

        if !self.date {
            let center = face.center().round();
            ui.scaled_text(center, Align2::CENTER_CENTER, scale, &time, Color::BLACK);
            return;
        }

        let date_scale = (scale / 2.0).floor().max(1.0);
        let height = TEXT_HEIGHT * (scale + date_scale);
        let top = (face.center() - vec2(0.0, height / 2.0)).round();
        let below = top + vec2(0.0, TEXT_HEIGHT * scale);
        let date = self.now.date();
        ui.scaled_text(top, Align2::CENTER_TOP, scale, &time, Color::BLACK);
        ui.scaled_text(below, Align2::CENTER_TOP, date_scale, &date, Color::BLACK);
    }
}

impl Application for Clock {
    fn title(&self) -> String {
        if self.analog && self.date {
            format!("Clock - {}", self.now.date())
        } else {
            "Clock".into()
        }
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        Layout {
            border: Border::Sizable,
            client: vec2(220.0, 239.0),
            min_client: vec2(100.0, 80.0),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.now = ui.time();
        let (face, action) = ui.menu_bar(&self.menus());

        if let Some(action) = action {
            self.run(action, ui);
        }

        ui.clip(Some(face));
        ui.fill(face, Color::FACE);

        if self.analog {
            paint_analog(ui, face, self.now, self.seconds);
        } else {
            self.paint_digital(ui, face);
        }

        let label = self.now.minutes();
        ui.area(Area::new("face", face, Role::Label, &label).sense(Sense::Nothing));

        // Wake up right after the next full second.
        let millis = self.now.millisecond.min(1000);
        ui.repaint_after(f32::from(1001 - millis) / 1000.0);
    }
}

/// Angles of the hour, minute and second hand as fractions of a full turn from the top.
fn hands(time: LocalTime) -> [f32; 3] {
    let [hour, minute, second] = [time.hour, time.minute, time.second].map(f32::from);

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
fn paint_analog(ui: &mut Ui, face: Rect, time: LocalTime, seconds: bool) {
    let center = face.center().round();
    let radius = (face.size().min_elem() / 2.0 - 6.0).max(10.0);

    for minute in 0..60u8 {
        let mark = (center + direction(f32::from(minute) / 60.0) * radius).round();
        paint_mark(ui, mark, radius, minute % 5 == 0);
    }

    let [hour, minute, second] = hands(time);
    paint_hand(ui, center, direction(hour), radius * 0.6, radius * 0.07);
    paint_hand(ui, center, direction(minute), radius * 0.85, radius * 0.05);

    if seconds {
        let tip = center + direction(second) * radius * 0.85;
        ui.line([center, tip], 1.0, Color::BLACK);
    }
}

/// Draws the bevelled square of an hour or the dot of a minute.
fn paint_mark(ui: &mut Ui, center: Pos2, radius: f32, hour: bool) {
    if !hour {
        let dot = Rect::from_min_size(center, vec2(1.0, 1.0));
        ui.fill(dot, Color::SHADOW);
        ui.fill(dot.translate(vec2(1.0, 1.0)), Color::WHITE);
        return;
    }

    let half = (radius * 0.035).round().max(2.0);
    let square = Rect::from_center_size(center, Vec2::splat(2.0 * half));
    ui.fill(square.translate(vec2(1.0, 1.0)), Color::BLACK);
    ui.fill(square, Color::TEAL);
    ui.hline(square.min, square.width(), Color::WHITE);
    ui.vline(square.min, square.height(), Color::WHITE);
}

/// Draws a hand as a long diamond, lit from the top left.
fn paint_hand(ui: &mut Ui, center: Pos2, direction: Vec2, length: f32, width: f32) {
    let side = direction.rot90() * width.max(2.0);
    let corners = [
        center + direction * length,
        center + side,
        center - direction * length * 0.2,
        center - side,
    ];
    ui.polygon(&corners, Color::TEAL);

    for (index, from) in corners.into_iter().enumerate() {
        let to = corners[(index + 1) % corners.len()];
        let middle = from + (to - from) / 2.0;
        let outwards = middle - (center + direction * length * 0.4);
        let color = if outwards.x + outwards.y < 0.0 {
            Color::WHITE
        } else {
            Color::BLACK
        };
        ui.line([from, to], 1.0, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// At half past three in the afternoon the hour hand is between the three and the four.
    #[test]
    fn hands_point_at_the_time() {
        let [hour, minute, second] = hands(LocalTime {
            hour: 15,
            minute: 30,
            ..LocalTime::default()
        });

        assert!((hour - 3.5 / 12.0).abs() < 1e-6);
        assert!((minute - 0.5).abs() < 1e-6);
        assert!(second.abs() < 1e-6);
        assert!((direction(0.25) - vec2(1.0, 0.0)).length() < 1e-6);
    }
}
