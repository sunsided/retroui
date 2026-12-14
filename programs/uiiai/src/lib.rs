//! uiiai.
//!
//! A cat that stands around, spins while it sings, and stands around again.
#![forbid(unsafe_code)]

mod cat;
mod voice;

use retroui_app::{
    Align2, Application, Area, Border, Closing, Color, Entry, Image, Layout, MENU_HEIGHT, Menu,
    Role, System, Ui, pos2, vec2,
};

use cat::SIZE;
use voice::RATE;

/// The icon of the program.
pub const ICON: Image = Image::new(include_str!("../assets/icon.txt"));

/// From how many sides the cat can be seen.
const VIEWS: u16 = 16;
/// The side from which it is seen while it stands.
const FRONT: u16 = 2;
/// How often it turns around during a song.
const TURNS: u16 = 5;
/// How many seconds it stands between two songs.
const REST: f64 = 1.2;
/// Space around the cat.
const MARGIN: f32 = 16.0;

/// The entries of the menu bar.
#[derive(Clone, Copy)]
enum Action {
    /// Turn the sound on or off.
    Sound,
    /// Close the window.
    Exit,
    /// Show the version.
    About,
}

/// What the cat does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mood {
    /// It stands.
    Calm,
    /// It spins and sings.
    Wild,
}

/// The program.
pub struct Uiiai {
    /// What the cat does now.
    mood: Mood,
    /// Since when. `None` before the window was drawn.
    since: Option<f64>,
    /// Its song.
    song: Vec<u8>,
    /// Whether it can be heard.
    has_sound: bool,
}

impl Default for Uiiai {
    fn default() -> Self {
        Self::new()
    }
}

impl Uiiai {
    /// A cat that is calm for now.
    #[must_use]
    pub fn new() -> Self {
        Self {
            mood: Mood::Calm,
            since: None,
            song: voice::sing(),
            has_sound: true,
        }
    }

    /// Whether the cat spins.
    #[must_use]
    pub fn is_spinning(&self) -> bool {
        self.mood == Mood::Wild
    }

    /// How many seconds the cat stays as it is.
    fn duration(&self) -> f64 {
        match self.mood {
            Mood::Calm => REST,
            Mood::Wild => {
                let samples = u32::try_from(self.song.len()).expect("the song is short");
                f64::from(samples) / f64::from(RATE)
            }
        }
    }

    /// The menu bar in its current state.
    fn menus(&self) -> [Menu<Action>; 2] {
        [
            Menu {
                title: "&Cat",
                entries: vec![
                    Entry::new("&Sound", Action::Sound).checked(self.has_sound),
                    Entry::separator(),
                    Entry::new("E&xit", Action::Exit),
                ],
            },
            Menu {
                title: "&Help",
                entries: vec![Entry::new("&About uiiai...", Action::About)],
            },
        ]
    }

    /// Carries out a menu action.
    fn run(&mut self, action: Action, system: &mut System) {
        match action {
            Action::Sound => {
                self.silence(system);
                self.has_sound = !self.has_sound;
            }
            Action::Exit => {
                self.silence(system);
                system.close();
            }
            Action::About => system.about("uiiai"),
        }
    }

    /// Stops the song, but not a sound of another program.
    fn silence(&self, system: &mut System) {
        if self.is_spinning() && self.has_sound {
            system.play(RATE.into(), &[]);
        }
    }

    /// Changes the mood if it is time for that. Returns the side from which the cat is seen.
    fn advance(&mut self, ui: &mut Ui) -> u16 {
        let now = ui.now();
        let since = *self.since.get_or_insert(now);

        if now - since >= self.duration() {
            self.since = Some(now);
            self.mood = match self.mood {
                Mood::Calm => Mood::Wild,
                Mood::Wild => Mood::Calm,
            };
            if self.is_spinning() && self.has_sound {
                ui.play(RATE.into(), &self.song);
            }
        }

        let passed = now - self.since.unwrap_or(now);
        let left = self.duration() - passed;
        if !self.is_spinning() {
            ui.repaint_after(seconds(left));
            return FRONT;
        }

        let steps = f64::from(TURNS * VIEWS);
        let step = self.duration() / steps;
        ui.repaint_after(seconds(step.min(left)));

        (FRONT + whole(passed / step)) % VIEWS
    }
}

impl Application for Uiiai {
    fn title(&self) -> String {
        "uiiai".into()
    }

    fn icon(&self) -> Image {
        ICON
    }

    fn layout(&self) -> Layout {
        let side = f32::from(SIZE) + 2.0 * MARGIN;

        Layout::fixed(Border::Fixed, vec2(side, MENU_HEIGHT + side + MARGIN))
    }

    fn ui(&mut self, ui: &mut Ui) {
        let (room, action) = ui.menu_bar(&self.menus());
        if let Some(action) = action {
            self.run(action, ui);
        }

        let view = self.advance(ui);
        let label = if self.is_spinning() {
            "Spinning cat"
        } else {
            "Standing cat"
        };

        ui.fill(room, Color::WHITE);
        ui.area(Area::new("cat", room, Role::Canvas, label));
        let corner = room.min + vec2(MARGIN, MARGIN);
        ui.images(("view", view), &[corner], || {
            cat::view(f32::from(view) / f32::from(VIEWS))
        });
        if self.is_spinning() {
            let place = pos2(room.center().x, room.bottom() - MARGIN);
            ui.text(place, Align2::CENTER_CENTER, "u i i a i", Color::BLACK);
        }
    }

    fn on_close(&mut self, system: &mut System) -> Closing {
        self.silence(system);

        Closing::Close
    }
}

/// Seconds for [`System::repaint_after`].
fn seconds(value: f64) -> f32 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a tiny difference does not matter"
    )]
    let seconds = value.max(0.0) as f32;

    seconds
}

/// The whole part of a small number that is not negative.
fn whole(value: f64) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "there are less than 100 steps in a song"
    )]
    let whole = value as u16;

    whole
}
