//! Carries out the requests of programs with egui.
//!
//! [`EguiHost`] is what is behind the [`Ui`](retroui_app::Ui) of a program. It translates
//! positions, which programs count from the corner of their window, and draws with the same
//! controls as the desktop itself.

use std::{collections::HashMap, rc::Rc, time::Duration};

use eframe::egui::{
    self, Color32, ColorImage, CursorIcon, FontId, Id, Mesh, Pos2, Rect, Shape, Stroke,
    TextureHandle, TextureOptions, UiBuilder, Vec2, WidgetInfo, accesskit, pos2,
};
use jiff::{Timestamp, ZonedDateTime};
use retroui_app::{
    Area, Border, Color, Cursor, Drag, Event, Frame, Host, Interaction, Key, LocalTime, Modifiers,
    Pointer, Role, Sense, TEXT_HEIGHT, TextArea, View,
    request::{self, Answer, Operation, Request},
};

use crate::{
    calls::Calls,
    controls, editor, frame, icons, menu,
    program::{Service, Shell},
    sound, sprite, storage, theme,
};

/// Longest side of an image. Graphics cards cannot show much larger ones.
const MAX_IMAGE: usize = 2048;
/// How many images a program may have.
const MAX_IMAGES: usize = 1024;
/// How deep windows inside of windows can be nested.
const MAX_DEPTH: usize = 8;
/// How many pixels all images of a program may have together.
const MAX_PIXELS: usize = 16 << 20;

/// The desktop, as seen by one program.
#[derive(Default)]
pub struct EguiHost {
    /// The window while it is drawn, and the windows inside of it that are being drawn. The last
    /// one is drawn at the moment.
    windows: Vec<Window>,
    /// The images of the program.
    images: HashMap<u64, TextureHandle>,
    /// The services that the program can find.
    services: Rc<[Service]>,
    /// The calls that the program has made.
    pub calls: Calls,
}

/// A window while it is drawn.
struct Window {
    /// Draws into the client area.
    ui: egui::Ui,
    /// The part of the screen that is free to draw on.
    bounds: Rect,
    /// Whether the window has the keyboard.
    active: bool,
    /// Whether screen readers read its texts as soon as they appear, as in dialogs.
    announces: bool,
    /// Whether a menu was open at the beginning of the frame, which then gets all keys.
    menu_was_open: bool,
    /// For a window inside of another one that must not react: its whole rectangle.
    blocked: Option<Rect>,
}

impl EguiHost {
    /// Lets the program see what the window that is about to do something sees.
    pub fn enter(&mut self, shell: &Shell) {
        self.services = shell.services.clone();
        self.calls.enter(shell.window.number());
    }

    /// Begins to draw a window whose client area is the maximum rectangle of `ui`.
    pub fn begin(&mut self, ui: &mut egui::Ui, active: bool, border: Border) -> Frame {
        let client = ui.max_rect();
        let ui = ui.new_child(UiBuilder::new().id_salt("program").max_rect(client));
        let local = |position: Pos2| position - client.min.to_vec2();

        let frame = ui.input(|input| Frame {
            size: client.size(),
            active,
            can_paste: cfg!(not(target_arch = "wasm32")),
            time: input.time,
            pointer: Pointer {
                position: input.pointer.interact_pos().map(local),
                origin: input.pointer.press_origin().map(local),
                held: input.pointer.primary_down(),
                pressed: input.pointer.primary_pressed(),
                released: input.pointer.primary_released(),
            },
        });
        self.windows.clear();
        self.windows.push(Window {
            bounds: ui.clip_rect(),
            active,
            announces: border == Border::Dialog,
            menu_was_open: menu::is_open(ui.ctx()),
            blocked: None,
            ui,
        });

        frame
    }

    /// Ends what [`EguiHost::begin`] began.
    pub fn end(&mut self) {
        self.windows.clear();
    }

    /// Shows the frame of a window inside of the current one, and draws into it from now on.
    fn begin_window(&mut self, window: &request::Window<'_>) -> Answer {
        let depth = self.windows.len();

        match self.windows.last_mut() {
            Some(outer) if depth < MAX_DEPTH => {
                let (operations, inner) = outer.open(window);
                self.windows.push(inner);

                Answer::Operations(operations)
            }
            _ => Answer::Done,
        }
    }

    /// Goes back to the surrounding window.
    fn end_window(&mut self) -> Answer {
        if self.windows.len() > 1
            && let Some(inner) = self.windows.pop()
            && let Some(rect) = inner.blocked
        {
            frame::block(&inner.ui, rect);
        }

        Answer::Done
    }

    /// Carries out the requests that show an icon. The program has to define it before.
    fn icon(&self, request: &Request<'_>) -> Answer {
        let (Request::Icon { image, .. } | Request::MinimizedWindow { image, .. }) = request else {
            return Answer::Done;
        };

        match (self.windows.last(), self.images.get(image)) {
            (Some(window), Some(texture)) => window.icon(request, texture),
            _ => Answer::Flag(false),
        }
    }

    /// Defines or replaces an image. Ignored if it is damaged or too large.
    fn define_image(&mut self, key: u64, width: usize, pixels: &[u8]) {
        let Some(window) = self.windows.last() else {
            return;
        };
        let height = pixels.len().checked_div(width).unwrap_or(0);
        let is_valid = (1..=MAX_IMAGE).contains(&width)
            && (1..=MAX_IMAGE).contains(&height)
            && width * height == pixels.len();

        let others = self.images.iter().filter(|(other, _)| **other != key);
        let used: usize = others
            .map(|(_, texture)| texture.resolution().iter().product::<usize>())
            .sum();

        let is_new = !self.images.contains_key(&key);
        let is_full = is_new && self.images.len() >= MAX_IMAGES;

        if !is_valid || is_full || used + pixels.len() > MAX_PIXELS {
            return;
        }

        let colors = pixels.iter().map(|index| sprite::color(*index)).collect();
        let image = ColorImage::new([width, height], colors);

        if let Some(texture) = self.images.get_mut(&key) {
            texture.set(image, TextureOptions::NEAREST);
        } else {
            let name = format!("program-{key}");
            let texture = window
                .ui
                .ctx()
                .load_texture(name, image, TextureOptions::NEAREST);
            self.images.insert(key, texture);
        }
    }
}

impl Host for EguiHost {
    fn call(&mut self, request: Request<'_>) -> Answer {
        match request {
            Request::Time => Answer::Time(local_time()),
            // Tests have to know what is random.
            Request::Seed if cfg!(test) => Answer::Seed(1),
            // The lowest bits change fastest; the sign and the seconds do not matter.
            Request::Seed => Answer::Seed(Timestamp::now().as_microsecond().unsigned_abs()),
            Request::Version => {
                let version = concat!(env!("CARGO_PKG_NAME"), " ", env!("CARGO_PKG_VERSION"));
                Answer::Text(Some(version.into()))
            }
            // Only modules have these, and the loader takes care of them.
            Request::Fork | Request::Resource => Answer::Done,
            Request::ReserveCall => Answer::Call(self.calls.reserve()),
            Request::Find(name) => Answer::Peers(
                self.services
                    .iter()
                    .filter(|service| service.name.eq_ignore_ascii_case(name))
                    .map(|service| service.peer.clone())
                    .collect(),
            ),
            Request::ListFiles(extension) => Answer::Files(storage::list(extension)),
            Request::ReadFile(name) => Answer::File(storage::read(name)),
            Request::WriteFile { name, text } => Answer::Written(storage::write(name, text)),
            Request::RemoveFile(name) => Answer::Written(storage::remove(name)),
            Request::Play { rate, samples } => {
                sound::play(rate, samples);
                Answer::Done
            }
            Request::DefineImage { key, width, pixels } => {
                self.define_image(key, width, pixels);
                Answer::Done
            }
            Request::Image { key, corners } => {
                let (Some(window), Some(texture)) = (self.windows.last(), self.images.get(&key))
                else {
                    return Answer::Flag(false);
                };
                window.images(texture, &corners);
                Answer::Flag(true)
            }
            Request::Window(window) => self.begin_window(&window),
            Request::EndWindow => self.end_window(),
            Request::Icon { .. } | Request::MinimizedWindow { .. } => self.icon(&request),
            request => self
                .windows
                .last_mut()
                .map_or(Answer::Done, |window| window.call(request)),
        }
    }
}

impl Window {
    /// Distance from the corner of the screen to the corner of the client area.
    fn origin(&self) -> Vec2 {
        self.ui.max_rect().min.to_vec2()
    }

    /// Shows the frame of a window inside of this one.
    fn open(&mut self, window: &request::Window<'_>) -> (Vec<Operation>, Self) {
        let window = request::Window {
            rect: self.place(window.rect),
            caption: self.place(window.caption),
            client: self.place(window.client),
            active: window.active && self.active,
            ..*window
        };
        let builder = UiBuilder::new()
            .id_salt(("window", window.id))
            .max_rect(window.rect);
        let mut ui = self.ui.new_child(builder);
        let bounds = self.ui.clip_rect();
        let (operations, client) = frame::show_frame(&mut ui, &window, bounds, frame::Host::Window);

        let inner = Self {
            bounds: client.clip_rect(),
            active: window.active,
            announces: self.announces,
            menu_was_open: self.menu_was_open,
            blocked: window.blocked.then_some(window.rect),
            ui: client,
        };

        (operations, inner)
    }

    /// Shows an icon, or a minimized window.
    fn icon(&self, request: &Request<'_>, texture: &TextureHandle) -> Answer {
        match *request {
            Request::Icon {
                id,
                rect,
                label,
                selected,
                ..
            } => {
                let (id, cell) = (self.id(id), self.place(rect));
                let sense = egui::Sense::CLICK | egui::Sense::DRAG;
                let response =
                    icons::labelled(&self.ui, (id, sense), cell, texture, label, selected);
                Answer::Interaction(self.interaction(&response))
            }
            Request::MinimizedWindow {
                id,
                rect,
                title,
                border,
                ..
            } => {
                let (id, cell) = (self.ui.scope_id().with(("window", id)), self.place(rect));
                let host = frame::Host::Window;
                let operations = frame::show_icon(&self.ui, id, cell, texture, title, border, host);
                Answer::Operations(operations)
            }
            _ => Answer::Done,
        }
    }

    /// Where a button of the pointer went down in `rect`, unless something lies above.
    fn pressed_at(&self, rect: Rect) -> Option<Pos2> {
        let position = frame::pressed_at(&self.ui, self.place(rect))?;
        let layer = self.ui.ctx().layer_id_at(position);

        (layer == Some(self.ui.layer_id())).then(|| position - self.origin())
    }

    /// Shows a text editor with one of the functions of [`editor`].
    fn edit<'a>(
        &mut self,
        area: TextArea<'a>,
        show: impl FnOnce(&mut egui::Ui, Id, Rect, bool, TextArea<'a>) -> (Option<String>, [usize; 2]),
    ) -> Answer {
        let (id, rect) = (self.id(area.id), self.place(area.rect));
        let (text, selection) = show(&mut self.ui, id, rect, self.active, area);

        Answer::TextArea { text, selection }
    }

    /// Carries out the requests that need a window.
    fn call(&mut self, request: Request<'_>) -> Answer {
        match request {
            Request::Area(area) => Answer::Interaction(self.area(&area)),
            Request::Button {
                id,
                rect,
                label,
                color,
            } => {
                let (id, rect) = (self.id(id), self.place(rect));
                let response =
                    theme::push_button(&self.ui, id, rect, label, convert(color), self.active);
                Answer::Interaction(self.interaction(&response))
            }
            Request::CheckBox {
                id,
                rect,
                label,
                checked,
            } => {
                let (id, rect) = (self.id(id), self.place(rect));
                let response = controls::check_box(&self.ui, id, rect, label, checked, self.active);
                Answer::Interaction(self.interaction(&response))
            }
            Request::TextField { id, rect, text } => {
                let (id, rect) = (self.id(id), self.place(rect));
                let mut text = text.to_owned();
                let response = controls::text_field(&mut self.ui, id, rect, &mut text, self.active);
                Answer::Text(response.changed().then_some(text))
            }
            Request::TextArea(area) => self.edit(area, editor::show),
            Request::SharedTextArea(area) => self.edit(area, editor::show_shared),
            Request::ListBox {
                id,
                rect,
                lines,
                selected,
            } => {
                let rect = self.place(rect);
                let lines = lines.into_iter();
                Answer::Picked(controls::list_box(&mut self.ui, id, rect, lines, selected))
            }
            Request::Scroll {
                id,
                rect,
                content,
                bars,
            } => {
                let rect = self.place(rect);
                let (visible, origin) = controls::scroll_view(&mut self.ui, id, rect, bars, |ui| {
                    let (place, _) = ui.allocate_exact_size(content, egui::Sense::hover());
                    (ui.clip_rect(), place.min)
                });
                Answer::View(View {
                    visible: visible.translate(-self.origin()),
                    origin: origin - self.origin(),
                })
            }
            Request::MenuBar(menus) => Answer::Chosen(self.menu_bar(&menus)),
            Request::PressedAt(rect) => Answer::Position(self.pressed_at(rect)),
            Request::Pressed(modifiers, key) => Answer::Flag(self.take_key(modifiers, key)),
            Request::Held(key) => Answer::Flag(self.is_held(key)),
            Request::Events if self.menu_was_open || !self.active => Answer::Events(Vec::new()),
            Request::Events => Answer::Events(
                self.ui
                    .input(|input| input.events.iter().filter_map(event).collect::<Vec<_>>())
                    .into_iter()
                    .filter(
                        |event| !matches!(event, Event::Key(_, key) if self.is_for_button(*key)),
                    )
                    .collect(),
            ),
            Request::Copy(text) => {
                self.ui.ctx().copy_text(text.into());
                Answer::Done
            }
            Request::RepaintAfter(seconds) => {
                let delay = Duration::try_from_secs_f32(seconds).unwrap_or_default();
                self.ui.ctx().request_repaint_after(delay);
                Answer::Done
            }
            Request::MeasureText(text) => {
                let galley = self.ui.painter().layout_no_wrap(
                    text.into(),
                    theme::system_font(),
                    theme::BLACK,
                );
                Answer::Width(galley.size().x)
            }
            request => {
                self.draw(request);
                Answer::Done
            }
        }
    }

    /// Takes a key from the input if it was pressed and belongs to this window.
    fn take_key(&self, modifiers: Modifiers, key: Key) -> bool {
        let modifiers = egui::Modifiers {
            alt: modifiers.alt,
            shift: modifiers.shift,
            command: modifiers.command,
            ..egui::Modifiers::NONE
        };
        let take = |key| self.ui.input_mut(|input| input.consume_key(modifiers, key));

        self.active
            && !self.menu_was_open
            && !self.is_for_button(key)
            && to_egui(key).is_some_and(take)
    }

    /// Whether a key presses the button that the user has reached with the tabulator.
    fn is_for_button(&self, key: Key) -> bool {
        matches!(key, Key::Enter | Key::Space) && theme::is_button_focused(self.ui.ctx())
    }

    /// Whether a key is down, as far as this window has to know.
    fn is_held(&self, key: Key) -> bool {
        let is_down = |key| self.ui.input(|input| input.key_down(key));

        self.active && !self.menu_was_open && to_egui(key).is_some_and(is_down)
    }

    /// Carries out the requests that only draw.
    fn draw(&mut self, request: Request<'_>) {
        let origin = self.origin();
        let painter = self.ui.painter();

        match request {
            Request::Fill(rect, color) => {
                theme::fill(painter, rect.translate(origin), convert(color));
            }
            Request::Line { ends, width, color } => {
                let stroke = Stroke::new(width, convert(color));
                painter.line_segment(ends.map(|end| end + origin), stroke);
            }
            Request::Polygon(corners, color) => {
                let corners = corners.iter().map(|corner| *corner + origin).collect();
                painter.add(Shape::convex_polygon(corners, convert(color), Stroke::NONE));
            }
            Request::Circle {
                center,
                radius,
                width,
                color,
            } => {
                let stroke = Stroke::new(width, convert(color));
                painter.circle_stroke(center + origin, radius, stroke);
            }
            Request::Text {
                position,
                align,
                scale,
                text,
                color,
            } => {
                let font = FontId::new(TEXT_HEIGHT * scale, theme::system_font().family);
                painter.text(position + origin, align, text, font, convert(color));
            }
            Request::Bevel {
                rect,
                depth,
                pressed,
            } => theme::bevel(painter, rect.translate(origin), depth, pressed),
            Request::Outline(rect, color) => {
                theme::outline(painter, rect.translate(origin), convert(color));
            }
            Request::DragOutline(rect) => {
                frame::paint_drag_outline(painter, rect.translate(origin));
            }
            Request::Clip(rect) => {
                let whole = self.ui.max_rect();
                let clip = rect.map_or(whole, |rect| rect.translate(origin).intersect(whole));
                self.ui.set_clip_rect(clip.intersect(self.bounds));
            }
            _ => {}
        }
    }

    /// Draws an image in its own size at all places.
    fn images(&self, texture: &TextureHandle, corners: &[Pos2]) {
        let mut mesh = Mesh::with_texture(texture.id());

        for corner in corners {
            mesh.add_rect_with_uv(
                Rect::from_min_size(*corner + self.origin(), texture.resolution_vec2()),
                Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }

        self.ui.painter().add(mesh);
    }

    /// A rectangle of the program on the screen.
    fn place(&self, rect: Rect) -> Rect {
        rect.translate(self.origin())
    }

    /// An identity of the program for egui.
    fn id(&self, id: u64) -> egui::Id {
        self.ui.scope_id().with(id)
    }

    /// Lets a part of the window react to the pointer.
    fn area(&self, area: &Area<'_>) -> Interaction {
        let sense = match area.sense {
            Sense::Nothing => egui::Sense::hover(),
            Sense::Click => egui::Sense::CLICK,
            Sense::ClickAndDrag => egui::Sense::CLICK | egui::Sense::DRAG,
        };
        let role = match area.role {
            Role::Button => accesskit::Role::Button,
            Role::ListItem => accesskit::Role::ListItem,
            Role::Label => accesskit::Role::Label,
            Role::Canvas => accesskit::Role::Canvas,
            Role::Grid => accesskit::Role::Grid,
            Role::Group => accesskit::Role::Group,
        };
        let response = self
            .ui
            .interact(self.place(area.rect), self.id(area.id), sense);
        response.widget_info(|| match area.selected {
            Some(selected) => WidgetInfo::selected(role, true, selected, area.label),
            None => WidgetInfo::labeled(role, true, area.label),
        });

        if self.announces && role == accesskit::Role::Label {
            let announce = |node: &mut accesskit::Node| node.set_live(accesskit::Live::Polite);
            self.ui.ctx().accesskit_node_builder(response.id, announce);
        }

        if area.cursor == Cursor::Crosshair && response.hovered() {
            self.ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }

        self.interaction(&response)
    }

    /// Tells a program what egui found out.
    fn interaction(&self, response: &egui::Response) -> Interaction {
        let drag = if response.drag_started() {
            Drag::Started
        } else if response.drag_stopped() {
            Drag::Stopped
        } else if response.dragged() {
            Drag::Moving
        } else {
            Drag::None
        };

        Interaction {
            hovered: response.contains_pointer(),
            held: response.is_pointer_button_down_on(),
            secondary_clicked: response.secondary_clicked(),
            clicks: u8::from(response.clicked()) + u8::from(response.double_clicked()),
            drag,
            position: response
                .interact_pointer_pos()
                .map(|position| position - self.origin()),
        }
    }

    /// Draws the menu bar at the top. Returns the indices of the chosen menu and entry.
    fn menu_bar(&self, menus: &[request::Menu<'_>]) -> Option<(usize, usize)> {
        let client = self.ui.max_rect();
        let bar = client.with_max_y(client.top() + menu::HEIGHT);
        let menus: Vec<_> = menus
            .iter()
            .enumerate()
            .map(|(index, menu)| menu::Menu {
                title: menu.title,
                entries: menu
                    .entries
                    .iter()
                    .enumerate()
                    .map(|(line, entry)| menu_entry(entry, (index, line)))
                    .collect(),
            })
            .collect();

        menu::bar(&self.ui, bar, &menus, self.active)
    }
}

/// An entry of a menu, or a separator if it has no label.
fn menu_entry<'a>(
    entry: &request::Entry<'a>,
    place: (usize, usize),
) -> menu::Entry<'a, (usize, usize)> {
    if entry.label.is_empty() {
        return menu::Entry::separator();
    }

    menu::Entry::new(entry.label, place)
        .shortcut(entry.shortcut)
        .enabled(entry.enabled)
        .checked(entry.checked)
}

/// A colour of a program for egui.
const fn convert(color: Color) -> Color32 {
    Color32::from_rgb(color.red, color.green, color.blue)
}

/// The key of egui that a program means.
fn to_egui(key: Key) -> Option<egui::Key> {
    match key {
        Key::Char(letter) => egui::Key::from_name(letter.encode_utf8(&mut [0; 4])),
        Key::Function(number) => egui::Key::from_name(&format!("F{number}")),
        // The others have the same names in both.
        named => egui::Key::from_name(&format!("{named:?}")),
    }
}

/// The key for programs, if they know it.
fn from_egui(key: egui::Key) -> Option<Key> {
    let name = key.symbol_or_name();
    let mut letters = name.chars();

    match (letters.next(), letters.next()) {
        (Some(letter), None) if letter.is_ascii_alphanumeric() => Some(Key::Char(letter)),
        (Some('F'), Some(_)) => name[1..].parse().ok().map(Key::Function),
        _ => Key::NAMED
            .into_iter()
            .find(|named| to_egui(*named) == Some(key)),
    }
}

/// An event for programs, if it came from the keyboard.
fn event(event: &egui::Event) -> Option<Event> {
    match event {
        egui::Event::Text(text) => Some(Event::Text(text.clone())),
        egui::Event::Paste(text) => Some(Event::Paste(text.clone())),
        egui::Event::Copy => Some(Event::Copy),
        egui::Event::Cut => Some(Event::Cut),
        egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => {
            let modifiers = Modifiers {
                shift: modifiers.shift,
                command: modifiers.command,
                alt: modifiers.alt,
            };
            Some(Event::Key(modifiers, from_egui(*key)?))
        }
        _ => None,
    }
}

/// Date and time where the user is.
fn local_time() -> LocalTime {
    let now = ZonedDateTime::now();
    let small = |value: i8| u8::try_from(value).unwrap_or(0);

    LocalTime {
        year: now.year(),
        month: small(now.month()),
        day: small(now.day()),
        hour: small(now.hour()),
        minute: small(now.minute()),
        second: small(now.second()),
        millisecond: u16::try_from(now.millisecond()).unwrap_or(0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All keys that programs know exist in egui, and come back as the same.
    #[test]
    fn keys_round_trip() {
        let letters = ('A'..='Z').chain('0'..='9').map(Key::Char);
        let functions = (1..=12).map(Key::Function);

        for key in Key::NAMED.into_iter().chain(letters).chain(functions) {
            assert_eq!(to_egui(key).and_then(from_egui), Some(key), "{key:?}");
        }
    }

    /// Windows that are never ended, and ends without a window, do no harm.
    #[test]
    fn unbalanced_windows() {
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(50.0, 50.0));
        let window = Request::Window(request::Window {
            id: 1,
            title: "Inner",
            border: retroui_app::Border::Sizable,
            maximized: false,
            rect,
            caption: rect,
            client: rect.translate(egui::vec2(20.0, 20.0)),
            active: true,
            blocked: true,
            hovered: None,
            pressed: None,
        });

        egui_kittest::Harness::new_ui(|ui| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                theme::install(ui.ctx());
                return;
            }

            let mut host = EguiHost::default();
            host.begin(ui, true, Border::Sizable);
            let outer = host.windows[0].ui.clip_rect();

            for depth in 2..20 {
                host.call(window.clone());
                assert_eq!(host.windows.len(), depth.min(MAX_DEPTH));

                host.call(Request::Clip(None));
                let clip = host.windows[host.windows.len() - 1].ui.clip_rect();
                assert!(!clip.is_positive() || outer.contains_rect(clip));
            }

            for _ in 0..20 {
                host.call(Request::EndWindow);
            }
            assert_eq!(host.windows.len(), 1);
            host.end();
        })
        .run_steps(2);
    }
}
