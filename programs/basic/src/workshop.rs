//! The windows in which a program is edited.

use retroui_app::{
    Border, Edit, Layout, Pos2, Rect, Ui, Vec2, WindowId, pos2, vec2,
    windows::{self, Child, Window, Windows},
};

use retroui_basic::Place;

use crate::{
    ICON,
    code::Code,
    designer::{Designer, size},
    editor::{Editor, Wish, without},
    menus,
    properties::Properties,
    tools,
};

/// Width of the windows at the left side.
const LEFT: f32 = 132.0;
/// Width of the property list.
const RIGHT: f32 = 190.0;

/// What is in a window.
enum Pane {
    /// The kinds of controls.
    Toolbox,
    /// The forms and modules.
    Units,
    /// The properties of the selected object.
    Properties(Properties),
    /// The menus of the selected form.
    Menus,
    /// A form.
    Design(Designer),
    /// Code.
    Code(Code),
}

/// All windows.
pub struct Workshop {
    /// The windows.
    windows: Windows<Pane>,
    /// Whether they belong to the current project.
    is_arranged: bool,
}

impl Default for Workshop {
    fn default() -> Self {
        Self {
            windows: windows::windows(),
            is_arranged: false,
        }
    }
}

impl Workshop {
    /// Draws all windows, and opens those that are asked for.
    pub fn show(&mut self, editor: &mut Editor, area: Rect, ui: &mut Ui) {
        if std::mem::take(&mut editor.is_replaced) || !self.is_arranged {
            self.arrange(editor, area.size());
        }
        self.name_windows(editor);

        let closing = ui.windows(area, &mut self.windows, |ui, pane| match pane {
            Pane::Toolbox => tools::show_toolbox(editor, ui),
            Pane::Units => tools::show_units(editor, ui),
            Pane::Properties(properties) => properties.show(editor, ui),
            Pane::Menus => menus::show(editor, ui),
            Pane::Design(designer) => designer.show(editor, ui),
            Pane::Code(code) => code.show(editor, ui),
        });

        for id in closing {
            self.close(id);
        }
        self.resize_forms();
        if let Some(wish) = editor.wish.take() {
            self.open(wish, editor);
            ui.repaint_after(0.0);
        }
    }

    /// Opens the windows of a new project.
    fn arrange(&mut self, editor: &mut Editor, area: Vec2) {
        self.is_arranged = true;
        self.windows = windows::windows();
        self.windows.set_area(area);

        let tools = vec2(LEFT, tools::list_height(tools::tool_count()));
        let toolbox = self.add(
            "Toolbox",
            Pane::Toolbox,
            Layout::fixed(Border::Fixed, tools),
        );
        self.windows.move_to(toolbox, Pos2::ZERO);
        let units = Layout::fixed(Border::Fixed, vec2(LEFT, 140.0));
        let units = self.add("Project", Pane::Units, units);
        self.windows.move_to(units, pos2(0.0, tools.y + 22.0));

        let list = Layout {
            border: Border::Sizable,
            client: vec2(RIGHT, 300.0),
            min_client: vec2(120.0, 100.0),
        };
        let list = self.add("Properties", Pane::Properties(Properties::default()), list);
        let left = (area.x - RIGHT - 10.0).max(0.0);
        self.windows.move_to(list, pos2(left, 0.0));

        let wish = editor.main_window();
        let main = self.open(wish, editor);
        self.windows.move_to(main, pos2(LEFT + 12.0, 0.0));
    }

    /// Opens any window.
    fn add(&mut self, title: &str, content: Pane, layout: Layout) -> WindowId {
        let child = Child {
            title: title.into(),
            icon: ICON,
            content,
        };

        self.windows.open(child, layout, None)
    }

    /// The window that passes a test.
    fn find(&self, is_wanted: impl Fn(&Pane) -> bool) -> Option<WindowId> {
        let windows = self.windows.by_age().into_iter();
        let mut wanted = windows.filter(|window| is_wanted(&window.content.content));

        wanted.next().map(Window::id)
    }

    /// Opens the window of a form or module, or brings it to the front.
    fn open(&mut self, wish: Wish, editor: &Editor) -> WindowId {
        match wish {
            Wish::Design(unit) => {
                let is_wanted =
                    |pane: &Pane| matches!(pane, Pane::Design(other) if other.unit == unit);
                let id = self.find(is_wanted).unwrap_or_else(|| {
                    let size = size(&editor.project.units[unit].items);
                    let layout = Layout {
                        border: Border::Sizable,
                        client: size,
                        min_client: vec2(60.0, 30.0).min(size),
                    };
                    self.add("", Pane::Design(Designer::new(unit, size)), layout)
                });
                self.windows.switch_to(id);

                id
            }
            Wish::Menus => {
                let id = self.find(|pane| matches!(pane, Pane::Menus));
                let id = id.unwrap_or_else(|| {
                    let layout = Layout {
                        border: Border::Sizable,
                        client: vec2(300.0, 200.0),
                        min_client: vec2(240.0, 80.0),
                    };
                    self.add("Menu Design", Pane::Menus, layout)
                });
                self.windows.switch_to(id);

                id
            }
            Wish::Code(unit, select) => {
                let is_wanted =
                    |pane: &Pane| matches!(pane, Pane::Code(other) if other.unit == unit);
                let id = self.find(is_wanted).unwrap_or_else(|| {
                    let layout = Layout {
                        border: Border::Sizable,
                        client: vec2(400.0, 260.0),
                        min_client: vec2(120.0, 60.0),
                    };
                    self.add("", Pane::Code(Code::new(unit)), layout)
                });
                self.windows.switch_to(id);
                if let Some(code) = self.code(id) {
                    code.select = select.or(code.select);
                }

                id
            }
        }
    }

    /// The code in a window.
    fn code(&mut self, id: WindowId) -> Option<&mut Code> {
        match &mut self.windows.get_mut(id)?.content.content {
            Pane::Code(code) => Some(code),
            _ => None,
        }
    }

    /// The code in the active window.
    fn active_code(&mut self) -> Option<&mut Code> {
        let id = self.windows.active()?.id();

        self.code(id)
    }

    /// The line with the cursor, if the active window has code.
    pub fn place(&mut self, editor: &Editor) -> Option<Place> {
        self.active_code().map(|code| code.place(editor))
    }

    /// Lets the active editor do something. Returns whether there is one.
    pub fn edit(&mut self, edit: Edit) -> bool {
        let code = self.active_code();
        let is_open = code.is_some();
        if let Some(code) = code {
            code.edit = Some(edit);
        }

        is_open
    }

    /// Closes the windows of a form or module that was removed.
    pub fn remove_unit(&mut self, removed: usize) {
        let ids: Vec<_> = self.windows.by_age().iter().map(|w| w.id()).collect();

        for id in ids {
            let Some(window) = self.windows.get_mut(id) else {
                continue;
            };
            let unit = match &mut window.content.content {
                Pane::Design(designer) => &mut designer.unit,
                Pane::Code(code) => &mut code.unit,
                _ => continue,
            };
            match without(*unit, removed) {
                Some(index) => *unit = index,
                None => self.windows.remove(id),
            }
        }
    }

    /// Reacts to the button that closes a window. The tools only become icons.
    fn close(&mut self, id: WindowId) {
        match self.windows.get(id).map(|window| &window.content.content) {
            Some(Pane::Menus | Pane::Design(_) | Pane::Code(_)) => self.windows.remove(id),
            _ => self.windows.minimize(id),
        }
    }

    /// Gives windows the size of their form, if that was changed in the list of properties.
    fn resize_forms(&mut self) {
        let ids: Vec<_> = self.windows.by_age().iter().map(|w| w.id()).collect();

        for id in ids {
            let resized = match self.windows.get_mut(id).map(|w| &mut w.content.content) {
                Some(Pane::Design(designer)) => designer.resized.take(),
                _ => None,
            };
            if let Some(size) = resized {
                self.windows.resize(id, size);
            }
        }
    }

    /// Keeps the titles up to date.
    fn name_windows(&mut self, editor: &Editor) {
        let ids: Vec<_> = self.windows.by_age().iter().map(|w| w.id()).collect();

        for id in ids {
            let Some(window) = self.windows.get_mut(id) else {
                continue;
            };
            let Child { title, content, .. } = &mut window.content;
            match content {
                Pane::Design(designer) => {
                    title.clone_from(&editor.project.units[designer.unit].name);
                }
                Pane::Code(code) => {
                    let place = code.place(editor);
                    let mark = if editor.breakpoints.contains(&place) {
                        " (Breakpoint)"
                    } else {
                        ""
                    };
                    let name = &editor.project.units[code.unit].name;
                    *title = format!("{name}.Code - Line {}{mark}", place.line);
                }
                _ => {}
            }
        }
    }

    /// The titles of all windows, for a menu.
    pub fn titles(&self) -> Vec<(WindowId, String)> {
        let windows = self.windows.by_age().into_iter();

        windows
            .map(|window| (window.id(), window.content.title.clone()))
            .collect()
    }

    /// Brings a window to the front.
    pub fn switch_to(&mut self, id: WindowId) {
        self.windows.switch_to(id);
    }
}
