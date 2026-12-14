//! The stack of windows and everything the user can do to it.

use std::mem;

use emath::{Pos2, Rect, Vec2, pos2, vec2};

use crate::{
    Border, Edge, Grip, Layout, Metrics, Show, Window, WindowId,
    layout::{Item, group, layout},
    magnet::{pull_edge, pull_window},
    metrics::resize,
    seam::Seam,
};

/// A window that is not minimized, and where its parts are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visible {
    /// Its identity, see [`Manager::get_mut`].
    pub id: WindowId,
    /// The window at the bottom of its chain of dialogs, or the window itself.
    pub root: WindowId,
    /// The whole window with its border.
    pub rect: Rect,
    /// The title bar.
    pub caption: Rect,
    /// The part for the contents.
    pub client: Rect,
    /// Whether this is the active window. At most one is.
    pub active: bool,
    /// Whether the window waits for a dialog and must not react to the user.
    pub blocked: bool,
}

impl Visible {
    /// The same window, with all rectangles moved by `offset`.
    #[must_use]
    pub fn translate(self, offset: Vec2) -> Self {
        Self {
            rect: self.rect.translate(offset),
            caption: self.caption.translate(offset),
            client: self.client.translate(offset),
            ..self
        }
    }
}

/// The stack of windows on an area.
#[derive(Debug)]
pub struct Manager<T> {
    /// The sizes of frames and icons.
    metrics: Metrics,
    /// All windows from back to front.
    windows: Vec<Window<T>>,
    /// How many windows were opened so far, which staggers their initial places.
    opened: u8,
    /// The windows that are being dragged, and where they would land.
    dragged: Vec<(WindowId, Rect)>,
    /// Size of the area, see [`Manager::set_area`].
    area: Vec2,
}

impl<T> Manager<T> {
    /// An area without windows. Nothing has a useful place before [`Manager::set_area`].
    #[must_use]
    pub const fn new(metrics: Metrics) -> Self {
        Self {
            metrics,
            windows: Vec::new(),
            opened: 0,
            dragged: Vec::new(),
            area: Vec2::ZERO,
        }
    }

    /// Tells how large the area is. May be called in every frame.
    pub const fn set_area(&mut self, size: Vec2) {
        self.area = size;
    }

    /// Opens a window in front of all others, as a dialog of `owner` if there is one.
    pub fn open(&mut self, content: T, layout: Layout, owner: Option<WindowId>) -> WindowId {
        let offset = f32::from(self.opened % 6 + 1) * self.metrics.cascade_step();
        let window = Window::new(content, layout, owner, offset, &self.metrics);
        let id = window.id();

        self.opened = self.opened.wrapping_add(1);
        self.windows.push(window);

        id
    }

    /// What the layout needs to know of the windows, from back to front.
    fn items(&self) -> Vec<Item> {
        let item = |window: &Window<T>| window.item(self.area, &self.metrics);

        self.windows.iter().map(item).collect()
    }

    /// Where the windows belong while [`Show::Normal`], from back to front.
    fn places(&self) -> Vec<Rect> {
        layout(&self.items(), self.area, self.metrics.caption)
    }

    /// Where a window is now, not counting that it may be an icon.
    fn rect(&self, id: WindowId) -> Option<Rect> {
        let position = self.position(id)?;

        if self.windows[position].show == Show::Maximized {
            return Some(Rect::from_min_size(Pos2::ZERO, self.area));
        }

        self.places().get(position).copied()
    }

    /// Moves a window to the rectangle that the user chose. What was attached to it before stays
    /// where it is, and what it touches now is attached.
    fn place(&mut self, id: WindowId, rect: Rect) {
        self.detach(id);
        let (area, caption) = (self.area, self.metrics.caption);

        if let Some(window) = self.get_mut(id) {
            window.place(rect, area, caption);
        }

        self.attach(id);
    }

    /// Makes a window and those attached to it independent of how they were placed together, so
    /// that the others do not move when it leaves.
    fn detach(&mut self, id: WindowId) {
        self.settle_group(id, &self.items());
    }

    /// Attaches a window to all that it touches now. Only windows that were placed in an area of
    /// the same size can be attached.
    fn attach(&mut self, id: WindowId) {
        let mut items = self.items();

        for (item, rect) in items.iter_mut().zip(self.places()) {
            item.rect = rect;
            item.chosen_in = self.area;
        }

        self.settle_group(id, &items);
    }

    /// The windows as if all were placed where they are now. Only those that are shown at their
    /// own place are magnetic.
    fn current_items(&self) -> Vec<Item> {
        let mut items = self.items();

        for ((item, rect), window) in items.iter_mut().zip(self.places()).zip(&self.windows) {
            item.rect = rect;
            item.chosen_in = self.area;
            item.magnetic &= window.show == Show::Normal;
        }

        items
    }

    /// Records the current places of the group of a window as chosen in the current area.
    fn settle_group(&mut self, id: WindowId, items: &[Item]) {
        let Some(position) = self.position(id) else {
            return;
        };
        let places = self.places();

        for member in group(items, position) {
            self.windows[member].settle(places[member], self.area);
        }
    }

    /// The windows to draw, from back to front.
    #[must_use]
    pub fn visible(&self) -> Vec<Visible> {
        let active = self.active().map(Window::id);

        self.windows
            .iter()
            .zip(self.places())
            .filter(|(window, _)| !window.is_minimized())
            .map(|(window, place)| {
                let (rect, border) = if window.show == Show::Maximized {
                    (Rect::from_min_size(Pos2::ZERO, self.area), 0.0)
                } else {
                    (place, self.metrics.border(window.border()))
                };
                let (caption, client) = self.metrics.split(rect.shrink(border));

                Visible {
                    id: window.id(),
                    root: self.root_of(window.id()),
                    rect,
                    caption,
                    client,
                    active: active == Some(window.id()),
                    blocked: self.dialog_of(window.id()).is_some(),
                }
            })
            .collect()
    }

    /// The minimized windows and the places of their icons, in rows from the bottom left corner
    /// upwards.
    pub fn minimized(&self) -> impl Iterator<Item = (&Window<T>, Rect)> {
        self.by_age()
            .into_iter()
            .filter(|window| window.is_minimized())
            .enumerate()
            .map(|(index, window)| (window, icon_cell(index, self.metrics.icon, self.area)))
    }

    /// The topmost window at a position, not counting icons.
    #[must_use]
    pub fn window_at(&self, position: Pos2) -> Option<WindowId> {
        self.visible()
            .iter()
            .rev()
            .find(|window| window.rect.contains(position))
            .map(|window| window.id)
    }

    /// The part of the border at a position by which the user can resize the window, if any.
    #[must_use]
    pub fn edge_at(&self, id: WindowId, position: Pos2) -> Option<Edge> {
        let window = self.get(id)?;
        let is_sizable = window.border() == Border::Sizable && window.show == Show::Normal;

        if !is_sizable {
            return None;
        }

        self.metrics.edge_at(self.rect(id)?, position)
    }

    /// Moves or resizes the outline of a window, where `delta` is the way of the pointer since
    /// the button went down. The window itself follows in [`Manager::drop_dragged`].
    ///
    /// A border between attached windows resizes those on both sides.
    ///
    /// Does nothing unless the window is [`Show::Normal`], and, for its border, sizable.
    pub fn drag(&mut self, id: WindowId, grip: Grip, delta: Vec2) {
        let Some(window) = self.get(id).filter(|window| window.show == Show::Normal) else {
            return;
        };
        let Some(rect) = self.rect(id) else {
            return;
        };
        self.dragged = match grip {
            // Dialogs do not attach to anything.
            Grip::Caption if window.border() == Border::Dialog => vec![(id, rect.translate(delta))],
            Grip::Caption => {
                let others = self.magnets(|index| self.windows[index].id() != id);
                let (area, reach) = (self.area, self.metrics.magnet);
                vec![(id, pull_window(rect.translate(delta), &others, area, reach))]
            }
            Grip::Border(edge) if window.border() == Border::Sizable => {
                self.drag_border(id, edge, delta)
            }
            Grip::Border(_) => return,
        };
    }

    /// Finds the new places of a window whose border is dragged, and of those that share it.
    fn drag_border(&self, id: WindowId, edge: Edge, delta: Vec2) -> Vec<(WindowId, Rect)> {
        let items = self.current_items();
        let Some(start) = self.position(id) else {
            return Vec::new();
        };
        let seams = [
            Seam::new(&items, start, 0, edge.0),
            Seam::new(&items, start, 1, edge.1),
        ];
        let moves = |index: usize| seams.iter().any(|seam| seam.contains(index));

        let Item { rect, min, .. } = items[start];
        let min = min.unwrap_or(Vec2::INFINITY).min(rect.size());
        let resized = resize(rect, edge, delta, min);
        let others = self.magnets(|index| !moves(index));
        let reach = self.metrics.magnet;
        let target = pull_edge(resized, edge, &others, self.area, min, reach);

        let mut rects: Vec<_> = items.iter().map(|item| item.rect).collect();
        for seam in &seams {
            seam.apply(&items, target, &mut rects);
        }

        (0..items.len())
            .filter(|index| moves(*index))
            .map(|index| (self.windows[index].id(), rects[index]))
            .collect()
    }

    /// The windows that attract a dragged one, out of those whose index passes the `filter`.
    fn magnets(&self, filter: impl Fn(usize) -> bool) -> Vec<Rect> {
        let items = self.current_items();

        items
            .iter()
            .enumerate()
            .filter(|(index, item)| item.magnetic && filter(*index))
            .map(|(_, item)| item.rect)
            .collect()
    }

    /// Where the windows that are being dragged would land if the user let go now: one, or all
    /// that share the dragged border.
    pub fn outlines(&self) -> impl Iterator<Item = Rect> {
        self.dragged.iter().map(|(_, outline)| *outline)
    }

    /// Ends [`Manager::drag`] and moves the windows to their outlines.
    pub fn drop_dragged(&mut self) {
        for (id, outline) in mem::take(&mut self.dragged) {
            self.place(id, outline);
        }
    }

    /// The front window, unless all are minimized.
    #[must_use]
    pub fn active(&self) -> Option<&Window<T>> {
        self.windows.last().filter(|window| !window.is_minimized())
    }

    /// All windows in the order they were opened.
    #[must_use]
    pub fn by_age(&self) -> Vec<&Window<T>> {
        let mut windows: Vec<_> = self.windows.iter().collect();
        windows.sort_unstable_by_key(|window| window.id());
        windows
    }

    /// Position of a window in the stack.
    fn position(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|window| window.id() == id)
    }

    /// The window with the given identity, if it is still open.
    #[must_use]
    pub fn get(&self, id: WindowId) -> Option<&Window<T>> {
        self.windows.iter().find(|window| window.id() == id)
    }

    /// Like [`Manager::get`], but mutable.
    pub fn get_mut(&mut self, id: WindowId) -> Option<&mut Window<T>> {
        self.windows.iter_mut().find(|window| window.id() == id)
    }

    /// The dialog that blocks a window, if any.
    #[must_use]
    pub fn dialog_of(&self, owner: WindowId) -> Option<WindowId> {
        let dialog = self.windows.iter().find(|w| w.owner() == Some(owner));

        dialog.map(Window::id)
    }

    /// The window at the bottom of a chain of dialogs.
    fn root_of(&self, id: WindowId) -> WindowId {
        self.get(id)
            .and_then(Window::owner)
            .map_or(id, |owner| self.root_of(owner))
    }

    /// Brings a window to the front without changing how it is shown, together with the windows
    /// it waits for or that wait for it.
    pub fn raise(&mut self, id: WindowId) {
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
        let Some(corner) = self.rect(id).map(|rect| rect.min) else {
            return;
        };
        let metrics = self.metrics;

        if let Some(window) = self.get_mut(id) {
            window.layout.client = client;
            window.layout.min_client = client;
            let size = metrics.outer_size(window.border(), client);
            self.place(id, Rect::from_min_size(corner, size));
        }
    }

    /// Moves a window as if the user had done that. The size of the area must be known, see
    /// [`Manager::set_area`].
    pub fn move_to(&mut self, id: WindowId, corner: Pos2) {
        if let Some(rect) = self.rect(id) {
            self.place(id, Rect::from_min_size(corner, rect.size()));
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

    /// Takes back [`Show::Maximized`] or [`Show::Minimized`], and activates the window.
    pub fn restore(&mut self, id: WindowId) {
        if self.get(id).is_some_and(|w| w.show == Show::Maximized) {
            self.toggle_maximized(id);
        }

        self.switch_to(id);
    }

    /// Activates the window that has been in the back for longest.
    pub fn cycle(&mut self) {
        let next = self.windows.iter().find(|window| !window.is_minimized());

        if let Some(id) = next.map(Window::id) {
            self.raise(id);
        }
    }

    /// Shrinks a window to an icon and activates the next one. Does nothing to dialogs and to
    /// windows that wait for one.
    pub fn minimize(&mut self, id: WindowId) {
        let Some(position) = self.position(id) else {
            return;
        };

        if self.windows[position].border() == Border::Dialog
            || self.dialog_of(id).is_some()
            || self.windows[position].is_minimized()
        {
            return;
        }

        self.cancel_drag(id);
        let mut window = self.windows.remove(position);
        window.show = Show::Minimized {
            maximized: window.show == Show::Maximized,
        };
        self.windows.insert(0, window);
    }

    /// Switches between the window's own place and the whole area. Only for sizable windows.
    pub fn toggle_maximized(&mut self, id: WindowId) {
        if let Some(window) = self.get_mut(id)
            && window.border() == Border::Sizable
        {
            window.show = if window.show == Show::Maximized {
                Show::Normal
            } else {
                Show::Maximized
            };
        }
    }

    /// Removes a window and drops its contents.
    pub fn remove(&mut self, id: WindowId) {
        self.cancel_drag(id);
        self.detach(id);
        self.windows.retain(|window| window.id() != id);
    }

    /// Forgets the outlines if a window goes away while it is dragged.
    fn cancel_drag(&mut self, id: WindowId) {
        if self.dragged.iter().any(|(dragged, _)| *dragged == id) {
            self.dragged.clear();
        }
    }

    /// Stacks all visible windows diagonally, each with its title bar showing.
    pub fn cascade(&mut self) {
        let area = self.free_area();
        let size = (area * 0.7).floor();
        let (step_size, caption) = (self.metrics.cascade_step(), self.metrics.caption);
        // Start over in the corner once a window would stick out.
        let room = ((area - size).min_elem() / step_size).floor().max(0.0) + 1.0;
        let mut step = 0.0;

        for window in self.arrangeable() {
            let corner = Pos2::ZERO + Vec2::splat(step * step_size);
            window.arrange(Rect::from_min_size(corner, size), area, caption);
            step = (step + 1.0) % room;
        }

        self.rechoose();
    }

    /// Lays all visible windows out in a grid without overlap.
    pub fn tile(&mut self) {
        let area = self.free_area();
        let caption = self.metrics.caption;
        let count = self.arrangeable().count();
        let columns = (1..=count)
            .find(|columns| columns * columns >= count)
            .unwrap_or(1);

        for (index, window) in self.arrangeable().enumerate() {
            let column = index % columns;
            // The last columns have one window less if the grid is not full.
            let rows = (count - column).div_ceil(columns);
            let row = index / columns;
            // The corners are rounded, not the sizes, so that the tiles touch and fill the area.
            let corner = |column, row| {
                let share = vec2(small(column) / small(columns), small(row) / small(rows));
                (area * share).round().to_pos2()
            };
            let cell = Rect::from_min_max(corner(column, row), corner(column + 1, row + 1));
            window.arrange(cell, area, caption);
        }

        self.rechoose();
    }

    /// The windows that cascading and tiling move, from back to front.
    fn arrangeable(&mut self) -> impl Iterator<Item = &mut Window<T>> {
        self.windows
            .iter_mut()
            .filter(|window| !window.is_minimized() && window.border() != Border::Dialog)
    }

    /// Size of the area above the icons of minimized windows.
    fn free_area(&self) -> Vec2 {
        let icons = self.windows.iter().any(Window::is_minimized);
        let reserved = if icons { self.metrics.icon.y } else { 0.0 };

        vec2(
            self.area.x,
            (self.area.y - reserved).max(self.metrics.caption),
        )
    }

    /// Records the arranged places as chosen for the whole area, not only the free part.
    fn rechoose(&mut self) {
        let area = self.area;

        for window in self.arrangeable() {
            window.rechoose(area);
        }
    }
}

/// Converts a number of windows, rows or columns.
fn small(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

/// The grid cell of the minimized window `index`: rows from the bottom left corner upwards.
fn icon_cell(index: usize, icon: Vec2, area: Vec2) -> Rect {
    let mut columns = 1;
    while small(columns + 1) * icon.x <= area.x {
        columns += 1;
    }

    let corner = pos2(
        small(index % columns) * icon.x,
        area.y - small(index / columns + 1) * icon.y,
    );

    Rect::from_min_size(corner, icon)
}

#[cfg(test)]
mod tests {
    use emath::pos2;

    use super::*;
    use crate::{layout::REACHABLE, metrics::tests::METRICS};

    /// The area most tests use.
    const AREA: Vec2 = vec2(800.0, 600.0);

    /// A window of medium size with the given border.
    fn layout(border: Border) -> Layout {
        Layout::fixed(border, vec2(300.0, 200.0))
    }

    /// A manager with one window per border, and their identities.
    fn manager<const N: usize>(borders: [Border; N]) -> (Manager<()>, [WindowId; N]) {
        let mut manager = Manager::new(METRICS);
        manager.set_area(AREA);
        let ids = borders.map(|border| manager.open((), layout(border), None));

        (manager, ids)
    }

    /// Where a window is once the area has the given size.
    fn rect_in(manager: &mut Manager<()>, id: WindowId, area: Vec2) -> Rect {
        manager.set_area(area);

        manager.rect(id).unwrap()
    }

    /// Places windows that can become as small as 50x50.
    fn row<const N: usize>(rects: [Rect; N]) -> (Manager<()>, [WindowId; N]) {
        let (mut manager, ids) = manager([Border::Sizable; N]);

        for (id, rect) in ids.into_iter().zip(rects) {
            manager.get_mut(id).unwrap().layout.min_client = vec2(42.0, 23.0);
            manager.place(id, rect);
        }

        (manager, ids)
    }

    /// Identity of the active window.
    fn active(manager: &Manager<()>) -> Option<WindowId> {
        manager.active().map(Window::id)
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
        let dialog = manager.open((), layout(Border::Dialog), Some(owner));
        let nested = manager.open((), layout(Border::Dialog), Some(dialog));
        let order = |manager: &Manager<()>| manager.windows.iter().map(Window::id).collect();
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
        let corner = pos2(450.0, 350.0);
        let phone = vec2(200.0, 400.0);

        for id in [sizable, fixed] {
            let size = manager.rect(id).unwrap().size();
            manager.place(id, Rect::from_min_size(corner, size));
        }

        let area = Rect::from_min_size(Pos2::ZERO, phone);
        assert!(area.contains_rect(rect_in(&mut manager, sizable, phone)));
        assert_eq!(rect_in(&mut manager, sizable, AREA).min, corner);

        let large = rect_in(&mut manager, fixed, AREA);
        let small = rect_in(&mut manager, fixed, phone);
        assert_eq!(small.size(), large.size());
        assert!(small.left() >= 0.0, "control box is reachable");
    }

    /// Dragging moves only an outline until the user lets go, and respects the border style.
    #[test]
    fn dragging() {
        let (mut manager, [fixed, sizable]) = manager([Border::Fixed, Border::Sizable]);
        let before = manager.visible()[1].rect;
        let delta = vec2(40.0, 10.0);

        manager.drag(sizable, Grip::Border((1, 0)), delta);
        assert_eq!(manager.visible()[1].rect, before);
        manager.drop_dragged();
        let resized = manager.visible()[1].rect;
        assert_eq!(resized.size(), before.size() + vec2(40.0, 0.0));
        assert_eq!(manager.outlines().count(), 0);

        manager.drag(fixed, Grip::Border((1, 0)), delta);
        assert_eq!(manager.outlines().count(), 0, "the size is fixed");
        manager.drag(fixed, Grip::Caption, delta);
        manager.remove(fixed);
        assert_eq!(manager.outlines().count(), 0, "the window is gone");
    }

    /// Frames leave exactly the requested room for the contents, and none when maximized.
    #[test]
    fn frames_fit_their_contents() {
        let (mut manager, [id, ..]) = manager([Border::Sizable, Border::Fixed, Border::Dialog]);

        for window in manager.visible() {
            assert_eq!(window.client.size(), vec2(300.0, 200.0));
        }

        manager.switch_to(id);
        manager.toggle_maximized(id);
        let window = manager.visible()[2];
        assert_eq!(window.rect.size(), AREA);
        assert_eq!(window.client.height(), AREA.y - METRICS.caption - 1.0);
        assert_eq!(window.client.width(), AREA.x);
        assert_eq!(manager.edge_at(id, pos2(0.0, 0.0)), None);
    }

    /// Windows keep their share of the free space: those at an edge stick to it, centred ones
    /// stay centred, and an overhang keeps its length.
    #[test]
    fn windows_keep_their_share_of_the_free_space() {
        let size = vec2(300.0, 200.0);
        let (mut manager, [id]) = manager([Border::Sizable]);

        // In the area of 800x600, 500x400 are free. Afterwards it is 1000x100.
        for (chosen, expected) in [
            (pos2(0.0, 0.0), pos2(0.0, 0.0)),
            (pos2(250.0, 200.0), pos2(500.0, 50.0)),
            (pos2(100.0, 300.0), pos2(200.0, 75.0)),
            (pos2(500.0, 400.0), pos2(1000.0, 100.0)),
            (pos2(650.0, 500.0), pos2(1150.0, 200.0)),
            (pos2(-100.0, 0.0), pos2(-100.0, 0.0)),
        ] {
            manager.set_area(AREA);
            manager.place(id, Rect::from_min_size(chosen, size));
            let rect = rect_in(&mut manager, id, vec2(1300.0, 300.0));
            assert_eq!(rect, Rect::from_min_size(expected, size));
            assert_eq!(rect_in(&mut manager, id, AREA).min, chosen);
        }
    }

    /// A change of the area by a pixel never moves a window further than that, and no window
    /// gets lost on small areas.
    #[test]
    fn windows_do_not_jump() {
        let (mut manager, [id]) = manager([Border::Sizable]);

        for corner in [pos2(650.0, 500.0), pos2(120.0, 90.0), pos2(-200.0, 399.0)] {
            let chosen = Rect::from_min_size(corner, vec2(300.0, 200.0));
            manager.set_area(AREA);
            manager.place(id, chosen);
            let mut last = None;

            for side in (100..1500).map(small) {
                let rect = rect_in(&mut manager, id, vec2(side, side));
                assert!(rect.left() <= side - REACHABLE && rect.right() >= REACHABLE);
                assert!(rect.top() >= 0.0 && rect.top() <= side - METRICS.caption);

                let moved = last.map_or(Vec2::ZERO, |last: Pos2| (rect.min - last).abs());
                assert!(moved.max_elem() <= 1.0, "{corner} jumps at {side}");
                last = Some(rect.min);
            }
        }
    }

    /// Tiles touch, so they keep filling an area that changes its size, however odd it is.
    #[test]
    fn tiles_stay_tiled() {
        let (mut manager, [left, right]) = row([Rect::ZERO; 2]);
        manager.set_area(vec2(477.0, 278.0));
        manager.tile();

        for (width, height) in [(477.0, 278.0), (1000.0, 601.0), (333.0, 150.0)] {
            let area = vec2(width, height);
            let left = rect_in(&mut manager, left, area);
            let right = rect_in(&mut manager, right, area);

            assert_eq!(left.right(), right.left());
            assert_eq!(left.union(right), Rect::from_min_size(Pos2::ZERO, area));
        }
    }

    /// On a small area, attached windows give up their smallest sizes to stay visible, like a
    /// single window does. They get them back with the area.
    #[test]
    fn tiles_fit_small_areas() {
        let (mut manager, _) = manager([Border::Sizable; 5]);
        manager.set_area(vec2(1300.0, 800.0));
        manager.tile();
        let before = manager.places();
        let phone = vec2(200.0, 400.0);

        manager.set_area(phone);
        for place in manager.places() {
            let area = Rect::from_min_size(Pos2::ZERO, phone);
            assert!(area.contains_rect(place), "{place}");
            assert!(place.is_positive());
        }

        manager.set_area(vec2(1300.0, 800.0));
        assert_eq!(manager.places(), before);
    }

    /// A window snaps to its neighbour, is attached from then on, and can be pulled off again.
    #[test]
    fn dragging_attaches_and_detaches() {
        let (mut manager, [left, right]) = row([
            Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 600.0)),
            Rect::from_min_max(pos2(100.0, 0.0), pos2(600.0, 600.0)),
        ]);
        let wide = vec2(1600.0, 600.0);

        manager.drag(right, Grip::Caption, vec2(195.0, 3.0));
        manager.drop_dragged();
        assert_eq!(manager.rect(right).unwrap().min, pos2(300.0, 0.0));
        assert_eq!(rect_in(&mut manager, left, wide).right(), 600.0);
        assert_eq!(rect_in(&mut manager, right, wide).left(), 600.0);
        assert_eq!(rect_in(&mut manager, right, wide).right(), 1600.0);

        let before = manager.rect(left).unwrap();
        manager.drag(right, Grip::Caption, vec2(50.0, 0.0));
        manager.drop_dragged();
        assert_eq!(manager.rect(left).unwrap(), before, "must not jump");
        assert_eq!(manager.rect(right).unwrap().left(), 650.0);
        assert_eq!(
            rect_in(&mut manager, left, AREA).right(),
            600.0,
            "keeps its size"
        );
    }

    /// Dragging a shared border resizes the windows on both sides, but no others, and stops where
    /// one of them gets too small.
    #[test]
    fn shared_borders() {
        let rect =
            |left, top, right, bottom| Rect::from_min_max(pos2(left, top), pos2(right, bottom));
        // Two windows on top of each other, beside a tall one.
        let (mut manager, [top, bottom, tall]) = row([
            rect(0.0, 0.0, 300.0, 250.0),
            rect(0.0, 250.0, 300.0, 600.0),
            rect(300.0, 0.0, 800.0, 600.0),
        ]);
        let mut drag = |id, edge, delta| {
            manager.drag(id, Grip::Border(edge), delta);
            let outlines = manager.outlines().count();
            manager.drop_dragged();

            (
                outlines,
                [top, bottom, tall].map(|id| manager.rect(id).unwrap()),
            )
        };

        let all = [
            rect(0.0, 0.0, 400.0, 250.0),
            rect(0.0, 250.0, 400.0, 600.0),
            rect(400.0, 0.0, 800.0, 600.0),
        ];
        assert_eq!(drag(top, (1, 0), vec2(100.0, 50.0)), (3, all));

        let upper = [
            rect(0.0, 0.0, 400.0, 350.0),
            rect(0.0, 350.0, 400.0, 600.0),
            all[2],
        ];
        assert_eq!(drag(bottom, (0, -1), vec2(0.0, 100.0)), (2, upper));

        let (_, [first, _, last]) = drag(tall, (-1, 0), vec2(-5000.0, 0.0));
        assert_eq!((first.right(), last.left()), (50.0, 50.0));

        let (_, [first, second, last]) = drag(tall, (-1, 0), vec2(5.0, 0.0));
        assert_eq!([first.right(), second.right(), last.left()], [55.0; 3]);
    }

    /// What was attached to a closed window stays where it is.
    #[test]
    fn closing_does_not_move_others() {
        let (mut manager, [left, right]) = row([
            Rect::from_min_max(pos2(0.0, 0.0), pos2(300.0, 600.0)),
            Rect::from_min_max(pos2(300.0, 0.0), pos2(800.0, 600.0)),
        ]);
        let before = rect_in(&mut manager, right, vec2(1600.0, 900.0));

        manager.remove(left);

        assert_eq!(manager.rect(right), Some(before));
    }

    /// Windows can be dragged over the edge, but never so far that they get lost.
    #[test]
    fn title_bar_stays_reachable() {
        let (mut manager, [id]) = manager([Border::Sizable]);

        for corner in [pos2(-5000.0, -5000.0), pos2(5000.0, 5000.0)] {
            manager.place(id, Rect::from_min_size(corner, vec2(300.0, 200.0)));
            let rect = manager.rect(id).unwrap();
            assert!(rect.right() >= REACHABLE && rect.left() <= AREA.x - REACHABLE);
            assert!(rect.top() >= 0.0 && rect.top() <= AREA.y - METRICS.caption);
        }
    }

    /// Tiles cover the area without overlapping, also when the grid has a gap.
    #[test]
    fn tiles_do_not_overlap() {
        let (mut manager, _) = manager([Border::Sizable; 5]);
        manager.tile();

        let rects = manager.places();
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
        assert!(manager.places().iter().all(|w| area.contains_rect(*w)));
    }

    /// Icons fill rows from the bottom and wrap on narrow areas.
    #[test]
    fn icons_wrap() {
        let area = vec2(2.5 * METRICS.icon.x, 300.0);

        assert_eq!(icon_cell(1, METRICS.icon, area).left(), METRICS.icon.x);
        assert_eq!(icon_cell(1, METRICS.icon, area).bottom(), 300.0);
        assert_eq!(icon_cell(2, METRICS.icon, area).left(), 0.0);
        assert_eq!(
            icon_cell(2, METRICS.icon, area).bottom(),
            300.0 - METRICS.icon.y
        );
    }
}
