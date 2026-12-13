//! A window full of program icons.

use retroui_app::{
    Bars, Drag, Image, Interaction, Key, Modifiers, Pos2, Rect, Ui, Vec2, pos2, vec2,
    windows::ICON_CELL,
};

/// Space between the border and the icons.
const MARGIN: f32 = 4.0;

/// A program that can be started.
pub struct Program {
    /// Its number at the desktop.
    number: usize,
    /// Label below the icon.
    name: String,
    /// The icon.
    icon: Image,
    /// The corner of the icon in the group, if the user has arranged the icons.
    place: Option<Pos2>,
}

impl Program {
    /// Reads the data of a message about a [`Topic::Program`](retroui_app::Topic::Program). Also
    /// returns the name of the group.
    pub fn parse(text: &str) -> Option<(Self, &str)> {
        let mut lines = text.splitn(4, '\n');
        let number = lines.next()?.parse().ok()?;
        let group = lines.next()?;
        let name = lines.next()?.into();
        let icon = lines.next()?.to_owned().into();

        let program = Self {
            number,
            name,
            icon,
            place: None,
        };

        Some((program, group))
    }

    /// The same at a place that was saved before.
    pub fn at(self, place: Option<Pos2>) -> Self {
        Self { place, ..self }
    }

    /// Label below the icon.
    pub fn name(&self) -> &str {
        &self.name
    }
}

/// An icon that follows the pointer.
struct Held {
    /// Index of its program.
    index: usize,
    /// Distance from its corner to the pointer.
    grip: Vec2,
    /// Its corner in the group.
    place: Pos2,
}

/// The contents of a program group.
pub struct Group {
    /// The programs. Never empty.
    programs: Vec<Program>,
    /// Index of the highlighted program.
    selected: usize,
    /// The icon that is being dragged.
    held: Option<Held>,
    /// What has happened to the places of the icons since they were saved.
    change: Option<Change>,
}

/// What the user has done to the places of icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// Moved the program with this index. All others got the places they had anyway.
    Moved(usize),
    /// Lined up all of them.
    LinedUp,
}

impl Group {
    /// A group with its first program.
    pub fn new(program: Program) -> Self {
        Self {
            programs: vec![program],
            selected: 0,
            held: None,
            change: None,
        }
    }

    /// Adds a program at the end.
    pub fn add(&mut self, program: Program) {
        self.programs.push(program);
    }

    /// Number of the highlighted program.
    pub fn selected(&self) -> usize {
        self.programs[self.selected].number
    }

    /// Lines the icons up in their original order again.
    pub fn arrange(&mut self) {
        for program in &mut self.programs {
            program.place = None;
        }

        self.held = None;
        self.change = Some(Change::LinedUp);
    }

    /// All names, with the places of those icons that the user has arranged.
    pub fn saved(&self) -> impl Iterator<Item = (&str, Option<Pos2>)> {
        let programs = self.programs.iter();

        programs.map(|program| (program.name(), program.place))
    }

    /// The names of the icons that the user has arranged, with their places.
    pub fn arranged(&self) -> impl Iterator<Item = (&str, Pos2)> {
        let programs = self.programs.iter();

        programs.filter_map(|program| Some((program.name(), program.place?)))
    }

    /// What has happened to the places of the icons since the last call.
    pub const fn take_change(&mut self) -> Option<Change> {
        self.change.take()
    }

    /// Draws the group. Returns the number of the program to start.
    pub fn show(&mut self, ui: &mut Ui) -> Option<usize> {
        let mut columns = 1;
        let mut right = MARGIN + 2.0 * ICON_CELL.x;
        while right <= ui.client().right() {
            columns += 1;
            right += ICON_CELL.x;
        }

        let places = self.places(columns);
        let by_key = self.handle_keys(ui, columns, &places);
        let by_click = self.show_icons(ui, places);

        by_key.or(by_click)
    }

    /// The corners of all icons in the group. Those without a place of their own fill rows of
    /// `columns`, as far as there is room between the others.
    fn places(&self, columns: usize) -> Vec<Pos2> {
        let taken: Vec<_> = self.arranged().map(|(_, place)| cell(place)).collect();
        let is_free = |corner: &Pos2| !taken.iter().any(|other| covers(*other, cell(*corner)));
        let mut free = (0_u16..)
            .flat_map(|row| (0..columns).map(move |column| (column, row)))
            .map(|(column, row)| {
                let column = f32::from(u16::try_from(column).unwrap_or(u16::MAX));
                pos2(MARGIN, MARGIN) + vec2(column, f32::from(row)) * ICON_CELL
            })
            .filter(is_free);
        let mut next = || free.next().unwrap_or(Pos2::ZERO);

        let programs = self.programs.iter();
        programs
            .map(|program| program.place.unwrap_or_else(&mut next))
            .collect()
    }

    /// Moves the highlight with the arrow keys and starts a program with Enter.
    fn handle_keys(&mut self, ui: &mut Ui, columns: usize, places: &[Pos2]) -> Option<usize> {
        let mut pressed = |key| ui.pressed(Modifiers::NONE, key);
        let is_arranged = self.arranged().next().is_some();
        let last = self.programs.len() - 1;
        let index = self.selected;

        for (key, direction, in_rows) in [
            (Key::ArrowRight, vec2(1.0, 0.0), (index + 1).min(last)),
            (Key::ArrowLeft, vec2(-1.0, 0.0), index.saturating_sub(1)),
            (
                Key::ArrowDown,
                vec2(0.0, 1.0),
                Some(index + columns)
                    .filter(|i| *i <= last)
                    .unwrap_or(index),
            ),
            (
                Key::ArrowUp,
                vec2(0.0, -1.0),
                index.checked_sub(columns).unwrap_or(index),
            ),
        ] {
            if pressed(key) {
                self.selected = if is_arranged {
                    neighbour(places, index, direction)
                } else {
                    in_rows
                };
            }
        }

        pressed(Key::Enter).then(|| self.selected())
    }

    /// Draws the icons at their `places`. Returns the number of the one with a double click.
    fn show_icons(&mut self, ui: &mut Ui, mut places: Vec<Pos2>) -> Option<usize> {
        let extent = places.iter().fold(Vec2::ZERO, |size, place| {
            size.max(cell(*place).max.to_vec2())
        });
        // Rows are made to fit, however narrow the group is.
        let width = if self.arranged().next().is_some() {
            extent.x
        } else {
            1.0
        };
        let size = vec2(width, extent.y);
        let view = ui.scroll("icons", ui.client(), size, [Bars::Auto, Bars::Auto]);
        let origin = view.origin.to_vec2();
        ui.clip(Some(view.visible));

        // The window becomes active when the button goes down. Without this, it would show its old
        // highlight until the button is released.
        if let Some(position) = ui.pressed_at(view.visible).filter(|_| ui.is_active())
            && let Some(index) = self
                .drawing_order()
                .into_iter()
                .rfind(|index| cell(places[*index]).contains(position - origin))
        {
            self.selected = index;
        }

        if let Some(held) = &mut self.held {
            if let Some(pointer) = ui.pointer().position {
                let place = pointer - origin - held.grip;
                held.place = within(place, view.visible.translate(-origin));
            }
            places[held.index] = held.place;
        }

        let mut started = None;
        for index in self.drawing_order() {
            let program = &self.programs[index];
            let is_selected = ui.is_active() && index == self.selected;
            let rect = cell(places[index]).translate(origin);
            let icon = ui.icon(index, rect, &program.icon, &program.name, is_selected);

            if icon.clicked() {
                self.selected = index;
            }

            if icon.double_clicked() {
                started = Some(program.number);
            }

            self.handle_drag(ui, index, &icon, &places, rect);
        }

        ui.clip(None);

        started
    }

    /// The indices of all programs. The icon that is being dragged, or else the highlighted one,
    /// comes last and lies on top.
    fn drawing_order(&self) -> Vec<usize> {
        let top = self.held.as_ref().map_or(self.selected, |held| held.index);
        let others = (0..self.programs.len()).filter(|index| *index != top);

        others.chain([top]).collect()
    }

    /// Picks up the icon with this index, which is at `rect` in the window, or puts it down. From
    /// then on all icons stay where they are.
    fn handle_drag(
        &mut self,
        ui: &mut Ui,
        index: usize,
        icon: &Interaction,
        places: &[Pos2],
        rect: Rect,
    ) {
        let is_held = self.held.as_ref().is_some_and(|held| held.index == index);

        match icon.drag {
            Drag::Started => {
                self.held = ui.pointer().origin.map(|origin| Held {
                    index,
                    grip: origin - rect.min,
                    place: places[index],
                });
                ui.repaint_after(0.0);
            }
            Drag::Stopped | Drag::None if is_held => {
                self.held = None;
                self.change = Some(Change::Moved(index));

                for (program, place) in self.programs.iter_mut().zip(places) {
                    program.place = Some(*place);
                }
            }
            _ => {}
        }
    }
}

/// The space of an icon whose corner is at `place`.
fn cell(place: Pos2) -> Rect {
    Rect::from_min_size(place, ICON_CELL)
}

/// Whether two icons lie on each other, and not just next to each other.
fn covers(a: Rect, b: Rect) -> bool {
    a.intersect(b).is_positive()
}

/// The place closest to `place` where an icon is completely in `visible`, if that is large enough.
fn within(place: Pos2, visible: Rect) -> Pos2 {
    let last = (visible.max - ICON_CELL).max(visible.min);

    place.clamp(visible.min, last).round()
}

/// The index of the closest icon in a direction. Those straight ahead are preferred.
fn neighbour(places: &[Pos2], from: usize, direction: Vec2) -> usize {
    let distance = |place: &Pos2| {
        let way = *place - places[from];
        let ahead = way.dot(direction);
        let aside = way.dot(direction.rot90()).abs();

        (ahead > 0.0 && aside <= 2.0 * ahead).then_some(ahead + 2.0 * aside)
    };
    let candidates = places.iter().enumerate();

    candidates
        .filter_map(|(index, place)| Some((index, distance(place)?)))
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map_or(from, |(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Programs without a place fill the gaps between those that have one, and the arrow keys find
    /// the closest icon.
    #[test]
    fn places_and_neighbours() {
        let program = |number: usize| {
            let text = format!("{number}\nGroup\nName\n0");
            Program::parse(&text).expect("the text is complete").0
        };
        let mut group = Group::new(program(0));
        group.add(program(1).at(Some(pos2(10.0, 10.0))));
        group.add(program(2));

        let [width, height] = [ICON_CELL.x, ICON_CELL.y];
        let places = group.places(3);
        assert_eq!(places[0], pos2(MARGIN + 2.0 * width, MARGIN));
        assert_eq!(places[2], pos2(MARGIN + 2.0 * width, MARGIN + height));

        assert_eq!(neighbour(&places, 1, vec2(1.0, 0.0)), 0);
        assert_eq!(neighbour(&places, 0, vec2(0.0, 1.0)), 2);
        assert_eq!(neighbour(&places, 2, vec2(0.0, 1.0)), 2);

        group.arrange();
        assert_eq!(group.places(3)[1], pos2(MARGIN + width, MARGIN));
        assert_eq!(group.places(1)[2], pos2(MARGIN, MARGIN + 2.0 * height));
    }
}
