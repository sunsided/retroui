//! Windows inside of a window, such as the groups of Program Manager.
//!
//! The program keeps them in a [`Windows`], opens them with [`Manager::open`] and draws all of them
//! with [`Ui::windows`]. Frames, title bars, icons and everything the user does to them are taken
//! care of. [`Manager`] has more to arrange them, like [`Manager::tile`].
//!
//! ```
//! use retroui_app::{Image, Layout, Border, Ui, vec2, windows::{self, Child, Windows}};
//!
//! /// Opens a document.
//! fn open(windows: &mut Windows<String>) {
//!     let child = Child {
//!         title: "Document".into(),
//!         icon: Image::new("04\n40"),
//!         content: "Hello".to_owned(),
//!     };
//!     windows.open(child, Layout::fixed(Border::Sizable, vec2(200.0, 100.0)), None);
//! }
//!
//! /// Shows all documents, and closes those the user wants to close.
//! fn show(ui: &mut Ui, windows: &mut Windows<String>) {
//!     let closing = ui.windows(ui.client(), windows, |ui, text| {
//!         ui.show::<()>(ui.client(), retroui_app::elements::label(text.as_str()));
//!     });
//!
//!     for id in closing {
//!         windows.remove(id);
//!     }
//! }
//!
//! open(&mut windows::windows());
//! ```

use emath::{Rect, Vec2, vec2};
pub use retroui_wm::{Manager, Window};
use retroui_wm::{Metrics, Visible, WindowId};

use crate::{
    Image, Ui,
    request::{self, Answer, Operation, Request},
};

/// The space that an icon takes with its label.
pub const ICON_CELL: Vec2 = vec2(76.0, 72.0);

/// The sizes of window frames in Windows 3.11.
pub const METRICS: Metrics = Metrics {
    caption: 18.0,
    caption_line: 1.0,
    sizable_border: 4.0,
    fixed_border: 1.0,
    dialog_border: 5.0,
    icon: ICON_CELL,
    magnet: 8.0,
};

/// A window inside of a window.
#[derive(Clone, Debug)]
pub struct Child<T> {
    /// Text of the title bar and of the minimized icon.
    pub title: String,
    /// Icon shown while minimized, 32×32 pixels large.
    pub icon: Image,
    /// Whatever the program needs to draw it.
    pub content: T,
}

/// The windows inside of a window.
pub type Windows<T> = Manager<Child<T>>;

/// An area without windows.
#[must_use]
pub const fn windows<T>() -> Windows<T> {
    Manager::new(METRICS)
}

impl Operation {
    /// Does to a window what the user wants. [`Operation::Close`] and [`Operation::TaskList`] are
    /// left to the program.
    pub fn apply<T>(self, windows: &mut Manager<T>, id: WindowId) {
        match self {
            Self::Restore => windows.restore(id),
            Self::Minimize => windows.minimize(id),
            Self::ToggleMaximized => {
                windows.switch_to(id);
                windows.toggle_maximized(id);
            }
            Self::Drag(grip, delta) => windows.drag(id, grip, delta),
            Self::Drop => windows.drop_dragged(),
            Self::Close | Self::TaskList => {}
        }
    }
}

impl Ui<'_> {
    /// Shows windows in a part of this one, and lets `content` draw each of them. It gets a [`Ui`]
    /// whose corner is that of the inner window.
    ///
    /// Afterwards nothing is clipped any more, see [`Ui::clip`].
    ///
    /// Returns the windows that the user wants to close. The program can remove or minimize them,
    /// or do nothing.
    pub fn windows<T>(
        &mut self,
        area: Rect,
        windows: &mut Windows<T>,
        mut content: impl FnMut(&mut Ui<'_>, &mut T),
    ) -> Vec<WindowId> {
        let offset = area.min.to_vec2();
        windows.set_area(area.size());
        self.clip(Some(area));
        self.raise_pressed(area, windows);

        let mut operations = Vec::new();
        for (window, cell) in windows.minimized() {
            let done = self.minimized_window(window, cell.translate(offset));
            operations.extend(done.into_iter().map(|operation| (window.id(), operation)));
        }

        for visible in windows.visible() {
            let hovered = self.pointer().position;
            let pressed = self.pointer().origin;
            let edges =
                [hovered, pressed].map(|position| windows.edge_at(visible.id, position? - offset));

            if let Some(window) = windows.get_mut(visible.id) {
                let done = self.window(window, visible.translate(offset), edges, &mut content);
                operations.extend(done.into_iter().map(|operation| (visible.id, operation)));
            }
        }

        if !operations.is_empty() {
            self.repaint_after(0.0);
        }

        let mut closing = Vec::new();
        for (id, operation) in operations {
            operation.apply(windows, id);

            if operation == Operation::Close {
                closing.push(id);
            }
        }

        for outline in windows.outlines() {
            self.call(Request::DragOutline(outline.translate(offset)));
        }

        self.clip(None);

        closing
    }

    /// Activates the window under the pointer when a button goes down.
    fn raise_pressed<T>(&mut self, area: Rect, windows: &mut Windows<T>) {
        if let Answer::Position(Some(position)) = self.call(Request::PressedAt(area))
            && let Some(id) = windows.window_at(position - area.min.to_vec2())
        {
            windows.raise(id);
        }
    }

    /// Shows the icon of a minimized window. Returns what the user did to it.
    fn minimized_window<T>(&mut self, window: &Window<Child<T>>, rect: Rect) -> Vec<Operation> {
        let Child { title, icon, .. } = &window.content;
        let answer = self.call_with_image(icon, |image| Request::MinimizedWindow {
            id: window.id().number(),
            rect,
            image,
            title,
            border: window.border(),
        });

        match answer {
            Answer::Operations(operations) => operations,
            _ => Vec::new(),
        }
    }

    /// Shows a window with its contents. Returns what the user did to its frame.
    fn window<T>(
        &mut self,
        window: &mut Window<Child<T>>,
        visible: Visible,
        [hovered, pressed]: [Option<retroui_wm::Edge>; 2],
        content: &mut impl FnMut(&mut Ui<'_>, &mut T),
    ) -> Vec<Operation> {
        let request = Request::Window(request::Window {
            hovered,
            pressed,
            ..request::Window::new(window, &window.content.title, &visible)
        });
        let Answer::Operations(operations) = self.call(request) else {
            return Vec::new();
        };

        let outer = self.enter(visible.client, visible.active);
        content(self, &mut window.content.content);
        self.leave(outer);
        self.call(Request::EndWindow);

        operations
    }
}

impl<'a> request::Window<'a> {
    /// Describes a window that the pointer does not touch.
    #[must_use]
    pub fn new<T>(window: &Window<T>, title: &'a str, visible: &Visible) -> Self {
        Self {
            id: visible.id.number(),
            title,
            border: window.border(),
            maximized: window.show() == retroui_wm::Show::Maximized,
            rect: visible.rect,
            caption: visible.caption,
            client: visible.client,
            active: visible.active,
            blocked: visible.blocked,
            hovered: None,
            pressed: None,
        }
    }
}
