//! Draws window frames, title bars and minimized icons, and turns input into window operations.
//!
//! [`retroui_wm`] decides where everything is. This module is its frontend for egui and gives
//! windows their look. It is used twice, like in the original: for the windows on the desktop,
//! and for the program groups inside of Program Manager.

use eframe::egui::{
    Align2, Area, Color32, Context, CursorIcon, Id, LayerId, Order, Painter, Pos2, Rect, Sense,
    TextureHandle, TextureOptions, TextureWrapMode, Ui, UiBuilder, Vec2, WidgetInfo,
    accesskit::Role, epaint::ColorImage, pos2, vec2,
};

use retroui_wm::{Edge, Grip, Manager, Metrics, Show, Visible, Window, WindowId};

use crate::{
    icons, menu,
    menu::Entry,
    program::{Border, Closing, Command, Program, Shell},
    theme,
};

/// The sizes of window frames in Windows 3.11.
const METRICS: Metrics = Metrics {
    caption: 18.0,
    caption_line: 1.0,
    sizable_border: 4.0,
    fixed_border: 1.0,
    dialog_border: 5.0,
    icon: icons::CELL,
    magnet: 8.0,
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
    /// Show where it would land if released now, after the pointer moved this far.
    Drag(Grip, Vec2),
    /// Move it to where the outline is, and what shares the dragged border.
    Drop,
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

/// Draws all windows into `bounds` and applies what the user did to them.
///
/// `shell` is the view of the surrounding window or of the desktop. Only if that is active can
/// one of these windows be active.
pub fn show<P: Program + ?Sized>(
    windows: &mut Windows<P>,
    ui: &mut Ui,
    bounds: Rect,
    host: Host,
    shell: &mut Shell,
) {
    windows.set_area(bounds.size());
    raise_pressed(windows, ui, bounds, host);

    let mut operations = Vec::new();
    show_icons(windows, ui, bounds, host, &mut operations);

    for visible in windows.visible() {
        let edge = hovered_edges(windows, ui, bounds, visible.id);
        let Some(window) = windows.get_mut(visible.id) else {
            continue;
        };

        let mut frame = Frame {
            window: Visible {
                active: shell.active && visible.active,
                ..visible.translate(bounds.min.to_vec2())
            },
            bounds,
            host,
            edge,
            operations: &mut operations,
        };
        frame.show_window(ui, window, shell);
    }

    for (id, operation) in operations {
        apply(windows, id, operation, host, shell);
        ui.ctx().request_repaint();
    }

    show_drag_outlines(windows, ui, bounds, host);
}

/// The edges of a window under the pointer, and where the button went down.
fn hovered_edges<P: Program + ?Sized>(
    windows: &Windows<P>,
    ui: &Ui,
    bounds: Rect,
    id: WindowId,
) -> Edges {
    let edge = |position: Option<Pos2>| {
        position.and_then(|position| windows.edge_at(id, position - bounds.min.to_vec2()))
    };

    ui.input(|input| Edges {
        hovered: edge(input.pointer.hover_pos()),
        pressed: edge(input.pointer.press_origin()),
    })
}

/// Activates the window under the pointer when a button goes down.
fn raise_pressed<P: Program + ?Sized>(windows: &mut Windows<P>, ui: &Ui, bounds: Rect, host: Host) {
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

    if let Some(id) = windows.window_at(position - bounds.min.to_vec2()) {
        windows.raise(id);
    }
}

/// Draws the minimized windows. One click opens the control menu, two restore the window.
fn show_icons<P: Program + ?Sized>(
    windows: &Windows<P>,
    ui: &Ui,
    bounds: Rect,
    host: Host,
    operations: &mut Vec<(WindowId, Operation)>,
) {
    for (window, cell) in windows.minimized() {
        let cell = cell.translate(bounds.min.to_vec2());
        let id = Id::unique(("minimized", window.id()));
        let program = &window.content;
        let selected = menu::is_open_for(ui.ctx(), id);
        let response = icons::labelled(ui, id, cell, &program.icon(), &program.title(), selected);

        if response.double_clicked() {
            menu::close(ui.ctx());
            operations.push((window.id(), Operation::Restore));
        } else if response.clicked() {
            menu::toggle(ui.ctx(), id, 0);
        }

        let entries = control_menu(window, host);
        // Upwards, so that the second click of a double click still hits the icon.
        let anchor = (Align2::LEFT_BOTTOM, cell.left_top());
        if let Some(operation) = menu::popup(ui, id, 0, anchor, cell, &entries) {
            operations.push((window.id(), operation));
        }
    }
}

/// Carries out one operation.
fn apply<P: Program + ?Sized>(
    windows: &mut Windows<P>,
    id: WindowId,
    operation: Operation,
    host: Host,
    shell: &mut Shell,
) {
    // The program may open a dialog, which then belongs to this window.
    if host == Host::Desktop {
        shell.window = id;
    }

    match operation {
        Operation::Restore => windows.restore(id),
        Operation::Minimize => windows.minimize(id),
        Operation::ToggleMaximized => {
            windows.switch_to(id);
            windows.toggle_maximized(id);
        }
        Operation::Close => close(windows, id, shell),
        Operation::TaskList => shell.send(Command::ShowTaskList),
        Operation::Drag(grip, delta) => windows.drag(id, grip, delta),
        Operation::Drop => windows.drop_dragged(),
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

/// Draws the dithered outlines of the windows that are being moved or resized.
fn show_drag_outlines<P: Program + ?Sized>(
    windows: &Windows<P>,
    ui: &Ui,
    bounds: Rect,
    host: Host,
) {
    let painter = match host {
        Host::Desktop => ui
            .ctx()
            .layer_painter(LayerId::new(Order::Foreground, Id::unique("drag-outline"))),
        Host::Window => ui.painter().clone(),
    };
    let painter = painter.with_clip_rect(bounds);

    for rect in windows.outlines() {
        paint_drag_outline(&painter, rect.translate(bounds.min.to_vec2()).round());
    }
}

/// Draws one dithered outline, as thick as the border of a window.
fn paint_drag_outline(painter: &Painter, rect: Rect) {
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
fn control_menu<P: Program + ?Sized>(
    window: &Window<Box<P>>,
    host: Host,
) -> Vec<Entry<'static, Operation>> {
    let border = window.border();
    let maximized = window.show() == Show::Maximized;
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

/// The parts of a border that the pointer has to do with.
#[derive(Clone, Copy)]
struct Edges {
    /// Below the pointer.
    hovered: Option<Edge>,
    /// Where the button went down, while it is held.
    pressed: Option<Edge>,
}

/// The context in which one window is drawn.
struct Frame<'a> {
    /// The window and its places on the screen.
    window: Visible,
    /// The area of the manager on the screen. Nothing is drawn outside of it.
    bounds: Rect,
    /// What the window lives on.
    host: Host,
    /// Where the pointer touches the border.
    edge: Edges,
    /// Collects what the user did.
    operations: &'a mut Vec<(WindowId, Operation)>,
}

impl Frame<'_> {
    /// Draws a window, on a layer of its own if it is on the desktop.
    fn show_window<P: Program + ?Sized>(
        &mut self,
        ui: &mut Ui,
        window: &mut Window<Box<P>>,
        shell: &mut Shell,
    ) {
        let id = window_layer(window.id()).id;

        if self.host == Host::Window {
            let mut ui = ui.new_child(UiBuilder::new().id_salt(id).max_rect(self.window.rect));
            self.show_contents(&mut ui, window, shell);
            return;
        }

        let area = Area::new(id)
            .order(Order::Middle)
            .movable(false)
            .constrain(false)
            .sense(Sense::hover())
            .fixed_pos(self.window.rect.min)
            .default_size(self.window.rect.size())
            .fade_in(false);

        if self.window.root != window.id() {
            ui.ctx()
                .set_sublayer(window_layer(self.window.root), area.layer());
        }

        if self.window.active {
            ui.ctx().move_to_top(window_layer(self.window.root));
        }

        area.show(ui.ctx(), |ui| {
            ui.expand_to_include_rect(self.window.rect);
            shell.window = window.id();
            self.show_contents(ui, window, shell);
        });
    }

    /// Draws frame, title bar and client area, from bottom to top.
    fn show_contents<P: Program + ?Sized>(
        &mut self,
        ui: &mut Ui,
        window: &mut Window<Box<P>>,
        shell: &mut Shell,
    ) {
        ui.set_clip_rect(self.window.rect.intersect(self.bounds));
        self.handle_border(ui, window);

        if window.show() != Show::Maximized {
            self.paint_border(ui.painter(), window.border());
        }

        self.show_caption(ui, self.window.caption, window);

        let client = self.window.client;
        theme::fill(ui.painter(), client, theme::WHITE);

        let mut content = ui.new_child(UiBuilder::new().id_salt("client").max_rect(client));
        content.shrink_clip_rect(client);

        let parent_active = std::mem::replace(&mut shell.active, self.window.active);
        window.content.ui(&mut content, shell);
        shell.active = parent_active;

        if self.window.blocked {
            let id = ui.scope_id().with("blocked");
            ui.interact(self.window.rect, id, Sense::CLICK | Sense::DRAG);
        }
    }

    /// Resizes by the border. Also keeps the pointer from reaching anything below the window.
    fn handle_border<P: Program + ?Sized>(&mut self, ui: &Ui, window: &Window<Box<P>>) {
        let response = ui.interact(
            self.window.rect,
            ui.scope_id().with("border"),
            Sense::CLICK | Sense::DRAG,
        );

        if let Some(edge) = self.edge.hovered.filter(|_| response.hovered()) {
            ui.ctx().set_cursor_icon(cursor(edge));
        }

        if let Some(edge) = self.edge.pressed
            && let Some(delta) = response.total_drag_delta()
        {
            let operation = Operation::Drag(Grip::Border(edge), delta);
            self.operations.push((window.id(), operation));
            ui.ctx().set_cursor_icon(cursor(edge));
        }

        if response.drag_stopped() {
            self.operations.push((window.id(), Operation::Drop));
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
    fn show_caption<P: Program + ?Sized>(&mut self, ui: &Ui, rect: Rect, window: &Window<Box<P>>) {
        let title = window.content.title();
        self.handle_caption(ui, rect, window, &title);

        let (background, text) = if self.window.active {
            (theme::NAVY, theme::WHITE)
        } else {
            (theme::WHITE, theme::BLACK)
        };
        theme::fill(ui.painter(), rect, background);
        theme::hline(ui.painter(), rect.left_bottom(), rect.width(), theme::BLACK);

        self.show_control_box(ui, rect.with_max_x(rect.left() + METRICS.caption), window);
        let buttons = self.show_caption_buttons(ui, rect, window);

        let label = rect
            .with_min_x(rect.left() + METRICS.caption + 1.0)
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
        window: &Window<Box<P>>,
        title: &str,
    ) {
        let response = ui.interact(
            rect,
            ui.scope_id().with("caption"),
            Sense::CLICK | Sense::DRAG,
        );
        response.widget_info(|| WidgetInfo::labeled(Role::TitleBar, true, title));

        if response.double_clicked() && window.border() == Border::Sizable {
            self.operations
                .push((window.id(), Operation::ToggleMaximized));
        }

        if let Some(delta) = response.total_drag_delta() {
            let operation = Operation::Drag(Grip::Caption, delta);
            self.operations.push((window.id(), operation));
        }

        if response.drag_stopped() {
            self.operations.push((window.id(), Operation::Drop));
        }
    }

    /// The box at the left: one click opens the control menu, two close the window.
    fn show_control_box<P: Program + ?Sized>(
        &mut self,
        ui: &Ui,
        rect: Rect,
        window: &Window<Box<P>>,
    ) {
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
            self.operations.push((window.id(), Operation::Close));
        } else if response.clicked() {
            menu::toggle(ui.ctx(), id, 0);
        }

        let entries = control_menu(window, self.host);
        let anchor = (Align2::LEFT_TOP, rect.left_bottom());
        if let Some(operation) = menu::popup(ui, id, 0, anchor, rect, &entries) {
            self.operations.push((window.id(), operation));
        }
    }

    /// Draws the minimize and maximize buttons and returns the width they take.
    fn show_caption_buttons<P: Program + ?Sized>(
        &mut self,
        ui: &Ui,
        rect: Rect,
        window: &Window<Box<P>>,
    ) -> f32 {
        let minimize = (Operation::Minimize, Arrow::Down, "Minimize");
        let maximize = if window.show() == Show::Maximized {
            (Operation::ToggleMaximized, Arrow::Both, "Restore")
        } else {
            (Operation::ToggleMaximized, Arrow::Up, "Maximize")
        };
        let buttons: &[_] = match window.border() {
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
                self.operations.push((window.id(), *operation));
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
