//! A form while it is designed: controls are drawn, moved and resized with the pointer.

use basic_forms::form::{self, menu_bar, still};
use retroui_app::{
    Align2, Area, Color, Cursor, Drag, Key, Modifiers, Pixels, Pos2, Rect, Role, Sense,
    TRANSPARENT, Ui, Vec2, vec2,
};
use retroui_basic::{
    Item, Object, Value,
    object::{Class, Event, Property},
};

use crate::editor::Editor;

/// Distance between the points where controls can be.
const GRID: f32 = 8.0;
/// How often the pattern of these points repeats. One picture of it takes less time than its points.
const PATTERN: u8 = 64;
/// How large a timer is drawn, which nobody sees later.
const TIMER: Vec2 = vec2(24.0, 24.0);
/// Half the size of the squares around the selected control.
const HANDLE: f32 = 3.0;

/// What the pointer holds.
#[derive(Clone, Copy)]
enum Held {
    /// A control at this distance from its corner.
    Control(Vec2),
    /// The edges of a control: -1 for left or top, 1 for right or bottom, 0 for none.
    Edges([i8; 2]),
    /// The corner of a new control.
    New(Class, Pos2),
}

/// A window with a form.
pub struct Designer {
    /// Index of the form.
    pub unit: usize,
    /// The size of the window as it was last.
    size: Vec2,
    /// What the pointer holds.
    held: Option<Held>,
    /// The size that the form wants for its window.
    pub resized: Option<Vec2>,
}

impl Designer {
    /// Shows a form.
    pub const fn new(unit: usize, size: Vec2) -> Self {
        Self {
            unit,
            size,
            held: None,
            resized: None,
        }
    }

    /// Draws the form and lets the user change it.
    pub fn show(&mut self, editor: &mut Editor, ui: &mut Ui) {
        if ui.is_active() && editor.selection.unit != self.unit {
            editor.select(self.unit, 0);
        }
        self.fit(editor, ui.client().size());
        let workspace = self.show_menus(editor, ui);
        self.draw(editor, workspace, ui);

        let cursor = match editor.tool {
            Some(_) => Cursor::Crosshair,
            None => Cursor::Arrow,
        };
        let area = Area::new("form", workspace, Role::Canvas, "Form Design")
            .sense(Sense::ClickAndDrag)
            .cursor(cursor);
        let pointer = ui.area(area);

        if ui.pointer().pressed
            && pointer.hovered
            && let Some(position) = ui.pointer().position
            && self.edges_at(editor, position).is_none()
        {
            editor.select(self.unit, hit(&self.items(editor), position).unwrap_or(0));
        }
        match pointer.drag {
            Drag::Started => {
                let origin = ui.pointer().origin.or(pointer.position);
                self.held = origin.map(|origin| self.grab(editor, origin));
                self.drag(editor, pointer.position);
            }
            Drag::Moving => self.drag(editor, pointer.position),
            Drag::Stopped => self.held = None,
            Drag::None => {}
        }
        if pointer.clicks > 0 {
            self.click(editor, pointer.position, pointer.double_clicked());
        }
        if ui.pressed(Modifiers::NONE, Key::Delete) {
            editor.remove_control();
        }
    }

    /// Draws the menu bar, if there is one. An entry shows its code. Returns the part of the window that is
    /// left for the form.
    fn show_menus(&self, editor: &mut Editor, ui: &mut Ui) -> Rect {
        let items = &editor.project.units[self.unit].items;
        if !has_menus(items) {
            return ui.client();
        }

        let objects: Vec<_> = (0..).zip(items.iter().map(|item| &item.object)).collect();
        let (workspace, chosen) = ui.menu_bar(&menu_bar::menus(0, &objects));
        if let Some(entry) = chosen {
            editor.select(self.unit, entry as usize);
            editor.open_handler(Event::Click);
        }

        workspace
    }

    /// The places of all objects, beginning with the form.
    fn items(&self, editor: &Editor) -> Vec<Rect> {
        places(&editor.project.units[self.unit].items)
    }

    /// Keeps window and form at the same size. The last one that changes it decides.
    fn fit(&mut self, editor: &mut Editor, window: Vec2) {
        let items = &mut editor.project.units[self.unit].items;
        let size = size(items);
        let bar = bar_height(items);
        let form = &mut items[0].object;

        if window != self.size {
            for (property, length) in [
                (Property::Width, window.x),
                (Property::Height, window.y - bar),
            ] {
                // Windows are never too large for a form.
                let _ = form.set(property, Value::Single(length));
            }
            self.size = window;
        } else if size != window && size != self.size {
            self.resized = Some(size);
            self.size = size;
        }
    }

    /// Draws the form with its grid, its controls and the marks around the selected one.
    fn draw(&self, editor: &Editor, workspace: Rect, ui: &mut Ui) {
        let items = &editor.project.units[self.unit].items;
        ui.fill(
            workspace,
            form::color(&items[0].object, Property::BackColor),
        );
        draw_grid(workspace, ui);

        let places = places(items);
        for (index, (item, rect)) in items.iter().zip(&places).enumerate().skip(1) {
            let rect = *rect;
            if !item.object.class.has_place() {
                continue;
            }
            if item.object.class == Class::Timer {
                ui.bevel(rect, 1, false);
                ui.text(rect.center(), Align2::CENTER_CENTER, "T", Color::BLACK);
            } else {
                still::show(ui, rect, &item.object, Color::BLACK);
            }
            let area = Area::new(("item", index), rect, Role::Label, &item.name);
            ui.area(area.sense(Sense::Nothing));
        }

        let selected = editor.selection;
        if selected.unit == self.unit
            && selected.item > 0
            && let Some(rect) = places.get(selected.item)
            && items[selected.item].object.class.has_place()
        {
            for (_, center) in handles(*rect) {
                let square = Rect::from_center_size(center, Vec2::splat(2.0 * HANDLE));
                ui.fill(square, Color::BLACK);
            }
        }
    }

    /// What the pointer gets hold of.
    fn grab(&self, editor: &Editor, origin: Pos2) -> Held {
        if let Some(class) = editor.tool {
            return Held::New(class, self.snapped(editor, origin));
        }

        if let Some(edges) = self.edges_at(editor, origin) {
            return Held::Edges(edges);
        }
        let rect = self.items(editor).get(editor.selection.item).copied();

        Held::Control(rect.map_or(Vec2::ZERO, |rect| origin - rect.min))
    }

    /// The edges that the square under the pointer moves, if there is one around the selected control.
    fn edges_at(&self, editor: &Editor, position: Pos2) -> Option<[i8; 2]> {
        let selected = editor.selection;
        let item = editor.item()?;
        // Timers have no size.
        let class = item.object.class;
        if selected.unit != self.unit
            || selected.item == 0
            || class == Class::Timer
            || !class.has_place()
        {
            return None;
        }

        let rect = *self.items(editor).get(selected.item)?;
        let mut handles = handles(rect).into_iter();

        handles
            .find(|(_, center)| is_at(*center, position))
            .map(|(edges, _)| edges)
    }

    /// Moves what the pointer holds.
    fn drag(&mut self, editor: &mut Editor, position: Option<Pos2>) {
        let (Some(held), Some(position)) = (self.held, position) else {
            return;
        };

        match held {
            Held::New(class, corner) => {
                if self.add(editor, class, corner) {
                    // From here on its other corner follows.
                    self.held = Some(Held::Edges([1, 1]));
                    editor.tool = None;
                    self.drag(editor, Some(position));
                }
            }
            Held::Control(offset) if editor.selection.item > 0 => {
                let corner = self.snapped(editor, position - offset) - self.origin(editor);
                if let Some(item) = editor.item_mut() {
                    change(&mut item.object, Property::Left, corner.x);
                    change(&mut item.object, Property::Top, corner.y);
                }
            }
            Held::Edges(edges) => {
                let position = self.snapped(editor, position) - self.origin(editor);
                if let Some(item) = editor.item_mut() {
                    resize(&mut item.object, edges, position);
                }
            }
            Held::Control(_) => {}
        }
    }

    /// The nearest point where a control can be.
    fn snapped(&self, editor: &Editor, position: Pos2) -> Pos2 {
        let bar = vec2(0.0, bar_height(&editor.project.units[self.unit].items));

        ((position - bar) / GRID).round() * GRID + bar
    }

    /// The corner from which the place of the selected control counts.
    fn origin(&self, editor: &Editor) -> Vec2 {
        let parent = editor.item().map_or(0, |item| item.object.parent);
        let rect = self.items(editor).get(parent as usize).copied();

        rect.map_or(Vec2::ZERO, |rect| rect.min.to_vec2())
    }

    /// Puts a new control on the form, or on the frame that is there.
    fn add(&self, editor: &mut Editor, class: Class, corner: Pos2) -> bool {
        let places = self.items(editor);
        let items = editor.project.units[self.unit].items.iter().zip(&places);
        let mut frames = items
            .enumerate()
            .skip(1)
            .filter(|(_, (item, rect))| item.object.class.is_container() && rect.contains(corner));
        let parent = frames.next_back().map_or(0, |(index, _)| index);
        let corner = corner - places[parent].min.to_vec2();

        editor.add_control(class, corner.into(), parent)
    }

    /// Puts a new control there, or opens the code on a double click.
    fn click(&self, editor: &mut Editor, position: Option<Pos2>, is_double: bool) {
        if let (Some(class), Some(position)) = (editor.tool, position) {
            editor.select(self.unit, 0);
            let corner = self.snapped(editor, position);
            self.add(editor, class, corner);
            editor.tool = None;
        } else if is_double && let Some(item) = editor.item() {
            editor.open_handler(item.object.class.main_event());
        }
    }
}

/// Draws the points where controls can be.
fn draw_grid(workspace: Rect, ui: &mut Ui) {
    let size = workspace.size();
    let step = f32::from(PATTERN);
    let along = |length: f32| {
        (0..u8::MAX)
            .map(move |index| f32::from(index) * step)
            .take_while(move |place| *place < length)
    };
    let corners: Vec<_> = along(size.y)
        .flat_map(|top| along(size.x).map(move |left| workspace.min + vec2(left, top)))
        .collect();

    ui.images("grid", &corners, || {
        let width = usize::from(PATTERN);
        let is_point =
            |index: usize| (index % width).is_multiple_of(8) && (index / width).is_multiple_of(8);
        let indices = (0..width * width)
            .map(|index| if is_point(index) { 0 } else { TRANSPARENT })
            .collect();

        Pixels { width, indices }
    });
}

/// Where all objects are drawn, beginning with the form. Menus are nowhere.
fn places(items: &[Item]) -> Vec<Rect> {
    let mut places: Vec<Rect> = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let mut rect = place(&item.object);
        if index == 0 {
            rect = rect.translate(vec2(0.0, bar_height(items)));
        } else if !item.object.class.has_place() {
            rect = Rect::NOTHING;
        } else if let Some(parent) = places.get(item.object.parent as usize) {
            rect = rect.translate(parent.min.to_vec2());
        }
        places.push(rect);
    }

    places
}

/// Where an object is drawn on the form or frame that contains it.
fn place(object: &Object) -> Rect {
    let rect = form::place(object);

    if object.class == Class::Timer {
        Rect::from_min_size(rect.min, TIMER)
    } else {
        rect
    }
}

/// The size of the window of a form.
pub fn size(items: &[Item]) -> Vec2 {
    let form = &items[0].object;

    vec2(
        form.number(Property::Width),
        form.number(Property::Height) + bar_height(items),
    )
}

/// Whether a form has a menu bar.
fn has_menus(items: &[Item]) -> bool {
    items.iter().any(|item| item.object.class == Class::Menu)
}

/// The height of its menu bar.
fn bar_height(items: &[Item]) -> f32 {
    if has_menus(items) {
        menu_bar::HEIGHT
    } else {
        0.0
    }
}

/// The topmost object at a place, if that is none but the form. The squares around the selected one are not
/// a part of it.
fn hit(places: &[Rect], position: Pos2) -> Option<usize> {
    let controls = places.iter().enumerate().skip(1);

    controls
        .rev()
        .find(|(_, rect)| rect.expand(HANDLE).contains(position))
        .map(|(index, _)| index)
}

/// The squares around a control, with the edges that they move.
fn handles(rect: Rect) -> Vec<([i8; 2], Pos2)> {
    let sides = [-1, 0, 1];
    let edges = sides.iter().flat_map(|y| sides.map(|x| [x, *y]));
    let place =
        |[x, y]: [i8; 2]| rect.center() + vec2(f32::from(x), f32::from(y)) * rect.size() / 2.0;

    edges
        .filter(|edges| *edges != [0, 0])
        .map(|edges| (edges, place(edges)))
        .collect()
}

/// Whether a square is under the pointer. It is a little larger than it looks.
fn is_at(center: Pos2, position: Pos2) -> bool {
    Rect::from_center_size(center, Vec2::splat(2.0 * HANDLE + 2.0)).contains(position)
}

/// Moves edges of a control to a position, as long as something is left of it.
fn resize(object: &mut Object, edges: [i8; 2], position: Pos2) {
    let rect = form::place(object);
    let axes = [
        (Property::Left, Property::Width, rect.x_range(), position.x),
        (Property::Top, Property::Height, rect.y_range(), position.y),
    ];

    for ((start, length, range, position), edge) in axes.into_iter().zip(edges) {
        match edge {
            -1 => {
                let position = position.min(range.max - GRID);
                change(object, start, position);
                change(object, length, range.max - position);
            }
            1 => change(object, length, (position - range.min).max(GRID)),
            _ => {}
        }
    }
}

/// Changes a place or size, unless it is too far away.
fn change(object: &mut Object, property: Property, value: f32) {
    let _ = object.set(property, Value::Single(value));
}
