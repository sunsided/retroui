//! The window manager: stacking order, focus, placement and the fit to the available area.
//!
//! It is used twice, like in the original: for the windows on the desktop, and for the program
//! groups inside of Program Manager. This module is plain state and geometry; [`frame`] draws it.
//!
//! The manager is responsive without resize events. A window remembers the rectangle the user
//! gave it and the size of the area back then. While the area has another size, the window is
//! moved and shrunk to fit on the fly, so it returns to its old place once there is room again.

mod frame;

use std::sync::atomic::{AtomicU64, Ordering};

use eframe::egui::{Pos2, Rect, Vec2, pos2, vec2};

use crate::{
    icons,
    program::{Border, Layout, Program},
};

pub use frame::Host;

/// Height of a title bar without the line below it.
pub const CAPTION: f32 = 18.0;
/// Distance between the corners of cascaded windows: a caption and a frame.
const CASCADE_STEP: f32 = CAPTION + 4.0;
/// Part of a title bar that has to stay inside of the area, so that the user can grab it.
const REACHABLE: f32 = 60.0;

/// Identifies a window for as long as the program runs, across all managers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WindowId(u64);

impl WindowId {
    /// Returns an identifier that was never used before.
    pub fn next() -> Self {
        /// The next free number.
        static NEXT: AtomicU64 = AtomicU64::new(0);

        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// How a window is currently shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Show {
    /// At its own place.
    Normal,
    /// Filling the whole area.
    Maximized,
    /// As an icon at the bottom. Remembers whether to restore to [`Show::Maximized`].
    Minimized {
        /// Whether the window was maximized before.
        maximized: bool,
    },
}

/// A place on the area, together with the conditions under which it was chosen.
#[derive(Clone, Copy, Debug)]
struct Placement {
    /// Outer rectangle, relative to the top left corner of the area.
    rect: Rect,
    /// Size of the area when the user chose `rect`, or `None` if nobody chose it yet.
    chosen_in: Option<Vec2>,
}

/// A window and the program inside of it.
pub struct Window<P: Program + ?Sized> {
    /// Its identity.
    pub id: WindowId,
    /// The program that draws the client area.
    pub program: Box<P>,
    /// The window that waits for this dialog. It stays directly below and cannot be used.
    pub owner: Option<WindowId>,
    /// Border style and size limits.
    layout: Layout,
    /// Where it belongs while [`Show::Normal`].
    placement: Placement,
    /// How it is shown.
    show: Show,
}

impl<P: Program + ?Sized> Window<P> {
    /// Whether the window is an icon.
    pub const fn is_minimized(&self) -> bool {
        matches!(self.show, Show::Minimized { .. })
    }

    /// The outer rectangle to draw in an area of size `area`, relative to the area.
    fn rect(&self, area: Vec2) -> Rect {
        if self.show == Show::Maximized {
            return Rect::from_min_size(Pos2::ZERO, area);
        }

        let rect = self.placement.rect;

        match self.placement.chosen_in {
            Some(chosen_in) if chosen_in == area => rect,
            None if self.layout.border == Border::Dialog => {
                let corner = ((area - rect.size()) / 2.0).floor().max(Vec2::ZERO);
                Rect::from_min_size(corner.to_pos2(), rect.size())
            }
            _ => contain(rect, area, self.layout.border == Border::Sizable),
        }
    }

    /// Moves the window to the rectangle the user chose, keeping the title bar reachable.
    fn place(&mut self, rect: Rect, area: Vec2) {
        let corner = pos2(
            rect.left()
                .min(area.x - REACHABLE)
                .max(REACHABLE - rect.width()),
            rect.top().min(area.y - CAPTION).max(0.0),
        );

        self.show = Show::Normal;
        self.placement = Placement {
            rect: Rect::from_min_size(corner.round(), rect.size().round()),
            chosen_in: Some(area),
        };
    }
}

/// Moves `rect` into an area of size `area`, and shrinks it if it is too large and `sizable`.
fn contain(rect: Rect, area: Vec2, sizable: bool) -> Rect {
    let size = if sizable {
        rect.size().min(area)
    } else {
        rect.size()
    };
    let corner = rect.min.to_vec2().min(area - size).max(Vec2::ZERO);

    Rect::from_min_size(corner.to_pos2(), size)
}

/// The stack of windows on an area.
pub struct Manager<P: Program + ?Sized> {
    /// All windows from back to front.
    windows: Vec<Window<P>>,
    /// How many windows were opened so far, which staggers their initial places.
    opened: u8,
    /// Where the window that is being dragged would land, relative to the area.
    drag: Option<Rect>,
    /// Size of the area in the last frame.
    area: Vec2,
}

impl<P: Program + ?Sized> Manager<P> {
    /// An empty area.
    pub const fn new() -> Self {
        Self {
            windows: Vec::new(),
            opened: 0,
            drag: None,
            area: Vec2::ZERO,
        }
    }

    /// Opens a window in front of all others, as a dialog of `owner` if there is one.
    pub fn open(&mut self, program: Box<P>, owner: Option<WindowId>) -> WindowId {
        let layout = program.layout();
        let offset = f32::from(self.opened % 6 + 1) * CASCADE_STEP;
        let id = WindowId::next();

        self.opened = self.opened.wrapping_add(1);
        self.windows.push(Window {
            id,
            program,
            owner,
            layout,
            placement: Placement {
                rect: Rect::from_min_size(
                    pos2(offset, offset),
                    frame::outer_size(layout.border, layout.client),
                ),
                chosen_in: None,
            },
            show: Show::Normal,
        });

        id
    }

    /// The front window, unless all are minimized.
    pub fn active(&self) -> Option<&Window<P>> {
        self.windows.last().filter(|window| !window.is_minimized())
    }

    /// Like [`Manager::active`], but mutable.
    pub fn active_mut(&mut self) -> Option<&mut Window<P>> {
        self.windows
            .last_mut()
            .filter(|window| !window.is_minimized())
    }

    /// All windows in the order they were opened.
    pub fn by_age(&self) -> Vec<&Window<P>> {
        let mut windows: Vec<_> = self.windows.iter().collect();
        windows.sort_unstable_by_key(|window| window.id);
        windows
    }

    /// Position of a window in the stack.
    fn position(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|window| window.id == id)
    }

    /// The window with the given identity, if it is still open.
    pub fn get_mut(&mut self, id: WindowId) -> Option<&mut Window<P>> {
        self.windows.iter_mut().find(|window| window.id == id)
    }

    /// The dialog that blocks a window, if any.
    pub fn dialog_of(&self, owner: WindowId) -> Option<WindowId> {
        let dialog = self.windows.iter().find(|w| w.owner == Some(owner));

        dialog.map(|window| window.id)
    }

    /// The window at the bottom of a chain of dialogs.
    fn root_of(&self, id: WindowId) -> WindowId {
        let window = self.windows.iter().find(|window| window.id == id);

        window
            .and_then(|window| window.owner)
            .map_or(id, |owner| self.root_of(owner))
    }

    /// Brings a window to the front without changing how it is shown, together with the windows
    /// it waits for or that wait for it.
    fn raise(&mut self, id: WindowId) {
        let mut next = Some(self.root_of(id));

        while let Some(id) = next {
            if let Some(position) = self.position(id) {
                let window = self.windows.remove(position);
                self.windows.push(window);
            }

            next = self.dialog_of(id);
        }
    }

    /// Changes the size of the client area and keeps the corner where it is.
    pub fn resize(&mut self, id: WindowId, client: Vec2) {
        let area = self.area;

        if let Some(window) = self.get_mut(id) {
            let corner = window.rect(area).min;
            window.layout.client = client;
            window.layout.min_client = client;
            let size = frame::outer_size(window.layout.border, client);
            window.place(Rect::from_min_size(corner, size), area);
        }
    }

    /// Brings a window to the front, and restores it if it is minimized.
    pub fn switch_to(&mut self, id: WindowId) {
        self.raise(id);

        if let Some(window) = self.get_mut(id)
            && let Show::Minimized { maximized } = window.show
        {
            window.show = if maximized {
                Show::Maximized
            } else {
                Show::Normal
            };
        }
    }

    /// Activates the window that has been in the back for longest.
    pub fn cycle(&mut self) {
        let next = self.windows.iter().find(|window| !window.is_minimized());

        if let Some(id) = next.map(|window| window.id) {
            self.raise(id);
        }
    }

    /// Shrinks a window to an icon and activates the next one. Does nothing to dialogs and to
    /// windows that wait for one.
    pub fn minimize(&mut self, id: WindowId) {
        let Some(position) = self.position(id) else {
            return;
        };

        if self.windows[position].layout.border == Border::Dialog
            || self.dialog_of(id).is_some()
            || self.windows[position].is_minimized()
        {
            return;
        }

        let mut window = self.windows.remove(position);
        window.show = Show::Minimized {
            maximized: window.show == Show::Maximized,
        };
        self.windows.insert(0, window);
    }

    /// Switches between the window's own place and the whole area.
    fn toggle_maximized(&mut self, id: WindowId) {
        if let Some(window) = self.get_mut(id)
            && window.layout.border == Border::Sizable
        {
            window.show = if window.show == Show::Maximized {
                Show::Normal
            } else {
                Show::Maximized
            };
        }
    }

    /// Removes a window and drops its program.
    pub fn remove(&mut self, id: WindowId) {
        self.windows.retain(|window| window.id != id);
    }

    /// Stacks all visible windows diagonally, each with its title bar showing.
    pub fn cascade(&mut self) {
        let area = self.free_area();
        let size = (area * 0.7).floor();
        // Start over in the corner once a window would stick out.
        let room = ((area - size).min_elem() / CASCADE_STEP).floor().max(0.0) + 1.0;
        let mut step = 0.0;

        for window in self.arrangeable() {
            let corner = Pos2::ZERO + Vec2::splat(step * CASCADE_STEP);
            window.arrange(Rect::from_min_size(corner, size), area);
            step = (step + 1.0) % room;
        }

        self.rechoose();
    }

    /// Lays all visible windows out in a grid without overlap.
    pub fn tile(&mut self) {
        let area = self.free_area();
        let count = self.arrangeable().count();
        let columns = (1..=count)
            .find(|columns| columns * columns >= count)
            .unwrap_or(1);

        for (index, window) in self.arrangeable().enumerate() {
            let column = index % columns;
            // The last columns have one window less if the grid is not full.
            let rows = (count - column).div_ceil(columns);
            let cell = vec2(area.x / small(columns), area.y / small(rows)).floor();
            let corner = pos2(cell.x * small(column), cell.y * small(index / columns));
            window.arrange(Rect::from_min_size(corner, cell), area);
        }

        self.rechoose();
    }

    /// The windows that cascading and tiling move, from back to front.
    fn arrangeable(&mut self) -> impl Iterator<Item = &mut Window<P>> {
        self.windows
            .iter_mut()
            .filter(|window| !window.is_minimized() && window.layout.border != Border::Dialog)
    }

    /// Size of the area above the icons of minimized windows.
    fn free_area(&self) -> Vec2 {
        let icons = self.windows.iter().any(Window::is_minimized);
        let reserved = if icons { icons::CELL.y } else { 0.0 };

        vec2(self.area.x, (self.area.y - reserved).max(CAPTION))
    }

    /// Records the arranged places as chosen for the whole area, not only the free part.
    fn rechoose(&mut self) {
        let area = self.area;

        for window in self.arrangeable() {
            window.placement.chosen_in = Some(area);
        }
    }
}

impl<P: Program + ?Sized> Window<P> {
    /// Moves the window to `rect`, or only its corner if its size is fixed.
    fn arrange(&mut self, rect: Rect, area: Vec2) {
        let rect = if self.layout.border == Border::Sizable {
            rect
        } else {
            Rect::from_min_size(rect.min, self.placement.rect.size())
        };

        self.place(contain(rect, area, false), area);
    }
}

/// Converts a number of windows, rows or columns.
fn small(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// The grid cell of the minimized window `index`: rows from the bottom left corner upwards.
fn icon_cell(index: usize, area: Vec2) -> Rect {
    let mut columns = 1;
    while small(columns + 1) * icons::CELL.x <= area.x {
        columns += 1;
    }

    let corner = pos2(
        small(index % columns) * icons::CELL.x,
        area.y - small(index / columns + 1) * icons::CELL.y,
    );

    Rect::from_min_size(corner, icons::CELL)
}

#[cfg(test)]
mod tests {
    use eframe::egui::Ui;

    use super::*;
    use crate::{icons::Icon, program::Shell};

    /// The area most tests use.
    const AREA: Vec2 = vec2(800.0, 600.0);

    /// A program that does nothing, in a window with the given border.
    struct Dummy(Border);

    impl Program for Dummy {
        fn title(&self) -> String {
            String::new()
        }

        fn icon(&self) -> Icon {
            Icon::Clock
        }

        fn layout(&self) -> Layout {
            Layout::fixed(self.0, vec2(300.0, 200.0))
        }

        fn ui(&mut self, _ui: &mut Ui, _shell: &mut Shell) {}
    }

    /// A manager with one window per border, and their identities.
    fn manager<const N: usize>(borders: [Border; N]) -> (Manager<Dummy>, [WindowId; N]) {
        let mut manager = Manager::new();
        manager.area = AREA;
        let ids = borders.map(|border| manager.open(Box::new(Dummy(border)), None));

        (manager, ids)
    }

    /// Identity of the active window.
    fn active(manager: &Manager<Dummy>) -> Option<WindowId> {
        manager.active().map(|window| window.id)
    }

    /// Minimizing hands the focus on, and switching back restores the window.
    #[test]
    fn minimize_and_switch_to() {
        let (mut manager, [first, second]) = manager([Border::Sizable; 2]);
        manager.toggle_maximized(second);

        manager.minimize(second);
        assert_eq!(active(&manager), Some(first));

        manager.minimize(first);
        assert_eq!(active(&manager), None);

        manager.switch_to(second);
        assert_eq!(active(&manager), Some(second));
        assert_eq!(manager.get_mut(second).unwrap().show, Show::Maximized);
    }

    /// A window and its dialogs stay together, and cannot be minimized while they wait.
    #[test]
    fn dialogs_stay_above_their_owner() {
        let (mut manager, [owner, other]) = manager([Border::Sizable; 2]);
        let dialog = manager.open(Box::new(Dummy(Border::Dialog)), Some(owner));
        let nested = manager.open(Box::new(Dummy(Border::Dialog)), Some(dialog));
        let order = |manager: &Manager<Dummy>| manager.windows.iter().map(|w| w.id).collect();
        let together: Vec<_> = vec![other, owner, dialog, nested];

        for id in [owner, dialog, nested] {
            manager.raise(other);
            manager.raise(id);
            let order: Vec<_> = order(&manager);
            assert_eq!(order, together);
        }

        manager.minimize(owner);
        assert_eq!(active(&manager), Some(nested));
    }

    /// Cycling visits every visible window.
    #[test]
    fn cycle_visits_all() {
        let (mut manager, [first, second, third]) = manager([Border::Sizable; 3]);

        let visited = [(); 3].map(|()| {
            manager.cycle();
            active(&manager).unwrap()
        });

        assert_eq!(visited, [first, second, third]);
    }

    /// A shrinking area pulls windows in, a growing one gives them their place back.
    #[test]
    fn windows_follow_the_area() {
        let (mut manager, [sizable, fixed]) = manager([Border::Sizable, Border::Fixed]);
        let chosen = Rect::from_min_size(pos2(450.0, 350.0), vec2(308.0, 227.0));
        let phone = vec2(200.0, 400.0);

        for id in [sizable, fixed] {
            let window = manager.get_mut(id).unwrap();
            let size = window.placement.rect.size();
            window.place(Rect::from_min_size(chosen.min, size), AREA);
        }

        let window = manager.get_mut(sizable).unwrap();
        let area = Rect::from_min_size(Pos2::ZERO, phone);
        assert!(area.contains_rect(window.rect(phone)));
        assert_eq!(window.rect(AREA).min, chosen.min);

        let window = manager.get_mut(fixed).unwrap();
        assert_eq!(window.rect(phone).size(), window.rect(AREA).size());
        assert!(window.rect(phone).left() >= 0.0, "control box is reachable");
    }

    /// Windows can be dragged over the edge, but never so far that they get lost.
    #[test]
    fn title_bar_stays_reachable() {
        let (mut manager, [id]) = manager([Border::Sizable]);
        let window = manager.get_mut(id).unwrap();

        for corner in [pos2(-5000.0, -5000.0), pos2(5000.0, 5000.0)] {
            window.place(Rect::from_min_size(corner, vec2(300.0, 200.0)), AREA);
            let rect = window.rect(AREA);
            assert!(rect.right() >= REACHABLE && rect.left() <= AREA.x - REACHABLE);
            assert!(rect.top() >= 0.0 && rect.top() <= AREA.y - CAPTION);
        }
    }

    /// Tiles cover the area without overlapping, also when the grid has a gap.
    #[test]
    fn tiles_do_not_overlap() {
        let (mut manager, _) = manager([Border::Sizable; 5]);
        manager.tile();

        let rects: Vec<_> = manager.windows.iter().map(|w| w.rect(AREA)).collect();
        for (index, a) in rects.iter().enumerate() {
            assert!(Rect::from_min_size(Pos2::ZERO, AREA).contains_rect(*a));
            assert!(rects[..index].iter().all(|b| !a.shrink(0.5).intersects(*b)));
        }

        let covered: f32 = rects.iter().map(Rect::area).sum();
        assert!(covered > 0.99 * AREA.x * AREA.y);
    }

    /// Many windows on a small area start over instead of leaving it.
    #[test]
    fn cascade_wraps() {
        let (mut manager, _) = manager([Border::Sizable; 40]);
        manager.cascade();

        let area = Rect::from_min_size(Pos2::ZERO, AREA);
        assert!(
            manager
                .windows
                .iter()
                .all(|w| area.contains_rect(w.rect(AREA)))
        );
    }

    /// Icons fill rows from the bottom and wrap on narrow areas.
    #[test]
    fn icons_wrap() {
        let area = vec2(2.5 * icons::CELL.x, 300.0);

        assert_eq!(icon_cell(1, area).left(), icons::CELL.x);
        assert_eq!(icon_cell(1, area).bottom(), 300.0);
        assert_eq!(icon_cell(2, area).left(), 0.0);
        assert_eq!(icon_cell(2, area).bottom(), 300.0 - icons::CELL.y);
    }
}
