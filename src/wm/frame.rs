//! Draws window frames, title bars and minimized icons, and turns input into window operations.

use eframe::egui::{
    Align2, Area, Color32, Context, CursorIcon, Id, LayerId, Order, Painter, Pos2, Rect, Sense,
    TextureHandle, TextureOptions, TextureWrapMode, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::Role, epaint::ColorImage, pos2, vec2,
};

use super::{CAPTION, Manager, Show, Window, WindowId, icon_cell};
use crate::{
    icons, menu,
    menu::Entry,
    program::{Border, Closing, Command, Program, Shell},
    theme,
};

/// What the windows of a manager live on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// The desktop. Every window is an egui layer of its own.
    Desktop,
    /// The client area of another window. All windows share its layer.
    Window,
}

/// Something the user did to a window.
#[derive(Clone, Copy)]
enum Operation {
    /// Show it at its own place, or as before it was minimized.
    Restore,
    /// Shrink it to an icon.
    Minimize,
    /// Fill the area, or go back to the own place.
    ToggleMaximized,
    /// Ask the program to close.
    Close,
    /// Open the Task List.
    TaskList,
    /// Show where it would land if released now.
    Drag(Rect),
    /// Move it to where the outline is.
    Drop,
}

/// Thickness of the border, including its black lines.
const fn border_width(border: Border) -> f32 {
    match border {
        Border::Sizable => 4.0,
        Border::Fixed => 1.0,
        Border::Dialog => 5.0,
    }
}

/// Size of a window with the given client area.
pub fn outer_size(border: Border, client: Vec2) -> Vec2 {
    let width = 2.0 * border_width(border);

    client + vec2(width, width + CAPTION + 1.0)
}

/// The part of a frame that the user grabbed: -1, 0 or 1 for left, none or right, and for top,
/// none or bottom.
type Edge = (i8, i8);

/// Finds the edge or corner of `rect` at `position`. Corners reach as far as the marks on the
/// frame. Returns `None` inside of the border.
fn edge_at(rect: Rect, position: Pos2) -> Option<Edge> {
    let border = border_width(Border::Sizable);

    if rect.shrink(border).contains(position) {
        return None;
    }

    let corner = border + CAPTION;
    let side = |value: f32, min: f32, max: f32| {
        if value < min + corner {
            -1
        } else {
            i8::from(value >= max - corner)
        }
    };

    Some((
        side(position.x, rect.left(), rect.right()),
        side(position.y, rect.top(), rect.bottom()),
    ))
}

/// Moves the grabbed `edge` by `delta`, but keeps the size at `min` or more.
fn resize(rect: Rect, edge: Edge, delta: Vec2, min: Vec2) -> Rect {
    let mut resized = rect;

    match edge.0 {
        -1 => resized.min.x = (rect.left() + delta.x).min(rect.right() - min.x),
        1 => resized.max.x = (rect.right() + delta.x).max(rect.left() + min.x),
        _ => {}
    }

    match edge.1 {
        -1 => resized.min.y = (rect.top() + delta.y).min(rect.bottom() - min.y),
        1 => resized.max.y = (rect.bottom() + delta.y).max(rect.top() + min.y),
        _ => {}
    }

    resized
}

/// The resize cursor for an edge.
const fn cursor(edge: Edge) -> CursorIcon {
    match edge {
        (0, _) => CursorIcon::ResizeVertical,
        (_, 0) => CursorIcon::ResizeHorizontal,
        (-1, -1) | (1, 1) => CursorIcon::ResizeNwSe,
        _ => CursorIcon::ResizeNeSw,
    }
}

impl<P: Program + ?Sized> Manager<P> {
    /// Draws all windows into `bounds` and applies what the user did to them.
    ///
    /// `shell` is the view of the surrounding window or of the desktop. Only if that is active
    /// can one of these windows be active.
    pub fn show(&mut self, ui: &mut Ui, bounds: Rect, host: Host, shell: &mut Shell) {
        self.area = bounds.size();
        self.raise_pressed(ui, bounds, host);

        let mut operations = Vec::new();
        self.show_icons(ui, bounds, host, &mut operations);

        let active = self.active().map(|window| window.id);
        let roots: Vec<_> = self.windows.iter().map(|w| self.root_of(w.id)).collect();
        let blocked: Vec<_> = self.windows.iter().filter_map(|w| w.owner).collect();
        for (window, root) in self
            .windows
            .iter_mut()
            .zip(roots)
            .filter(|(w, _)| !w.is_minimized())
        {
            let mut frame = Frame {
                rect: window.rect(bounds.size()).translate(bounds.min.to_vec2()),
                bounds,
                host,
                active: shell.active && active == Some(window.id),
                blocked: blocked.contains(&window.id),
                root,
                operations: &mut operations,
            };
            frame.show_window(ui, window, shell);
        }

        for (id, operation) in operations {
            self.apply(id, operation, host, shell);
            ui.ctx().request_repaint();
        }

        self.show_drag_outline(ui, bounds, host);
    }

    /// Activates the window under the pointer when a button goes down.
    fn raise_pressed(&mut self, ui: &Ui, bounds: Rect, host: Host) {
        let pressed = ui.input(|input| {
            let pointer = &input.pointer;
            pointer.interact_pos().filter(|_| pointer.any_pressed())
        });

        let Some(position) = pressed.filter(|position| bounds.contains(*position)) else {
            return;
        };

        let layer = ui.ctx().layer_id_at(position);
        let reachable = match host {
            Host::Desktop => layer.is_none_or(|layer| layer.order != Order::Foreground),
            Host::Window => layer == Some(ui.layer_id()),
        };

        if !reachable {
            return;
        }

        let local = position - bounds.min.to_vec2();
        let hit =
            self.windows.iter().rev().find(|window| {
                !window.is_minimized() && window.rect(bounds.size()).contains(local)
            });

        if let Some(id) = hit.map(|window| window.id) {
            self.raise(id);
        }
    }

    /// Draws the minimized windows. One click opens the control menu, two restore the window.
    fn show_icons(
        &self,
        ui: &Ui,
        bounds: Rect,
        host: Host,
        operations: &mut Vec<(WindowId, Operation)>,
    ) {
        let minimized = self.by_age().into_iter().filter(|w| w.is_minimized());

        for (index, window) in minimized.enumerate() {
            let cell = icon_cell(index, bounds.size()).translate(bounds.min.to_vec2());
            let id = Id::unique(("minimized", window.id));
            let program = &window.program;
            let selected = menu::is_open_for(ui.ctx(), id);
            let response =
                icons::labelled(ui, id, cell, program.icon(), &program.title(), selected);

            if response.double_clicked() {
                menu::close(ui.ctx());
                operations.push((window.id, Operation::Restore));
            } else if response.clicked() {
                menu::toggle(ui.ctx(), id, 0);
            }

            let entries = control_menu(window, host);
            // Upwards, so that the second click of a double click still hits the icon.
            let anchor = (Align2::LEFT_BOTTOM, cell.left_top());
            if let Some(operation) = menu::popup(ui, id, 0, anchor, cell, &entries) {
                operations.push((window.id, operation));
            }
        }
    }

    /// Carries out one operation.
    fn apply(&mut self, id: WindowId, operation: Operation, host: Host, shell: &mut Shell) {
        // The program may open a dialog, which then belongs to this window.
        if host == Host::Desktop {
            shell.window = id;
        }

        match operation {
            Operation::Restore => {
                if self.get_mut(id).is_some_and(|w| w.show == Show::Maximized) {
                    self.toggle_maximized(id);
                } else {
                    self.switch_to(id);
                }
            }
            Operation::Minimize => self.minimize(id),
            Operation::ToggleMaximized => {
                self.switch_to(id);
                self.toggle_maximized(id);
            }
            Operation::Close => self.close(id, shell),
            Operation::TaskList => shell.send(Command::ShowTaskList),
            Operation::Drag(rect) => self.drag = Some(rect),
            Operation::Drop => {
                let area = self.area;
                if let Some(rect) = self.drag.take()
                    && let Some(window) = self.get_mut(id)
                {
                    window.place(rect, area);
                }
            }
        }
    }

    /// Asks the program of a window whether to close, and does what it answers. A window that
    /// waits for a dialog only shows that dialog.
    pub fn close(&mut self, id: WindowId, shell: &mut Shell) {
        if self.dialog_of(id).is_some() {
            self.raise(id);
            return;
        }

        let Some(window) = self.get_mut(id) else {
            return;
        };

        match window.program.on_close(shell) {
            Closing::Close => self.remove(id),
            Closing::Minimize => self.minimize(id),
            Closing::Keep => {}
        }
    }

    /// Draws the dithered outline of the window that is being moved or resized.
    fn show_drag_outline(&self, ui: &Ui, bounds: Rect, host: Host) {
        let Some(rect) = self.drag else {
            return;
        };

        let painter = match host {
            Host::Desktop => ui
                .ctx()
                .layer_painter(LayerId::new(Order::Foreground, Id::unique("drag-outline"))),
            Host::Window => ui.painter().clone(),
        };
        let painter = painter.with_clip_rect(bounds);
        let rect = rect.translate(bounds.min.to_vec2()).round();
        let width = border_width(Border::Sizable);
        let inner = rect.shrink(width);

        for side in [
            rect.with_max_y(inner.top()),
            rect.with_min_y(inner.bottom()),
            inner.with_min_x(rect.left()).with_max_x(inner.left()),
            inner.with_min_x(inner.right()).with_max_x(rect.right()),
        ] {
            paint_dither(&painter, side);
        }
    }
}

/// Fills `rect` with a black and white checkerboard of single pixels.
fn paint_dither(painter: &Painter, rect: Rect) {
    let uv = Rect::from_min_max((rect.min / 2.0).to_vec2().to_pos2(), rect.max / 2.0);
    let texture = dither_texture(painter.ctx());

    painter.image(texture.id(), rect, uv, Color32::WHITE);
}

/// A repeating checkerboard of 2×2 pixels, uploaded on first use.
fn dither_texture(ctx: &Context) -> TextureHandle {
    let id = Id::unique("retro-dither");

    if let Some(texture) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return texture;
    }

    let (black, white) = (Color32::BLACK, Color32::WHITE);
    let texture = ctx.load_texture(
        "dither",
        ColorImage::new([2, 2], vec![black, white, white, black]),
        TextureOptions {
            wrap_mode: TextureWrapMode::Repeat,
            ..TextureOptions::NEAREST
        },
    );
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));

    texture
}

/// The egui layer of a window on the desktop.
fn window_layer(id: WindowId) -> LayerId {
    LayerId::new(Order::Middle, Id::unique(("window", id)))
}

/// The entries of the control menu of a window.
fn control_menu<P: Program + ?Sized>(window: &Window<P>, host: Host) -> Vec<Entry<Operation>> {
    let border = window.layout.border;
    let maximized = window.show == Show::Maximized;
    let minimized = window.is_minimized();
    let mut entries = Vec::new();

    if border != Border::Dialog {
        entries.extend([
            Entry::new("&Restore", Operation::Restore).enabled(maximized || minimized),
            Entry::new("Mi&nimize", Operation::Minimize).enabled(!minimized),
            Entry::new("Ma&ximize", Operation::ToggleMaximized)
                .enabled(border == Border::Sizable && !maximized),
            Entry::separator(),
        ]);
    }

    let close = Entry::new("&Close", Operation::Close);

    if host == Host::Desktop {
        entries.extend([
            close.shortcut("Ctrl+F4"),
            Entry::separator(),
            Entry::new("S&witch To...", Operation::TaskList),
        ]);
    } else {
        entries.push(close);
    }

    entries
}

/// The context in which one window is drawn.
struct Frame<'a> {
    /// Outer rectangle on the screen.
    rect: Rect,
    /// The area of the manager on the screen. Nothing is drawn outside of it.
    bounds: Rect,
    /// What the window lives on.
    host: Host,
    /// Whether this is the active window.
    active: bool,
    /// Whether the window waits for a dialog and ignores the user.
    blocked: bool,
    /// The window at the bottom of the chain of dialogs, or the window itself.
    root: WindowId,
    /// Collects what the user did.
    operations: &'a mut Vec<(WindowId, Operation)>,
}

impl Frame<'_> {
    /// Draws a window, on a layer of its own if it is on the desktop.
    fn show_window<P: Program + ?Sized>(
        &mut self,
        ui: &mut Ui,
        window: &mut Window<P>,
        shell: &mut Shell,
    ) {
        let id = window_layer(window.id).id;

        if self.host == Host::Window {
            let mut ui = ui.new_child(UiBuilder::new().id_salt(id).max_rect(self.rect));
            self.show_contents(&mut ui, window, shell);
            return;
        }

        let area = Area::new(id)
            .order(Order::Middle)
            .movable(false)
            .constrain(false)
            .sense(Sense::hover())
            .fixed_pos(self.rect.min)
            .default_size(self.rect.size())
            .fade_in(false);

        if self.root != window.id {
            ui.ctx().set_sublayer(window_layer(self.root), area.layer());
        }

        if self.active {
            ui.ctx().move_to_top(window_layer(self.root));
        }

        area.show(ui.ctx(), |ui| {
            ui.expand_to_include_rect(self.rect);
            shell.window = window.id;
            self.show_contents(ui, window, shell);
        });
    }

    /// Draws frame, title bar and client area, from bottom to top.
    fn show_contents<P: Program + ?Sized>(
        &mut self,
        ui: &mut Ui,
        window: &mut Window<P>,
        shell: &mut Shell,
    ) {
        ui.set_clip_rect(self.rect.intersect(self.bounds));
        self.handle_border(ui, window);

        let maximized = window.show == Show::Maximized;
        let border = if maximized {
            0.0
        } else {
            self.paint_border(ui.painter(), window.layout.border);
            border_width(window.layout.border)
        };
        let inner = self.rect.shrink(border);
        self.show_caption(ui, inner.with_max_y(inner.top() + CAPTION), window);

        let client = inner.with_min_y(inner.top() + CAPTION + 1.0);
        theme::fill(ui.painter(), client, theme::WHITE);

        let mut content = ui.new_child(UiBuilder::new().id_salt("client").max_rect(client));
        content.shrink_clip_rect(client);

        let parent_active = std::mem::replace(&mut shell.active, self.active);
        window.program.ui(&mut content, shell);
        shell.active = parent_active;

        if self.blocked {
            let id = ui.scope_id().with("blocked");
            ui.interact(self.rect, id, Sense::CLICK | Sense::DRAG);
        }
    }

    /// Resizes by the border. Also keeps the pointer from reaching anything below the window.
    fn handle_border<P: Program + ?Sized>(&mut self, ui: &Ui, window: &Window<P>) {
        let response = ui.interact(
            self.rect,
            ui.scope_id().with("border"),
            Sense::CLICK | Sense::DRAG,
        );

        if window.layout.border != Border::Sizable || window.show == Show::Maximized {
            return;
        }

        if let Some(edge) = response.hover_pos().and_then(|p| edge_at(self.rect, p)) {
            ui.ctx().set_cursor_icon(cursor(edge));
        }

        let origin = ui.input(|input| input.pointer.press_origin());
        if let Some(edge) = origin.and_then(|p| edge_at(self.rect, p))
            && let Some(delta) = response.total_drag_delta()
        {
            let min = outer_size(Border::Sizable, window.layout.min_client);
            let rect = resize(self.local_rect(), edge, delta, min.min(self.rect.size()));
            self.operations.push((window.id, Operation::Drag(rect)));
            ui.ctx().set_cursor_icon(cursor(edge));
        }

        if response.drag_stopped() {
            self.operations.push((window.id, Operation::Drop));
        }
    }

    /// The outer rectangle relative to the area of the manager.
    fn local_rect(&self) -> Rect {
        self.rect.translate(-self.bounds.min.to_vec2())
    }

    /// Draws the border: flat bands between black lines, with marks where the corners end.
    fn paint_border(&self, painter: &Painter, border: Border) {
        let rect = self.rect;
        let width = border_width(border);
        let band = match border {
            Border::Dialog if self.active => theme::NAVY,
            Border::Dialog => theme::WHITE,
            Border::Sizable | Border::Fixed => theme::FACE,
        };

        theme::fill(painter, rect, band);
        theme::outline(painter, rect, theme::BLACK);

        if border == Border::Fixed {
            return;
        }

        if border == Border::Sizable {
            paint_corner_marks(painter, rect, width);
        }

        // The inner line surrounds caption and client area.
        theme::outline(painter, rect.shrink(width - 1.0), theme::BLACK);
    }

    /// Draws the title bar with its boxes and handles clicks on it.
    fn show_caption<P: Program + ?Sized>(&mut self, ui: &Ui, rect: Rect, window: &Window<P>) {
        let title = window.program.title();
        self.handle_caption(ui, rect, window, &title);

        let (background, text) = if self.active {
            (theme::NAVY, theme::WHITE)
        } else {
            (theme::WHITE, theme::BLACK)
        };
        theme::fill(ui.painter(), rect, background);
        theme::hline(ui.painter(), rect.left_bottom(), rect.width(), theme::BLACK);

        self.show_control_box(ui, rect.with_max_x(rect.left() + CAPTION), window);
        let buttons = self.show_caption_buttons(ui, rect, window);

        let label = rect
            .with_min_x(rect.left() + CAPTION + 1.0)
            .with_max_x(rect.right() - buttons);
        paint_title(
            &ui.painter().with_clip_rect(label.intersect(ui.clip_rect())),
            label,
            title,
            text,
        );
    }

    /// Moves the window by its title bar. A double click maximizes or restores it.
    fn handle_caption<P: Program + ?Sized>(
        &mut self,
        ui: &Ui,
        rect: Rect,
        window: &Window<P>,
        title: &str,
    ) {
        let response = ui.interact(
            rect,
            ui.scope_id().with("caption"),
            Sense::CLICK | Sense::DRAG,
        );
        response.widget_info(|| WidgetInfo::labeled(Role::TitleBar, true, title));

        if response.double_clicked() && window.layout.border == Border::Sizable {
            self.operations
                .push((window.id, Operation::ToggleMaximized));
        }

        if window.show == Show::Maximized {
            return;
        }

        if let Some(delta) = response.total_drag_delta() {
            let rect = self.local_rect().translate(delta);
            self.operations.push((window.id, Operation::Drag(rect)));
        }

        if response.drag_stopped() {
            self.operations.push((window.id, Operation::Drop));
        }
    }

    /// The box at the left: one click opens the control menu, two close the window.
    fn show_control_box<P: Program + ?Sized>(&mut self, ui: &Ui, rect: Rect, window: &Window<P>) {
        let painter = ui.painter();
        theme::fill(painter, rect, theme::FACE);
        theme::vline(painter, rect.right_top(), rect.height(), theme::BLACK);

        // Windows inside of windows have the shorter bar.
        let width = if self.host == Host::Desktop {
            13.0
        } else {
            8.0
        };
        let left = rect.left() + ((rect.width() - width) / 2.0).floor();
        let bar = Rect::from_min_size(pos2(left, rect.top() + 7.0), vec2(width, 3.0));
        theme::fill(painter, bar.translate(vec2(1.0, 1.0)), theme::SHADOW);
        theme::fill(painter, bar, theme::WHITE);
        theme::outline(painter, bar, theme::BLACK);

        let id = ui.scope_id().with("control");
        let response = ui.interact(rect, id, Sense::CLICK);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Control menu"));

        if response.double_clicked() {
            menu::close(ui.ctx());
            self.operations.push((window.id, Operation::Close));
        } else if response.clicked() {
            menu::toggle(ui.ctx(), id, 0);
        }

        let entries = control_menu(window, self.host);
        let anchor = (Align2::LEFT_TOP, rect.left_bottom());
        if let Some(operation) = menu::popup(ui, id, 0, anchor, rect, &entries) {
            self.operations.push((window.id, operation));
        }
    }

    /// Draws the minimize and maximize buttons and returns the width they take.
    fn show_caption_buttons<P: Program + ?Sized>(
        &mut self,
        ui: &Ui,
        rect: Rect,
        window: &Window<P>,
    ) -> f32 {
        let minimize = (Operation::Minimize, Arrow::Down, "Minimize");
        let maximize = if window.show == Show::Maximized {
            (Operation::ToggleMaximized, Arrow::Both, "Restore")
        } else {
            (Operation::ToggleMaximized, Arrow::Up, "Maximize")
        };
        let buttons: &[_] = match window.layout.border {
            Border::Sizable => &[maximize, minimize],
            Border::Fixed => &[minimize],
            Border::Dialog => &[],
        };

        let mut right = rect.right();
        for (operation, arrow, label) in buttons {
            let button = rect.with_min_x(right - CAPTION).with_max_x(right);
            right = button.left() - 1.0;
            theme::vline(ui.painter(), pos2(right, rect.top()), CAPTION, theme::BLACK);

            let response = ui.interact(button, ui.scope_id().with(label), Sense::CLICK);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, *label));
            let pressed = response.is_pointer_button_down_on() && response.contains_pointer();
            theme::bevel(ui.painter(), button, 1, pressed);
            arrow.paint(ui.painter(), button, pressed);

            if response.clicked() {
                self.operations.push((window.id, *operation));
            }
        }

        rect.right() - right
    }
}

/// Draws the title centred, or from the left if it does not fit.
fn paint_title(painter: &Painter, rect: Rect, title: String, color: Color32) {
    let galley = painter.layout_no_wrap(title, theme::system_font(), color);
    let space = ((rect.width() - galley.size().x) / 2.0).floor().max(2.0);

    painter.galley(rect.min + vec2(space, 1.0), galley, color);
}

/// Draws the short lines across the frame, one title bar height away from every corner.
fn paint_corner_marks(painter: &Painter, rect: Rect, width: f32) {
    let corner = width + CAPTION;

    for x in [rect.left() + corner, rect.right() - corner - 1.0] {
        theme::vline(painter, pos2(x, rect.top()), width, theme::BLACK);
        theme::vline(painter, pos2(x, rect.bottom() - width), width, theme::BLACK);
    }

    for y in [rect.top() + corner, rect.bottom() - corner - 1.0] {
        theme::hline(painter, pos2(rect.left(), y), width, theme::BLACK);
        theme::hline(painter, pos2(rect.right() - width, y), width, theme::BLACK);
    }
}

/// The symbol on a title bar button.
#[derive(Clone, Copy)]
enum Arrow {
    /// Maximize.
    Up,
    /// Minimize.
    Down,
    /// Restore.
    Both,
}

impl Arrow {
    /// Draws the arrow in the middle of `button`.
    fn paint(self, painter: &Painter, button: Rect, pressed: bool) {
        let offset = if pressed { 1.0 } else { 0.0 };
        let top = button.min + vec2(8.0 + offset, offset);

        // A triangle of four lines, 1 to 7 pixels wide.
        let triangle = |y: f32, up: bool| {
            for line in 0..4u8 {
                let half = f32::from(if up { line } else { 3 - line });
                let from = top + vec2(-half, y + f32::from(line));
                theme::hline(painter, from, 2.0 * half + 1.0, theme::BLACK);
            }
        };

        match self {
            Self::Up => triangle(7.0, true),
            Self::Down => triangle(7.0, false),
            Self::Both => {
                triangle(4.0, true);
                triangle(10.0, false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The window of the tests.
    const RECT: Rect = Rect::from_min_max(pos2(100.0, 100.0), pos2(300.0, 250.0));

    /// The border resizes, the inside does not.
    #[test]
    fn edges_are_found_by_position() {
        assert_eq!(edge_at(RECT, pos2(101.0, 101.0)), Some((-1, -1)));
        assert_eq!(edge_at(RECT, pos2(200.0, 101.0)), Some((0, -1)));
        assert_eq!(edge_at(RECT, pos2(299.0, 170.0)), Some((1, 0)));
        assert_eq!(edge_at(RECT, pos2(200.0, 170.0)), None);
    }

    /// Shrinking stops at the minimum and leaves the opposite edge where it is.
    #[test]
    fn resize_keeps_the_minimum() {
        let min = vec2(80.0, 60.0);
        let resized = resize(RECT, (-1, 1), vec2(500.0, -500.0), min);

        assert_eq!(resized.size(), min);
        assert_eq!(resized.right_top(), RECT.right_top());
    }
}
