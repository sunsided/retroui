//! The program that is edited, with everything that the windows have in common.

use std::collections::BTreeSet;

use retroui_app::document::Content;
use retroui_basic::{
    Item, Object, Place, Project, Value,
    object::{Class, Event, Property},
    project::{MAX_ITEMS, Unit, is_name, is_unique},
};

/// The examples, with their entries in the menu. The calculator shows how to use buttons, menus and
/// dialogs, and the budget how the parts of a larger program work together.
pub const EXAMPLES: [(&str, &str); 2] = [
    (
        "Example: Ca&lculator",
        include_str!("../assets/calculator.bas"),
    ),
    (
        "Example: Household &Budget",
        include_str!("../assets/budget.bas"),
    ),
];

/// The form or module, and the object on it, that all windows are about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// Index of the form or module.
    pub unit: usize,
    /// Index of the object: 0 for the form itself. Always 0 for modules.
    pub item: usize,
}

/// What a window wants to happen to others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wish {
    /// Show a form as it is designed.
    Design(usize),
    /// Show the code of a form or module, and select these characters.
    Code(usize, Option<[usize; 2]>),
    /// Show the menu editor.
    Menus,
}

/// The program that is edited.
pub struct Editor {
    /// Its forms and modules. There is always one.
    pub project: Project,
    /// What is selected.
    pub selection: Selection,
    /// The kind of control that is drawn next.
    pub tool: Option<Class>,
    /// The lines where the program pauses.
    pub breakpoints: BTreeSet<Place>,
    /// What a window wants.
    pub wish: Option<Wish>,
    /// The file as it was last saved.
    saved: String,
    /// Set when there is another project, so that the windows have to start over.
    pub is_replaced: bool,
    /// The file of the example that the next new project is, or `None` for an empty one.
    pub example: Option<&'static str>,
}

impl Default for Editor {
    fn default() -> Self {
        let project = Project {
            units: vec![Unit::form("Form1")],
        };

        Self {
            saved: project.to_text(),
            project,
            selection: Selection::default(),
            tool: None,
            breakpoints: BTreeSet::new(),
            wish: None,
            is_replaced: true,
            example: None,
        }
    }
}

impl Content for Editor {
    const EXTENSION: &'static str = "bas";
    const PROGRAM: &'static str = crate::NAME;

    fn encode(&self) -> String {
        self.project.to_text()
    }

    fn decode(&mut self, file: &str) -> Result<(), String> {
        let mut project = Project::parse(file).map_err(|problem| problem.to_string())?;
        if project.units.is_empty() {
            return Err("It contains no program.".into());
        }

        // From now on every window counts its own lines.
        for unit in &mut project.units {
            unit.line = 1;
        }
        *self = Self {
            project,
            ..Self::default()
        };

        Ok(())
    }

    fn clear(&mut self) {
        let example = self.example;
        *self = Self::default();

        if let Some(file) = example {
            self.decode(file).expect("the example is valid");
        }
    }

    fn is_changed(&self) -> bool {
        self.project.to_text() != self.saved
    }

    fn mark_saved(&mut self) {
        self.saved = self.project.to_text();
    }
}

impl Editor {
    /// The selected form or module.
    pub fn unit(&self) -> &Unit {
        &self.project.units[self.selection.unit]
    }

    /// The selected object, unless a module is selected.
    pub fn item(&self) -> Option<&Item> {
        self.unit().items.get(self.selection.item)
    }

    /// The same, to change it.
    pub fn item_mut(&mut self) -> Option<&mut Item> {
        let Selection { unit, item } = self.selection;

        self.project.units[unit].items.get_mut(item)
    }

    /// Selects an object.
    pub const fn select(&mut self, unit: usize, item: usize) {
        self.selection = Selection { unit, item };
    }

    /// The first name with this beginning and a number that nothing else has.
    fn free_name(&self, prefix: &str) -> String {
        let mut names = (1..).map(|number| format!("{prefix}{number}"));

        names
            .find(|name| self.is_free(name, None))
            .expect("there are more numbers than names")
    }

    /// Whether nothing has this name, apart from the object that is `renamed`. Forms and modules share
    /// their names, and controls those of their form.
    fn is_free(&self, name: &str, renamed: Option<Selection>) -> bool {
        let is_same = |other: &str| other.to_lowercase() == name.to_lowercase();
        let is_renamed = |unit, item| renamed == Some(Selection { unit, item });

        let mut units = self.project.units.iter().enumerate();
        let is_unit = units.any(|(index, unit)| is_same(&unit.name) && !is_renamed(index, 0));
        let mut items = self.unit().items.iter().enumerate().skip(1);
        let is_item = items
            .any(|(index, item)| is_same(&item.name) && !is_renamed(self.selection.unit, index));

        !is_unit && !is_item
    }

    /// Gives the selected object another name, if that is possible. Code that mentions the old one
    /// stays as it is.
    pub fn rename(&mut self, name: &str) -> bool {
        if !is_name(name) || !self.is_free(name, Some(self.selection)) {
            return false;
        }

        let Selection { unit, item } = self.selection;
        let unit = &mut self.project.units[unit];
        if item == 0 {
            name.clone_into(&mut unit.name);
        }
        if let Some(item) = unit.items.get_mut(item) {
            name.clone_into(&mut item.name);
        }

        true
    }

    /// Puts the selected control into an array with those that have this name. Returns whether there is
    /// another one, and all of them are of the same kind.
    pub fn join_array(&mut self, name: &str) -> bool {
        let Selection { unit, item } = self.selection;
        let items = &mut self.project.units[unit].items;
        let Some(class) = items.get(item).map(|item| item.object.class) else {
            return false;
        };
        let is_same = |item: &Item| item.name.to_lowercase() == name.to_lowercase();
        let others: Vec<_> = (0..items.len())
            .filter(|index| *index != item && is_same(&items[*index]))
            .collect();
        let is_possible = others
            .iter()
            .all(|index| items[*index].object.class == class);
        if item == 0 || others.is_empty() || !is_possible {
            return false;
        }

        let number = |items: &[Item], index: usize| {
            let number = items[index].object.get(Property::Index).to_long();
            number.unwrap_or(-1)
        };
        let set = |items: &mut [Item], index: usize, number: i32| {
            let value = Value::Long(number);
            items[index].object.set(Property::Index, value).is_ok()
        };
        for index in &others {
            if number(items, *index) < 0 {
                set(items, *index, 0);
            }
        }
        let last = others.iter().map(|index| number(items, *index)).max();
        if !set(items, item, last.unwrap_or(0) + 1) {
            return false;
        }
        let name = items[others[0]].name.clone();
        items[item].name = name;

        true
    }

    /// Changes a property of the selected object, if it can have this value.
    pub fn set(&mut self, property: Property, value: Value) {
        let Selection { unit, item } = self.selection;
        let items = &mut self.project.units[unit].items;
        let Some(selected) = items.get_mut(item) else {
            return;
        };

        let before = selected.object.clone();
        // A number that is too large only is in the field.
        let _ = selected.object.set(property, value);
        // A file with the same control twice cannot be opened again.
        if property == Property::Index && !is_unique(items, item) {
            items[item].object = before;
        }
    }

    /// Puts a new control on the selected form, and selects it. `parent` is the object that contains it, or
    /// 0 for the form. Returns whether there was room.
    pub fn add_control(&mut self, class: Class, [left, top]: [f32; 2], parent: usize) -> bool {
        let count = self.unit().items.len();
        if count == 0 || count >= MAX_ITEMS {
            return false;
        }

        let name = self.free_name(prefix(class));
        let mut object = Object::new(class);
        object.parent = u32::try_from(parent).unwrap_or(0);
        for (property, value) in [
            (Property::Caption, Value::Text(name.as_str().into())),
            (Property::Left, Value::Single(left)),
            (Property::Top, Value::Single(top)),
        ] {
            if class.properties().contains(&property) {
                // Places far away from the form stay where they were.
                let _ = object.set(property, value);
            }
        }

        let unit = self.selection.unit;
        self.project.units[unit].items.push(Item { name, object });
        self.select(unit, count);

        true
    }

    /// Removes the selected control with all that it contains. Forms stay.
    pub fn remove_control(&mut self) {
        let Selection { unit, item } = self.selection;
        if item > 0 {
            remove(&mut self.project.units[unit].items, item);
            self.select(unit, 0);
        }
    }

    /// Moves the selected control behind the next one that has the same container, or in front of the
    /// previous one.
    pub fn move_control(&mut self, is_down: bool) {
        let Selection { unit, item } = self.selection;
        let items = &mut self.project.units[unit].items;
        let Some(Object { class, parent, .. }) = items.get(item).map(|item| &item.object) else {
            return;
        };

        let is_sibling = |index: &usize| {
            let other = &items[*index].object;
            other.class == *class && other.parent == *parent
        };
        let other = if is_down {
            (item + 1..items.len()).find(is_sibling)
        } else {
            (1..item).rev().find(is_sibling)
        };
        if let Some(other) = other.filter(|_| item > 0) {
            let item = swap(items, item, other);
            self.select(unit, item);
        }
    }

    /// Adds a form or module, and selects it.
    pub fn add_unit(&mut self, is_form: bool) {
        self.selection.item = 0;
        let unit = if is_form {
            Unit::form(&self.free_name("Form"))
        } else {
            Unit::module(&self.free_name("Module"))
        };

        self.project.units.push(unit);
        self.select(self.project.units.len() - 1, 0);
        self.wish = Some(self.main_window());
    }

    /// The window in which to begin with the selected form or module.
    pub fn main_window(&self) -> Wish {
        if self.unit().items.is_empty() {
            Wish::Code(self.selection.unit, None)
        } else {
            Wish::Design(self.selection.unit)
        }
    }

    /// Removes the selected form or module. Returns its index, unless it is the last one.
    pub fn remove_unit(&mut self) -> Option<usize> {
        if self.project.units.len() < 2 {
            return None;
        }

        let removed = self.selection.unit;
        self.project.units.remove(removed);
        self.select(removed.saturating_sub(1), 0);
        let breakpoints = std::mem::take(&mut self.breakpoints).into_iter();
        self.breakpoints = breakpoints
            .filter_map(|Place { unit, line }| {
                let unit = without(unit as usize, removed)?;
                let unit = u32::try_from(unit).ok()?;

                Some(Place { unit, line })
            })
            .collect();

        Some(removed)
    }

    /// Adds or removes a breakpoint.
    pub fn toggle_breakpoint(&mut self, place: Place) {
        if !self.breakpoints.remove(&place) {
            self.breakpoints.insert(place);
        }
    }

    /// Changes the code of a form or module. Breakpoints stay at their statements.
    pub fn set_code(&mut self, unit: usize, code: String) {
        let old = std::mem::replace(&mut self.project.units[unit].code, code);
        let new = &self.project.units[unit].code;
        let breakpoints = std::mem::take(&mut self.breakpoints).into_iter();

        self.breakpoints = breakpoints
            .filter_map(|place| {
                if place.unit as usize == unit {
                    let line = moved(&old, new, place.line)?;
                    Some(Place { line, ..place })
                } else {
                    Some(place)
                }
            })
            .collect();
    }

    /// Shows the procedure for an event of the selected object, which is added if there is none.
    pub fn open_handler(&mut self, event: Event) {
        let name = self.handler(event);
        let parameters = self.parameters(event);
        let unit = self.selection.unit;
        let code = &mut self.project.units[unit].code;

        let line = find_procedure(code, &name).unwrap_or_else(|| {
            if !code.is_empty() && !code.ends_with('\n') {
                code.push('\n');
            }
            let line = code.lines().count();
            code.extend(["\nSub ", &name, " (", &parameters, ")\n\nEnd Sub\n"]);
            line + 1
        });
        let inside = line_range(code, line + 1);
        self.wish = Some(Wish::Code(unit, Some([inside[0]; 2])));
    }

    /// The parameters that such a procedure has.
    fn parameters(&self, event: Event) -> String {
        let is_element = self
            .item()
            .is_some_and(|item| item.object.get(Property::Index) != Value::Integer(-1));
        let number = is_element
            .then_some("Index")
            .filter(|_| self.selection.item > 0);
        let names = number.into_iter().chain(event.parameters().iter().copied());
        let names: Vec<_> = names.map(|name| format!("{name} As Integer")).collect();

        names.join(", ")
    }

    /// Whether the selected object has a procedure for an event.
    pub fn has_handler(&self, event: Event) -> bool {
        find_procedure(&self.unit().code, &self.handler(event)).is_some()
    }

    /// The name of the procedure for an event of the selected object.
    fn handler(&self, event: Event) -> String {
        // However a form is called, its events are those of "Form".
        let object = match self.item() {
            Some(item) if self.selection.item > 0 => &item.name,
            _ => "Form",
        };

        format!("{object}_{}", event.name())
    }
}

/// The index of something after another one was `removed` from the same list, unless it was that.
pub const fn without(index: usize, removed: usize) -> Option<usize> {
    if index == removed {
        None
    } else if index > removed {
        Some(index - 1)
    } else {
        Some(index)
    }
}

/// Removes an object with all that it contains.
fn remove(items: &mut Vec<Item>, removed: usize) {
    // The new numbers of those that stay.
    let mut numbers: Vec<Option<u32>> = Vec::new();
    let mut count = 0;

    let all = std::mem::take(items).into_iter().enumerate();
    for (index, mut item) in all {
        let parent = match index {
            0 => Some(0),
            _ => numbers[item.object.parent as usize],
        };
        let Some(parent) = parent.filter(|_| index != removed) else {
            numbers.push(None);
            continue;
        };

        numbers.push(Some(count));
        count += 1;
        item.object.parent = parent;
        items.push(item);
    }
}

/// Exchanges two objects with the same container. All others are sorted so that containers stay in front of
/// what they contain. Returns the new index of the first one.
fn swap(items: &mut Vec<Item>, first: usize, second: usize) -> usize {
    let mut wanted: Vec<_> = (1..items.len()).collect();
    wanted.swap(first - 1, second - 1);
    // The old indices in their new order.
    let mut order = vec![0];
    let mut at = 0;
    while let Some(parent) = order.get(at).copied() {
        let parent_of = |index: usize| items[index].object.parent as usize;
        let inside = wanted.iter().filter(|index| parent_of(**index) == parent);
        order.extend(inside.copied());
        at += 1;
    }

    let place = |old: usize| order.iter().position(|index| *index == old).unwrap_or(0);
    let sorted = order.iter().map(|index| {
        let mut item = items[*index].clone();
        let parent = place(item.object.parent as usize);
        item.object.parent = u32::try_from(parent).unwrap_or(0);
        item
    });
    *items = sorted.collect();

    place(first)
}

/// The number of a line after a single change of the code, unless it is gone.
fn moved(old: &str, new: &str, line: u32) -> Option<u32> {
    let same = old.bytes().zip(new.bytes()).take_while(|(a, b)| a == b);
    let same = same.count();
    let breaks = |text: &[u8]| {
        let parts = text.split(|byte| *byte == b'\n').count();
        u32::try_from(parts - 1).unwrap_or(u32::MAX)
    };

    // The last line that begins in front of the change. A change at its very beginning moves it.
    let start = old.as_bytes().get(..same)?;
    let is_whole = start.last().is_none_or(|byte| *byte == b'\n');
    let fixed = breaks(start) + u32::from(!is_whole);
    if line <= fixed {
        return Some(line);
    }

    let line = (line + breaks(new.as_bytes())).checked_sub(breaks(old.as_bytes()))?;

    (line > fixed).then_some(line)
}

/// What the names of controls begin with.
const fn prefix(class: Class) -> &'static str {
    match class {
        Class::Form => "Form",
        Class::Label => "Label",
        Class::TextBox => "Text",
        Class::CommandButton => "Command",
        Class::CheckBox => "Check",
        Class::ListBox => "List",
        Class::Timer => "Timer",
        Class::OptionButton => "Option",
        Class::Frame => "Frame",
        Class::ComboBox => "Combo",
        Class::HScrollBar => "HScroll",
        Class::VScrollBar => "VScroll",
        Class::Menu => "Menu",
        Class::PictureBox => "Picture",
    }
}

/// The index of the line in which a procedure without a result begins.
fn find_procedure(code: &str, name: &str) -> Option<usize> {
    let name = name.to_lowercase();

    code.lines().position(|line| {
        let line = line.trim_start().to_lowercase();
        let declared = line.strip_prefix("sub ").map(str::trim_start);
        let behind = declared.and_then(|line| line.strip_prefix(name.as_str()));

        behind.is_some_and(|rest| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_'))
    })
}

/// The characters of the line with this index, without its end.
pub fn line_range(code: &str, index: usize) -> [usize; 2] {
    let before: usize = code
        .lines()
        .take(index)
        .map(|line| line.chars().count() + 1)
        .sum();
    let line = code.lines().nth(index).unwrap_or_default();

    [before, before + line.chars().count()]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// New objects get free names, and others can only be changed to free ones.
    #[test]
    fn names() {
        let mut editor = Editor::default();
        assert!(!editor.is_changed());
        assert!(editor.add_control(Class::TextBox, [8.0, 8.0], 0));
        assert!(editor.add_control(Class::TextBox, [8.0, 8.0], 0));
        assert_eq!(editor.item().unwrap().name, "Text2");
        assert!(editor.is_changed());

        for (name, works) in [
            ("text1", false),
            ("TEXT2", true),
            ("Form1", false),
            ("a b", false),
            ("Input1", true),
        ] {
            assert_eq!(editor.rename(name), works, "{name}");
        }

        editor.add_unit(true);
        assert_eq!(editor.unit().name, "Form2");
        assert!(editor.rename("Other"));
        assert_eq!(editor.item().unwrap().name, "Other");
        assert_eq!(editor.remove_unit(), Some(1));
        assert_eq!(editor.remove_unit(), None);
        editor.remove_control();
        assert_eq!(editor.unit().items.len(), 3);
    }

    /// Controls with the same name are in an array, and cannot leave it without another name.
    #[test]
    fn control_arrays() {
        let mut editor = Editor::default();
        for class in [Class::Label, Class::Label, Class::Label, Class::TextBox] {
            assert!(editor.add_control(class, [8.0, 8.0], 0));
        }
        assert!(!editor.join_array("Label1"));
        for item in [2, 3] {
            editor.select(0, item);
            assert!(!editor.rename("LABEL1"));
            assert!(editor.join_array("LABEL1"));
        }
        editor.set(Property::Index, Value::Integer(1));
        editor.set(Property::Index, Value::Integer(-1));

        let items = editor.unit().items.iter().skip(1);
        let seen: Vec<_> = items
            .map(|item| (item.name.as_str(), item.object.number(Property::Index)))
            .collect();
        let expected = [
            ("Label1", 0.0),
            ("Label1", 1.0),
            ("Label1", 2.0),
            ("Text1", -1.0),
        ];
        assert_eq!(seen, expected);

        editor.open_handler(Event::Click);
        assert!(
            editor
                .unit()
                .code
                .contains("Sub Label1_Click (Index As Integer)")
        );
        editor.select(0, 0);
        editor.open_handler(Event::KeyDown);
        let code = &editor.unit().code;
        assert!(code.contains("Sub Form_KeyDown (KeyCode As Integer, Shift As Integer)"));
        assert!(Project::parse(&editor.encode()).unwrap().compile().is_ok());
    }

    /// The examples are new projects without changes that compile, and are written like any other.
    #[test]
    fn examples() {
        for (name, file) in EXAMPLES {
            let mut editor = Editor {
                example: Some(file),
                ..Editor::default()
            };
            editor.clear();
            editor.mark_saved();
            assert!(!editor.is_changed());
            let image = editor.project.compile().unwrap_or_else(|problem| {
                panic!("{name}: {problem} in {}", problem.unit);
            });
            // "Make Program..." needs less than the limit, and this leaves room for changes.
            let size = basic_forms::encode(&image).len();
            assert!(size < retroui_app::MAX_MESSAGE / 2, "{name}: {size}");
            assert!(editor.encode() == file, "{name}:\n{}", editor.encode());

            editor.clear();
            assert_ne!(editor.encode(), file);
        }
    }

    /// A frame takes its controls with it, and the numbers of others stay right.
    #[test]
    fn removing_frames() {
        let mut editor = Editor::default();
        for (class, parent) in [
            (Class::Frame, 0),
            (Class::Frame, 1),
            (Class::Label, 2),
            (Class::Frame, 0),
            (Class::Label, 4),
        ] {
            assert!(editor.add_control(class, [8.0, 8.0], parent));
        }
        editor.select(0, 1);
        editor.remove_control();

        let items = editor.unit().items.iter();
        let seen: Vec<_> = items
            .map(|item| (item.name.as_str(), item.object.parent))
            .collect();
        assert_eq!(seen, [("Form1", 0), ("Frame3", 0), ("Label2", 1)]);
    }

    /// Menus change places with all their entries.
    #[test]
    fn moving_menus() {
        let mut editor = Editor::default();
        for parent in [0, 1, 1, 0, 4] {
            assert!(editor.add_control(Class::Menu, [0.0; 2], parent));
        }
        let seen = |editor: &Editor| {
            let items = &editor.unit().items;
            let names = items.iter().skip(1).map(|item| {
                let parent = &items[item.object.parent as usize].name;
                format!("{parent}/{}", item.name)
            });
            names.collect::<Vec<_>>().join(" ")
        };
        editor.select(0, 1);
        editor.move_control(true);
        assert_eq!(editor.item().unwrap().name, "Menu1");
        let expected = "Form1/Menu4 Form1/Menu1 Menu4/Menu5 Menu1/Menu2 Menu1/Menu3";
        assert_eq!(seen(&editor), expected);

        // Nothing is behind the last one.
        editor.move_control(true);
        editor.select(0, 5);
        editor.move_control(false);
        let expected = "Form1/Menu4 Form1/Menu1 Menu4/Menu5 Menu1/Menu3 Menu1/Menu2";
        assert_eq!(seen(&editor), expected);
        assert!(Project::parse(&editor.encode()).is_ok());
    }

    /// Procedures for events are added once, and found again however they are written.
    #[test]
    fn handlers() {
        let mut editor = Editor::default();
        assert!(!editor.has_handler(Event::Load));
        editor.open_handler(Event::Load);
        let code = editor.unit().code.clone();
        assert_eq!(code, "\nSub Form_Load ()\n\nEnd Sub\n");
        assert_eq!(editor.wish, Some(Wish::Code(0, Some([18, 18]))));

        editor.project.units[0].code = "Sub Form_Loader ()\nEnd Sub\n SUB  form_load()".into();
        assert!(editor.has_handler(Event::Load));
        editor.open_handler(Event::Load);
        assert_eq!(editor.unit().code.lines().count(), 3);
        editor.open_handler(Event::Click);
        assert_eq!(editor.unit().code.lines().count(), 7);
    }

    /// Breakpoints move with their lines, and go away with them.
    #[test]
    fn breakpoints() {
        let code = "a\nb\nc\nd";
        for (new, lines) in [
            ("a\nb\nc\nd", vec![1, 3]),
            ("x\na\nb\nc\nd", vec![2, 4]),
            ("a\nbb\nc\nd", vec![1, 3]),
            ("a\nb\n\nc\nd", vec![1, 4]),
            ("a\nb\ncc\nd", vec![1, 3]),
            ("a\nb\nc\n\nd", vec![1, 3]),
            ("a\nc\nd", vec![1, 2]),
            ("a\nd", vec![1]),
            ("", vec![]),
        ] {
            let mut editor = Editor::default();
            editor.set_code(0, code.into());
            for line in [1, 3] {
                editor.toggle_breakpoint(Place { unit: 0, line });
            }
            editor.set_code(0, new.into());
            let seen: Vec<_> = editor.breakpoints.iter().map(|place| place.line).collect();
            assert_eq!(seen, lines, "{new:?}");
        }
    }

    /// Whatever is made here is compiled and read again.
    #[test]
    fn files() {
        let mut editor = Editor::default();
        for class in Class::controls() {
            assert!(editor.add_control(class, [8.0, 8.0], 0));
            editor.open_handler(class.main_event());
        }
        editor.add_unit(false);
        let file = editor.encode();
        editor.project.compile().unwrap();

        let mut other = Editor::default();
        other.decode(&file).unwrap();
        assert_eq!(other.encode(), file);
        assert!(other.decode("").is_err());
        assert!(other.decode("Begin Form\n").is_err());
        assert_eq!(other.encode(), file);
    }
}
