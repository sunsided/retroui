//! Forms and controls in the code.

use super::{Compiler, Item, scope::UnitScope, small};
use crate::{
    Kind,
    image::Op,
    object::{Class, Event, Method, Property},
    problem::{Position, Wrong, wrong},
    syntax::{Expression, Part, Path},
};

/// An object that a path begins with.
#[derive(Clone, Copy, Debug)]
pub struct Found {
    /// Index of the object.
    object: u32,
    /// How many names lead to it. There are none for `Caption` alone, which belongs to the form.
    names: usize,
}

/// A value of an object.
enum Member {
    /// A property.
    Property(Property),
    /// A line of a list.
    Line,
}

impl Compiler {
    /// Gives the form and its controls their names in the current unit.
    pub fn declare_items(&mut self, items: &[Item]) -> Result<(), Wrong> {
        let first = self.image.objects.len();

        for (index, item) in items.iter().enumerate() {
            let object = small(first + index);
            self.image.objects.push(item.object.clone());

            let key = item.name.to_lowercase();
            if item.object.class == Class::Form {
                self.units[self.unit].form = Some(object);
                if self.forms.insert(key, self.unit).is_some() {
                    let position = Position { line: 1, column: 1 };
                    return wrong(position, format!("Duplicate definition: {}", item.name));
                }
            } else {
                self.units[self.unit].controls.insert(key, object);
            }
        }

        Ok(())
    }

    /// Lets a procedure run when the event happens after which it is named.
    pub fn connect_event(
        &mut self,
        position: Position,
        key: &str,
        procedure: u32,
    ) -> Result<(), Wrong> {
        let unit = &self.units[self.unit];
        let Some((name, event)) = key.rsplit_once('_') else {
            return Ok(());
        };
        let object = if name == "form" {
            unit.form
        } else {
            unit.controls.get(name).copied()
        };
        let (Some(object), Some(event)) = (object, Event::named(event)) else {
            return Ok(());
        };
        if !self.class(object).events().contains(&event) {
            return Ok(());
        }

        let signature = &self.signatures[procedure as usize];
        if !signature.parameters.is_empty() || signature.result.is_some() {
            return wrong(position, "An event needs a Sub without parameters");
        }
        self.image.handlers.insert((object, event), procedure);

        Ok(())
    }

    /// What an object is.
    fn class(&self, object: u32) -> Class {
        self.image.objects[object as usize].class
    }

    /// The object that a path begins with, if it does. Variables and procedures come first.
    pub fn object(&self, path: &Path) -> Option<Found> {
        let first = &path.parts[0].name;
        if first.suffix.is_some()
            || self.symbol(&first.key).is_some()
            || self.procedure(&first.key).is_some()
        {
            return None;
        }

        let unit = &self.units[self.unit];
        if let Some(object) = unit.controls.get(&first.key) {
            return Some(Found {
                object: *object,
                names: 1,
            });
        }
        if let Some(form) = self.forms.get(&first.key) {
            return object_of(&self.units[*form], path.parts.get(1));
        }

        let is_own = Property::named(&first.key)
            .is_some_and(|property| Class::Form.properties().contains(&property));
        let is_plain = path.parts.len() == 1 && path.parts[0].arguments.is_none();

        unit.form
            .filter(|_| is_own && is_plain)
            .map(|object| Found { object, names: 0 })
    }

    /// What the rest of a path stands for. An index is pushed.
    fn member(&mut self, path: &Path, found: Found) -> Result<Member, Wrong> {
        let class = self.class(found.object);
        let rest = &path.parts[found.names..];
        for part in &path.parts[..found.names] {
            if part.arguments.is_some() {
                return wrong(path.position, format!("No array: {}", part.name.text));
            }
        }

        let part = match rest {
            [] => {
                let name = &path.parts[found.names - 1].name.text;
                return match class.main_property() {
                    Some(property) => Ok(Member::Property(property)),
                    None => wrong(path.position, format!("Property missing: {name}")),
                };
            }
            [part] => part,
            [_, part, ..] => {
                return wrong(path.position, format!("No element: {}", part.name.text));
            }
        };

        if part.name.key == "list" && class == Class::ListBox {
            let [index] = part.arguments.as_deref().unwrap_or_default() else {
                return wrong(path.position, "Wrong number of arguments");
            };
            self.expression_as(index, Kind::Long)?;
            return Ok(Member::Line);
        }

        let property = Property::named(&part.name.key)
            .filter(|property| class.properties().contains(property));
        match property {
            Some(_) if part.arguments.is_some() => {
                wrong(path.position, format!("No array: {}", part.name.text))
            }
            Some(property) => Ok(Member::Property(property)),
            None => wrong(
                path.position,
                format!("Property not found: {}", part.name.text),
            ),
        }
    }

    /// Pushes a value of an object. Returns its type.
    pub fn read_object(&mut self, path: &Path, found: Found) -> Result<Kind, Wrong> {
        let object = found.object;

        Ok(match self.member(path, found)? {
            Member::Property(property) => {
                self.emit(Op::Get(object, property));
                property.kind()
            }
            Member::Line => {
                self.emit(Op::GetLine(object));
                Kind::Text
            }
        })
    }

    /// Adds an assignment to an object.
    pub fn assign_object(
        &mut self,
        path: &Path,
        found: Found,
        value: &Expression,
    ) -> Result<(), Wrong> {
        let object = found.object;

        match self.member(path, found)? {
            Member::Property(property) => {
                if property.is_computed(self.class(object)) || property.is_fixed() {
                    return wrong(path.position, "This property cannot be changed here");
                }
                self.expression_as(value, property.kind())?;
                self.emit(Op::Set(object, property));
            }
            Member::Line => {
                self.expression_as(value, Kind::Text)?;
                self.emit(Op::SetLine(object));
            }
        }

        Ok(())
    }

    /// Adds a call of a method.
    pub fn call_method(&mut self, path: &Path, found: Found) -> Result<(), Wrong> {
        let [part] = &path.parts[found.names..] else {
            return wrong(path.position, "Expected: method");
        };
        let class = self.class(found.object);
        let method = Method::named(&part.name.key).filter(|m| class.methods().contains(m));
        let Some(method) = method else {
            return wrong(
                path.position,
                format!("Method not found: {}", part.name.text),
            );
        };

        let arguments = part.arguments.as_deref().unwrap_or_default();
        match (method, arguments) {
            (Method::AddItem, [text]) => {
                self.expression_as(text, Kind::Text)?;
                self.emit(Op::Get(found.object, Property::ListCount));
            }
            (Method::AddItem, [text, index]) => {
                self.expression_as(text, Kind::Text)?;
                self.expression_as(index, Kind::Long)?;
            }
            (Method::RemoveItem, [index]) => self.expression_as(index, Kind::Long)?,
            (Method::Clear, []) => {}
            _ => return wrong(path.position, "Wrong number of arguments"),
        }
        self.emit(Op::Method(found.object, method));

        Ok(())
    }
}

/// The control of another form, or that form itself if the next name is none.
fn object_of(form: &UnitScope, next: Option<&Part>) -> Option<Found> {
    let control = next.and_then(|part| form.controls.get(&part.name.key));

    match control {
        Some(control) => Some(Found {
            object: *control,
            names: 2,
        }),
        None => form.form.map(|object| Found { object, names: 1 }),
    }
}
