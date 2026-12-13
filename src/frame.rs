//! Draws window frames, title bars and minimized icons, and turns input into window operations.
//!
//! [`retroui_wm`] decides where everything is. This module is its frontend for egui and gives
//! windows their look. It is used twice, like in the original: [`show`] is for the windows on the
//! desktop, and [`EguiHost`](crate::host::EguiHost) uses the rest for windows inside of windows,
//! such as the groups of Program Manager.

use eframe::egui::{
    Align2, Area, Color32, Context, CursorIcon, Id, LayerId, Order, Painter, Pos2, Rect, Sense,
    TextureHandle, TextureOptions, TextureWrapMode, Ui, UiBuilder, WidgetInfo, accesskit::Role,
    epaint::ColorImage, pos2, vec2,
};

use retroui_app::{
    request::{self, Operation},
    windows::METRICS,
};
use retroui_wm::{Edge, Grip, Manager, WindowId};

use crate::{
    icons, menu,
    menu::Entry,
    program::{Border, Closing, Command, Program, Shell},
    sprite, theme,
};

/// Windows that contain programs.
pub type Windows<P> = Manager<Box<P>>;

/// An area without windows.
pub const fn windows<P: Program + ?Sized>() -> Windows<P> {
    Manager::new(METRICS)
}

/// Opens a window for a program, as a dialog of `owner` if there is one.
pub fn open<P: Program + ?Sized>(
    windows: &mut Windows<P>,
    program: Box<P>,
    owner: Option<WindowId>,
) -> WindowId {
    let layout = program.layout();

    windows.open(program, layout, owner)
}

/// What a window lives on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// The desktop. Every window is an egui layer of its own.
    Desktop,
    /// The client area of another window. All windows share its layer.
    Window,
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

/// Draws all windows on the desktop, which is at `bounds`, and applies what the user did to them.
pub fn show<P: Program + ?Sized>(
    windows: &mut Windows<P>,
    ui: &Ui,
    bounds: Rect,
    shell: &mut Shell,
) {
    let offset = bounds.min.to_vec2();
    windows.set_area(bounds.size());
    raise_pressed(windows, ui, bounds);

    let mut operations = Vec::new();
    for (window, cell) in windows.minimized() {
        let id = Id::unique(("minimized", window.id()));
        let program = &window.content;
        let icon = sprite::texture(ui.ctx(), &program.icon());
        let cell = cell.translate(offset);
        let done = show_icon(
            ui,
            id,
            cell,
            &icon,
            &program.title(),
            window.border(),
            Host::Desktop,
        );
        operations.extend(done.into_iter().map(|operation| (window.id(), operation)));
    }

    for visible in windows.visible() {
        let (hovered, pressed) = ui.input(|input| {
            let pointer = &input.pointer;
            (pointer.hover_pos(), pointer.press_origin())
        });
        let edge = |position: Option<Pos2>| windows.edge_at(visible.id, position? - offset);
        let (hovered, pressed) = (edge(hovered), edge(pressed));

        let Some(window) = windows.get_mut(visible.id) else {
            continue;
        };
        let title = window.content.title();
        let frame = request::Window {
            hovered,
            pressed,
            ..request::Window::new(window, &title, &visible.translate(offset))
        };

        shell.window = visible.id;
        let done = show_on_layer(ui, visible.root, visible.id, &frame, bounds, |content| {
            let parent_active = std::mem::replace(&mut shell.active, frame.active);
            window.content.ui(content, shell);
            shell.active = parent_active;
        });
        operations.extend(done.into_iter().map(|operation| (visible.id, operation)));
    }

    for (id, operation) in operations {
        apply(windows, id, operation, shell);
        ui.ctx().request_repaint();
    }

    let layer = LayerId::new(Order::Foreground, Id::unique("drag-outline"));
    let painter = ui.ctx().layer_painter(layer).with_clip_rect(bounds);
    for outline in windows.outlines() {
        paint_drag_outline(&painter, outline.translate(offset));
    }
}

/// Where a button of the pointer goes down in `rect`.
pub fn pressed_at(ui: &Ui, rect: Rect) -> Option<Pos2> {
    let pressed = ui.input(|input| {
        let pointer = &input.pointer;
        pointer.interact_pos().filter(|_| pointer.any_pressed())
    });

    pressed.filter(|position| rect.contains(*position))
}

/// Activates the window under the pointer when a button goes down, unless a menu lies above.
fn raise_pressed<P: Program + ?Sized>(windows: &mut Windows<P>, ui: &Ui, bounds: Rect) {
    let Some(position) = pressed_at(ui, bounds) else {
        return;
    };
    let layer = ui.ctx().layer_id_at(position);

    if layer.is_none_or(|layer| layer.order != Order::Foreground)
        && let Some(id) = windows.window_at(position - bounds.min.to_vec2())
    {
        windows.raise(id);
    }
}

/// Draws a minimized window. One click opens the control menu, two restore the window.
pub fn show_icon(
    ui: &Ui,
    id: Id,
    cell: Rect,
    icon: &TextureHandle,
    title: &str,
    border: Border,
    host: Host,
) -> Vec<Operation> {
    let mut operations = Vec::new();
    let selected = menu::is_open_for(ui.ctx(), id);
    let response = icons::labelled(ui, (id, Sense::CLICK), cell, icon, title, selected);

    if response.double_clicked() {
        menu::close(ui.ctx());
        operations.push(Operation::Restore);
    } else if response.clicked() {
        menu::toggle(ui.ctx(), id, 0);
    }

    let entries = control_menu(border, false, true, host);
    // Upwards, so that the second click of a double click still hits the icon.
    let anchor = (Align2::LEFT_BOTTOM, cell.left_top());
    operations.extend(menu::popup(ui, id, 0, anchor, cell, &entries));

    operations
}

/// Carries out one operation.
fn apply<P: Program + ?Sized>(
    windows: &mut Windows<P>,
    id: WindowId,
    operation: Operation,
    shell: &mut Shell,
) {
    // The program may open a dialog, which then belongs to this window.
    shell.window = id;

    match operation {
        Operation::Close => close(windows, id, shell),
        Operation::TaskList => shell.send(Command::ShowTaskList),
        operation => operation.apply(windows, id),
    }
}

/// Asks the program of a window whether to close, and does what it answers. A window that
/// waits for a dialog only shows that dialog.
pub fn close<P: Program + ?Sized>(windows: &mut Windows<P>, id: WindowId, shell: &mut Shell) {
    if windows.dialog_of(id).is_some() {
        windows.raise(id);
        return;
    }

    let Some(window) = windows.get_mut(id) else {
        return;
    };

    match window.content.on_close(shell) {
        Closing::Close => windows.remove(id),
        Closing::Minimize => windows.minimize(id),
        Closing::Keep => {}
    }
}

/// Draws one dithered outline, as thick as the border of a window.
pub fn paint_drag_outline(painter: &Painter, rect: Rect) {
    let rect = rect.round();
    let width = METRICS.sizable_border;
    let inner = rect.shrink(width);

    for side in [
        rect.with_max_y(inner.top()),
        rect.with_min_y(inner.bottom()),
        inner.with_min_x(rect.left()).with_max_x(inner.left()),
        inner.with_min_x(inner.right()).with_max_x(rect.right()),
    ] {
        paint_dither(painter, side);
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
fn control_menu(
    border: Border,
    maximized: bool,
    minimized: bool,
    host: Host,
) -> Vec<Entry<'static, Operation>> {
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

/// Draws a window on a layer of its own. `content` draws what is inside.
fn show_on_layer(
    ui: &Ui,
    root: WindowId,
    id: WindowId,
    window: &request::Window<'_>,
    bounds: Rect,
    content: impl FnOnce(&mut Ui),
) -> Vec<Operation> {
    let area = Area::new(window_layer(id).id)
        .order(Order::Middle)
        .movable(false)
        .constrain(false)
        .sense(Sense::hover())
        .fixed_pos(window.rect.min)
        .default_size(window.rect.size())
        .fade_in(false);

    if root != id {
        ui.ctx().set_sublayer(window_layer(root), area.layer());
    }

    if window.active {
        ui.ctx().move_to_top(window_layer(root));
    }

    let response = area.show(ui.ctx(), |ui| {
        ui.expand_to_include_rect(window.rect);
        let (operations, mut client) = show_frame(ui, window, bounds, Host::Desktop);
        content(&mut client);

        if window.blocked {
            block(ui, window.rect);
        }

        operations
    });

    response.inner
}

/// Draws frame and title bar of a window, but nothing outside of `bounds`. Returns what the user
/// did to them, and the empty client area.
pub fn show_frame(
    ui: &mut Ui,
    window: &request::Window<'_>,
    bounds: Rect,
    host: Host,
) -> (Vec<Operation>, Ui) {
    ui.set_clip_rect(window.rect.intersect(bounds));
    let mut frame = Frame {
        window,
        host,
        operations: Vec::new(),
    };
    frame.handle_border(ui);

    if !window.maximized {
        frame.paint_border(ui.painter(), window.border);
    }

    frame.show_caption(ui, window.caption);
    let operations = frame.operations;

    theme::fill(ui.painter(), window.client, theme::WHITE);
    let builder = UiBuilder::new().id_salt("client").max_rect(window.client);
    let mut content = ui.new_child(builder);
    content.shrink_clip_rect(window.client);

    (operations, content)
}

/// Keeps the pointer away from everything that was drawn in a window.
pub fn block(ui: &Ui, rect: Rect) {
    let id = ui.scope_id().with("blocked");
    ui.interact(rect, id, Sense::CLICK | Sense::DRAG);
}

/// A window while its frame is drawn.
struct Frame<'a> {
    /// The window and its places on the screen.
    window: &'a request::Window<'a>,
    /// What the window lives on.
    host: Host,
    /// Collects what the user did.
    operations: Vec<Operation>,
}

impl Frame<'_> {
    /// Resizes by the border. Also keeps the pointer from reaching anything below the window.
    fn handle_border(&mut self, ui: &Ui) {
        let response = ui.interact(
            self.window.rect,
            ui.scope_id().with("border"),
            Sense::CLICK | Sense::DRAG,
        );

        if let Some(edge) = self.window.hovered.filter(|_| response.hovered()) {
            ui.ctx().set_cursor_icon(cursor(edge));
        }

        if let Some(edge) = self.window.pressed
            && let Some(delta) = response.total_drag_delta()
        {
            self.operations
                .push(Operation::Drag(Grip::Border(edge), delta));
            ui.ctx().set_cursor_icon(cursor(edge));
        }

        if response.drag_stopped() {
            self.operations.push(Operation::Drop);
        }
    }

    /// Draws the border: flat bands between black lines, with marks where the corners end.
    fn paint_border(&self, painter: &Painter, border: Border) {
        let rect = self.window.rect;
        let width = METRICS.border(border);
        let band = match border {
            Border::Dialog if self.window.active => theme::NAVY,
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
    fn show_caption(&mut self, ui: &Ui, rect: Rect) {
        self.handle_caption(ui, rect);

        let (background, text) = if self.window.active {
            (theme::NAVY, theme::WHITE)
        } else {
            (theme::WHITE, theme::BLACK)
        };
        theme::fill(ui.painter(), rect, background);
        theme::hline(ui.painter(), rect.left_bottom(), rect.width(), theme::BLACK);

        self.show_control_box(ui, rect.with_max_x(rect.left() + METRICS.caption));
        let buttons = self.show_caption_buttons(ui, rect);

        let label = rect
            .with_min_x(rect.left() + METRICS.caption + 1.0)
            .with_max_x(rect.right() - buttons);
        paint_title(
            &ui.painter().with_clip_rect(label.intersect(ui.clip_rect())),
            label,
            self.window.title.to_owned(),
            text,
        );
    }

    /// Moves the window by its title bar. A double click maximizes or restores it.
    fn handle_caption(&mut self, ui: &Ui, rect: Rect) {
        let response = ui.interact(
            rect,
            ui.scope_id().with("caption"),
            Sense::CLICK | Sense::DRAG,
        );
        response.widget_info(|| WidgetInfo::labeled(Role::TitleBar, true, self.window.title));

        if response.double_clicked() && self.window.border == Border::Sizable {
            self.operations.push(Operation::ToggleMaximized);
        }

        if let Some(delta) = response.total_drag_delta() {
            self.operations.push(Operation::Drag(Grip::Caption, delta));
        }

        if response.drag_stopped() {
            self.operations.push(Operation::Drop);
        }
    }

    /// The box at the left: one click opens the control menu, two close the window.
    fn show_control_box(&mut self, ui: &Ui, rect: Rect) {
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
            self.operations.push(Operation::Close);
        } else if response.clicked() {
            menu::toggle(ui.ctx(), id, 0);
        }

        let entries = control_menu(self.window.border, self.window.maximized, false, self.host);
        let anchor = (Align2::LEFT_TOP, rect.left_bottom());
        self.operations
            .extend(menu::popup(ui, id, 0, anchor, rect, &entries));
    }

    /// Draws the minimize and maximize buttons and returns the width they take.
    fn show_caption_buttons(&mut self, ui: &Ui, rect: Rect) -> f32 {
        let minimize = (Operation::Minimize, Arrow::Down, "Minimize");
        let maximize = if self.window.maximized {
            (Operation::ToggleMaximized, Arrow::Both, "Restore")
        } else {
            (Operation::ToggleMaximized, Arrow::Up, "Maximize")
        };
        let buttons: &[_] = match self.window.border {
            Border::Sizable => &[maximize, minimize],
            Border::Fixed => &[minimize],
            Border::Dialog => &[],
        };

        let mut right = rect.right();
        for (operation, arrow, label) in buttons {
            let button = rect.with_min_x(right - METRICS.caption).with_max_x(right);
            right = button.left() - 1.0;
            theme::vline(
                ui.painter(),
                pos2(right, rect.top()),
                METRICS.caption,
                theme::BLACK,
            );

            let response = ui.interact(button, ui.scope_id().with(label), Sense::CLICK);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, *label));
            let pressed = response.is_pointer_button_down_on() && response.contains_pointer();
            theme::bevel(ui.painter(), button, 1, pressed);
            arrow.paint(ui.painter(), button, pressed);

            if response.clicked() {
                self.operations.push(*operation);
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
    let corner = width + METRICS.caption;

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
