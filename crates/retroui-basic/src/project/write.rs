//! Writes projects.

use std::fmt::Write as _;

use super::{Project, Unit, begins_unit};
use crate::{
    Item, Object, Value,
    object::{Class, Property},
    value,
};

impl Project {
    /// The file for [`Project::parse`].
    #[must_use]
    pub fn to_text(&self) -> String {
        let mut file = String::new();
        for unit in &self.units {
            unit.write(&mut file);
        }

        file
    }
}

impl Unit {
    /// An empty form.
    #[must_use]
    pub fn form(name: &str) -> Self {
        let mut object = Object::new(Class::Form);
        // A text always fits.
        let _ = object.set(Property::Caption, Value::Text(name.into()));

        Self {
            items: vec![Item {
                name: name.into(),
                object,
            }],
            ..Self::module(name)
        }
    }

    /// An empty module.
    #[must_use]
    pub fn module(name: &str) -> Self {
        Self {
            name: name.into(),
            items: Vec::new(),
            code: String::new(),
            line: 1,
        }
    }

    /// Adds the controls to a file that the one with the number `parent` contains.
    fn write_controls(&self, file: &mut String, parent: usize, indent: &str) {
        let controls = self.items.iter().enumerate().skip(parent + 1);

        for (index, Item { name, object }) in controls {
            if object.parent as usize != parent {
                continue;
            }
            let _ = writeln!(file, "{indent}Begin {} {name}", object.class.name());
            write_properties(file, &format!("{indent}  "), object);
            self.write_controls(file, index, &format!("{indent}  "));
            let _ = writeln!(file, "{indent}End");
        }
    }

    /// Adds the unit to a file.
    fn write(&self, file: &mut String) {
        // Writing to a text cannot fail.
        match self.items.split_first() {
            Some((form, _)) => {
                let _ = writeln!(file, "Begin Form {}", self.name);
                write_properties(file, "  ", &form.object);
                self.write_controls(file, 0, "  ");
            }
            None => {
                let _ = writeln!(file, "Begin Module {}", self.name);
            }
        }
        file.push_str("End\n");

        // An empty line at the end counts as well, or else each time of saving would remove one.
        let lines = self.code.split('\n').filter(|_| !self.code.is_empty());
        for line in lines {
            if begins_unit(line) {
                file.push(' ');
            }
            file.push_str(line);
            file.push('\n');
        }
    }
}

/// Adds all properties to a file that are not as usual.
fn write_properties(file: &mut String, indent: &str, object: &Object) {
    for property in object.changed() {
        let name = property.name();
        let value = match object.get(property) {
            // Each of them has to fit into a line.
            Value::Text(text) => {
                let text = text.replace(char::is_control, " ").replace('"', "\"\"");
                format!("\"{text}\"")
            }
            value => shown(property, &value),
        };
        let _ = writeln!(file, "{indent}{name} = {value}");
    }
}

/// The value of a property as the user sees it, which is also what [`typed`](super::typed) takes.
#[must_use]
pub fn shown(property: Property, value: &Value) -> String {
    match value {
        Value::Text(text) => text.to_string(),
        flag if property.is_flag() => {
            let flag = flag.is_true().unwrap_or(false);
            String::from(if flag { "True" } else { "False" })
        }
        Value::Long(color) if property.is_color() => format!("&H{color:06X}&"),
        number => value::text(number).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Saving keeps empty lines at the end of the code, however often it happens.
    #[test]
    fn empty_lines_at_the_end() {
        let mut unit = Unit::form("Form1");
        unit.code = "Global a\n\n".into();
        let mut project = Project { units: vec![unit] };

        for _ in 0..3 {
            project = Project::parse(&project.to_text()).unwrap();
            assert_eq!(project.units[0].code, "Global a\n\n");
        }
    }
}
