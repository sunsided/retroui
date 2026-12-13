//! Components, canvas and input of a window.

use std::{
    borrow::Cow,
    hash::Hash,
    ops::{Deref, DerefMut},
};

use emath::{Align2, Pos2, Rect, Vec2, vec2};
use serde::{Deserialize, Serialize};

use crate::{
    Area, Color, Event, Host, Image, Interaction, Key, Menu, Modifiers, Pixels, Pointer, System,
    elements::{self, Element},
    input::hash,
    request::{self, Answer, Bars, Picked, Request, TextArea, View},
};

/// Height of a menu bar without the line below it.
pub const MENU_HEIGHT: f32 = 18.0;
/// Height of a line of text.
pub const TEXT_HEIGHT: f32 = 16.0;
/// Height of a line in a list.
pub const LINE: f32 = 17.0;

/// The state of a window at the beginning of a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    /// Size of the client area.
    pub size: Vec2,
    /// Whether the window is active and has the keyboard.
    pub active: bool,
    /// Whether the clipboard can be read without the user pressing Ctrl+V.
    pub can_paste: bool,
    /// Seconds since some moment in the past.
    pub time: f64,
    /// The pointer.
    pub pointer: Pointer,
}

/// A window while it is drawn. What is drawn last lies on top.
///
/// Everything that identifies something, like `"ok"` or `("cell", 5)`, must be unique in the
/// window. All positions are relative to the top left corner of the client area.
pub struct Ui<'a> {
    /// The desktop.
    system: System<'a>,
    /// The state of the window.
    frame: Frame,
}

impl<'a> Deref for Ui<'a> {
    type Target = System<'a>;

    fn deref(&self) -> &Self::Target {
        &self.system
    }
}

impl DerefMut for Ui<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.system
    }
}

impl<'a> Ui<'a> {
    /// Only for those who run programs.
    pub fn new(host: &'a mut dyn Host, frame: Frame) -> Self {
        Self {
            system: System::new(host),
            frame,
        }
    }

    /// Only for those who run programs: ends the frame.
    #[must_use]
    pub fn into_system(self) -> System<'a> {
        self.system
    }

    /// Draws into a window with this client area from now on. Returns what [`Ui::leave`] needs.
    pub(crate) fn enter(&mut self, client: Rect, active: bool) -> Frame {
        let local = |position: Pos2| position - client.min.to_vec2();
        let outer = self.frame;

        self.frame = Frame {
            size: client.size(),
            active: active && outer.active,
            pointer: Pointer {
                position: outer.pointer.position.map(local),
                origin: outer.pointer.origin.map(local),
                ..outer.pointer
            },
            ..outer
        };

        outer
    }

    /// Goes back to the surrounding window.
    pub(crate) const fn leave(&mut self, outer: Frame) {
        self.frame = outer;
    }

    /// The whole window without its frame. Its top left corner is at zero.
    #[must_use]
    pub fn client(&self) -> Rect {
        Rect::from_min_size(Pos2::ZERO, self.frame.size)
    }

    /// Whether the window is the active one.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.frame.active
    }

    /// Whether [`Edit::Paste`](crate::Edit::Paste) works. Browsers only hand out the clipboard
    /// for a real Ctrl+V.
    #[must_use]
    pub const fn can_paste(&self) -> bool {
        self.frame.can_paste
    }

    /// Seconds since some moment in the past, to measure how long something takes.
    #[must_use]
    pub const fn now(&self) -> f64 {
        self.frame.time
    }

    /// The pointer, wherever it is. To find out what it does to a part of the window, use
    /// [`Ui::area`].
    #[must_use]
    pub const fn pointer(&self) -> Pointer {
        self.frame.pointer
    }
}

/// Components at fixed places.
impl Ui<'_> {
    /// Shows [`elements`] in `rect` and returns what the user did, in order.
    pub fn show<M>(&mut self, rect: Rect, element: Element<'_, M>) -> Vec<M> {
        elements::show(self, rect, element)
    }

    /// Shows the menu bar at the top. Returns the part of the window below it, and the action of
    /// the entry that was chosen.
    pub fn menu_bar<A: Clone, T: AsRef<str>>(&mut self, menus: &[Menu<A, T>]) -> (Rect, Option<A>) {
        let list = menus
            .iter()
            .map(|menu| request::Menu {
                title: menu.title.as_ref(),
                entries: menu
                    .entries
                    .iter()
                    .map(|entry| request::Entry {
                        label: &entry.label,
                        shortcut: entry.shortcut,
                        enabled: entry.enabled,
                        checked: entry.checked,
                    })
                    .collect(),
            })
            .collect();

        let chosen = match self.request(Request::MenuBar(list)) {
            Answer::Chosen(Some((menu, entry))) => menus
                .get(menu)
                .and_then(|menu| menu.entries.get(entry)?.action.clone()),
            _ => None,
        };

        (self.client().with_min_y(MENU_HEIGHT + 1.0), chosen)
    }

    /// Shows a push button. Its label identifies it.
    pub fn button(&mut self, rect: Rect, label: &str) -> bool {
        self.colored_button(rect, label, Color::BLACK)
    }

    /// Shows a push button with coloured text. Its label identifies it.
    pub fn colored_button(&mut self, rect: Rect, label: &str, color: Color) -> bool {
        self.named_button(label, rect, label, color)
    }

    /// Shows a push button that keeps its identity if its label changes, or others have the same.
    pub fn named_button(&mut self, id: impl Hash, rect: Rect, label: &str, color: Color) -> bool {
        let id = hash(id);

        self.interaction(Request::Button {
            id,
            rect,
            label,
            color,
        })
        .clicked()
    }

    /// Shows a check box and changes `checked` when it is clicked. Its label identifies it.
    pub fn check_box(&mut self, rect: Rect, label: &str, checked: &mut bool) -> bool {
        self.named_check_box(label, rect, label, checked)
    }

    /// Shows a check box that keeps its identity if its label changes, or others have the same.
    pub fn named_check_box(
        &mut self,
        id: impl Hash,
        rect: Rect,
        label: &str,
        checked: &mut bool,
    ) -> bool {
        let request = Request::CheckBox {
            id: hash(id),
            rect,
            label,
            checked: *checked,
        };
        let clicked = self.interaction(request).clicked();
        *checked ^= clicked;

        clicked
    }

    /// Shows a field for one line of text, which has the keyboard while the window is active.
    /// Returns whether the text was changed.
    ///
    /// At first its text is selected, so that typing replaces it. Keys that the program handles
    /// by itself have to be asked for before this.
    pub fn text_field(&mut self, id: impl Hash, rect: Rect, text: &mut String) -> bool {
        let request = Request::TextField {
            id: hash(id),
            rect,
            text,
        };

        match self.request(request) {
            Answer::Text(Some(changed)) => {
                *text = changed;
                true
            }
            _ => false,
        }
    }

    /// Shows a text editor. Returns the new text if it was changed, and the selected characters.
    pub fn text_area(&mut self, area: TextArea<'_>) -> (Option<String>, [usize; 2]) {
        match self.request(Request::TextArea(area)) {
            Answer::TextArea { text, selection } => (text, selection),
            _ => (None, [0, 0]),
        }
    }

    /// The same for a window with other controls. The editor has the keyboard only while the user
    /// works with it, and the tabulator leads away from it.
    pub fn shared_text_area(&mut self, area: TextArea<'_>) -> (Option<String>, [usize; 2]) {
        match self.request(Request::SharedTextArea(area)) {
            Answer::TextArea { text, selection } => (text, selection),
            _ => (None, [0, 0]),
        }
    }

    /// Shows a list of lines, one of which can be highlighted. Returns the clicked one.
    pub fn list_box(
        &mut self,
        id: impl Hash,
        rect: Rect,
        lines: Vec<&str>,
        selected: Option<usize>,
    ) -> Option<Picked> {
        let request = Request::ListBox {
            id: hash(id),
            rect,
            lines,
            selected,
        };

        match self.request(request) {
            Answer::Picked(picked) => picked,
            _ => None,
        }
    }

    /// Where a button of the pointer just went down in `rect`, unless a menu or the like lies above.
    /// Unlike [`Ui::area`], this is known before anything is drawn there.
    pub fn pressed_at(&mut self, rect: Rect) -> Option<Pos2> {
        match self.request(Request::PressedAt(rect)) {
            Answer::Position(position) => position,
            _ => None,
        }
    }

    /// Shows an icon above its label, usually [`ICON_CELL`](crate::windows::ICON_CELL) large. The
    /// label is highlighted if it is `selected`. It can be clicked and dragged.
    pub fn icon(
        &mut self,
        id: impl Hash,
        rect: Rect,
        icon: &Image,
        label: &str,
        selected: bool,
    ) -> Interaction {
        let id = hash(id);
        let answer = self.call_with_image(icon, |image| Request::Icon {
            id,
            rect,
            image,
            label,
            selected,
        });

        match answer {
            Answer::Interaction(interaction) => interaction,
            _ => Interaction::default(),
        }
    }

    /// Shows scroll bars for contents of the given size, which the program draws afterwards from
    /// [`View::origin`] on, clipped to [`View::visible`].
    pub fn scroll(&mut self, id: impl Hash, rect: Rect, content: Vec2, bars: [Bars; 2]) -> View {
        let request = Request::Scroll {
            id: hash(id),
            rect,
            content,
            bars,
        };

        match self.request(request) {
            Answer::View(view) => view,
            _ => View {
                visible: rect,
                origin: rect.min,
            },
        }
    }
}

/// Pointer and keyboard.
impl Ui<'_> {
    /// A request that is answered by an interaction.
    fn interaction(&mut self, request: Request<'_>) -> Interaction {
        match self.request(request) {
            Answer::Interaction(interaction) => interaction,
            _ => Interaction::default(),
        }
    }

    /// Lets a part of the window react to the pointer, and gives it a name for screen readers.
    /// Draws nothing.
    pub fn area(&mut self, area: Area<'_>) -> Interaction {
        self.interaction(Request::Area(area))
    }

    /// Takes a key from the input if it was pressed, so that no component sees it. Does nothing
    /// while the window is not active, or a menu is open.
    pub fn pressed(&mut self, modifiers: Modifiers, key: Key) -> bool {
        matches!(
            self.request(Request::Pressed(modifiers, key)),
            Answer::Flag(true)
        )
    }

    /// Whether a key is down at the moment, whatever is held together with it. This is for moving as
    /// long as the user wants, see [`Ui::pressed`] for everything else. Never while the window is not
    /// active, or a menu is open.
    pub fn held(&mut self, key: Key) -> bool {
        matches!(self.request(Request::Held(key)), Answer::Flag(true))
    }

    /// Everything that came from the keyboard since the last frame. Empty while the window is
    /// not active, or a menu is open.
    pub fn events(&mut self) -> Vec<Event> {
        match self.request(Request::Events) {
            Answer::Events(events) => events,
            _ => Vec::new(),
        }
    }

    /// Moves a selection among `count` lines with the arrow keys. Returns the new line, if any.
    pub fn step_selection(&mut self, selected: Option<usize>, count: usize) -> Option<usize> {
        let down = self.pressed(Modifiers::NONE, Key::ArrowDown);
        let up = self.pressed(Modifiers::NONE, Key::ArrowUp);

        step(selected, count, [up, down])
    }
}

/// The line to select among `count` ones after the keys up and down, if one was pressed.
#[must_use]
pub fn step(selected: Option<usize>, count: usize, [up, down]: [bool; 2]) -> Option<usize> {
    if count == 0 || !(down || up) {
        return None;
    }

    Some(match selected {
        Some(index) if down => (index + 1).min(count - 1),
        Some(index) => index.saturating_sub(1),
        None => 0,
    })
}

/// The canvas.
impl Ui<'_> {
    /// Fills a rectangle.
    pub fn fill(&mut self, rect: Rect, color: Color) {
        self.request(Request::Fill(rect, color));
    }

    /// Draws a line of one pixel from `from` to the right.
    pub fn hline(&mut self, from: Pos2, length: f32, color: Color) {
        self.fill(Rect::from_min_size(from, vec2(length, 1.0)), color);
    }

    /// Draws a line of one pixel from `from` downwards.
    pub fn vline(&mut self, from: Pos2, length: f32, color: Color) {
        self.fill(Rect::from_min_size(from, vec2(1.0, length)), color);
    }

    /// Draws a smooth line in any direction.
    pub fn line(&mut self, ends: [Pos2; 2], width: f32, color: Color) {
        self.request(Request::Line { ends, width, color });
    }

    /// Fills a convex polygon.
    pub fn polygon(&mut self, corners: &[Pos2], color: Color) {
        self.request(Request::Polygon(Cow::Borrowed(corners), color));
    }

    /// Draws a circle with a line of the given width.
    pub fn circle(&mut self, center: Pos2, radius: f32, width: f32, color: Color) {
        self.request(Request::Circle {
            center,
            radius,
            width,
            color,
        });
    }

    /// Draws the outline of a rectangle, one pixel wide and just inside of it.
    pub fn outline(&mut self, rect: Rect, color: Color) {
        self.request(Request::Outline(rect, color));
    }

    /// Draws the face of a button. A raised one casts a shadow `depth` pixels wide.
    pub fn bevel(&mut self, rect: Rect, depth: u8, pressed: bool) {
        self.request(Request::Bevel {
            rect,
            depth,
            pressed,
        });
    }

    /// Draws a white field with a black outline, such as the one of a text field.
    pub fn field(&mut self, rect: Rect) {
        self.fill(rect, Color::WHITE);
        self.outline(rect, Color::BLACK);
    }

    /// Draws a text. `align` tells which of its points is at `position`.
    pub fn text(&mut self, position: Pos2, align: Align2, text: &str, color: Color) {
        self.scaled_text(position, align, 1.0, text, color);
    }

    /// Draws a text in a whole multiple of the usual size.
    pub fn scaled_text(
        &mut self,
        position: Pos2,
        align: Align2,
        scale: f32,
        text: &str,
        color: Color,
    ) {
        self.request(Request::Text {
            position,
            align,
            scale,
            text,
            color,
        });
    }

    /// Width of a text in pixels. Its height is [`TEXT_HEIGHT`].
    pub fn text_width(&mut self, text: &str) -> f32 {
        match self.request(Request::MeasureText(text)) {
            Answer::Width(width) => width,
            _ => 0.0,
        }
    }

    /// Draws an image with its top left corner at `corner`.
    pub fn image(&mut self, image: &Image, corner: Pos2) {
        self.images(image.key(), &[corner], || image.pixels());
    }

    /// Draws an image with its centre at `center`.
    pub fn centered_image(&mut self, image: &Image, center: Pos2) {
        // The tiny offset decides for the upper left one of two equally good places.
        let corner = center - image.size() / 2.0 - vec2(0.01, 0.01);
        self.image(image, corner.round());
    }

    /// Draws an image that is made at run time, at several places at once. `pixels` is only
    /// called if no image was drawn under this name before.
    pub fn images(&mut self, name: impl Hash, corners: &[Pos2], pixels: impl FnOnce() -> Pixels) {
        let key = hash(name);
        let corners = Cow::Borrowed(corners);

        self.call_defining(key, pixels, || Request::Image {
            key,
            corners: corners.clone(),
        });
    }

    /// Sends a request that shows an image, whose key `request` gets.
    pub(crate) fn call_with_image<'r>(
        &mut self,
        image: &Image,
        request: impl Fn(u64) -> Request<'r>,
    ) -> Answer {
        let key = hash(image.key());

        self.call_defining(key, || image.pixels(), || request(key))
    }

    /// Sends a request. If the host does not know the image in it, defines that and tries again.
    fn call_defining<'r>(
        &mut self,
        key: u64,
        pixels: impl FnOnce() -> Pixels,
        request: impl Fn() -> Request<'r>,
    ) -> Answer {
        let answer = self.request(request());

        if matches!(answer, Answer::Flag(false)) {
            self.define_image(key, &pixels());
            return self.request(request());
        }

        answer
    }

    /// Replaces an image of [`Ui::images`] after its pixels have changed.
    pub fn replace_image(&mut self, name: impl Hash, pixels: &Pixels) {
        self.define_image(hash(name), pixels);
    }

    /// Hands an image to the host.
    fn define_image(&mut self, key: u64, pixels: &Pixels) {
        self.request(Request::DefineImage {
            key,
            width: pixels.width,
            pixels: &pixels.indices,
        });
    }

    /// Restricts what is drawn from now on, and where it reacts to the pointer, to a rectangle.
    /// `None` takes that back.
    pub fn clip(&mut self, rect: Option<Rect>) {
        self.request(Request::Clip(rect));
    }
}
