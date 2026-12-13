//! Forms and controls in the code.

use super::{
    Compiler, Item,
    scope::{Control, Parameter, Shape, UnitScope},
    small,
};
use crate::{
    BEHIND, Kind, Value,
    image::{ControlArray, Op, SELECTED},
    object::{Class, Event, Method, Object, Property},
    problem::{Position, Wrong, wrong},
    syntax::{Expression, Part, Path, Term},
};

/// An object that a path begins with.
#[derive(Clone, Copy, Debug)]
pub struct Found {
    /// What it is.
    pub control: Control,
    /// How many names lead to it. There are none for `Caption` alone, which belongs to the form.
    pub names: usize,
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
                let control = self.control(&key, object, &item.object);
                self.units[self.unit].controls.insert(key, control);
            }
        }

        Ok(())
    }

    /// What a control is. It joins the array of those with the same name if it has a number.
    fn control(&mut self, key: &str, object: u32, item: &Object) -> Control {
        let Ok(number @ 0..) = i16::try_from(item.get(Property::Index).to_long().unwrap_or(-1))
        else {
            return Control::Single(object);
        };

        if let Some(Control::Array(array)) = self.units[self.unit].controls.get(key) {
            let elements = &mut self.image.controls[*array as usize].elements;
            elements.insert(number, object);
            return Control::Array(*array);
        }
        self.image.controls.push(ControlArray {
            origin: object,
            elements: [(number, object)].into(),
        });

        Control::Array(small(self.image.controls.len() - 1))
    }

    /// The object that tells what all elements of an array have in common.
    fn origin(&self, control: Control) -> u32 {
        match control {
            Control::Single(object) => object,
            Control::Array(array) => self.image.controls[array as usize].origin,
        }
    }

    /// Adds what finds an element, if an object is one. Returns the object for other operations.
    pub fn select_object(&mut self, path: &Path, found: Found) -> Result<u32, Wrong> {
        self.element_number(path, found)?;

        Ok(match found.control {
            Control::Single(object) => object,
            Control::Array(array) => {
                self.emit(Op::Select(array));
                SELECTED
            }
        })
    }

    /// Pushes the number of an element, if an object is one.
    fn element_number(&mut self, path: &Path, found: Found) -> Result<(), Wrong> {
        let (before, last) = path.parts[..found.names].split_at(found.names.saturating_sub(1));
        if let Some(part) = before.iter().find(|part| part.arguments.is_some()) {
            return wrong(path.position, format!("No array: {}", part.name.text));
        }
        let Some(last) = last.first() else {
            return Ok(());
        };

        match (found.control, last.arguments.as_deref()) {
            (Control::Single(_), None) => Ok(()),
            (Control::Single(_), Some(_)) => {
                wrong(path.position, format!("No array: {}", last.name.text))
            }
            (Control::Array(_), Some([number])) => self.expression_as(number, Kind::Long),
            (Control::Array(_), _) => wrong(path.position, "Subscript missing"),
        }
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
            unit.controls.get(name).map(|control| self.origin(*control))
        };
        let is_array = matches!(unit.controls.get(name), Some(Control::Array(_)));
        let (Some(object), Some(event)) = (object, Event::named(event)) else {
            return Ok(());
        };
        if !self
            .class(Control::Single(object))
            .events()
            .contains(&event)
        {
            return Ok(());
        }

        let signature = &self.signatures[procedure as usize];
        let is_number = |parameter: &Parameter| {
            matches!(parameter.shape, Shape::Plain(kind) if kind.is_number()) && !parameter.is_array
        };
        let count = signature.parameters.len();
        let expected = event.parameters().len() + usize::from(is_array);
        if (count > 0 && count != expected)
            || !signature.parameters.iter().all(is_number)
            || signature.result.is_some()
        {
            let expected = match expected {
                0 => "An event needs a Sub without parameters".into(),
                count => format!("This event needs a Sub with numbers as parameters: {count}"),
            };
            return wrong(position, expected);
        }
        self.image.handlers.insert((object, event), procedure);

        Ok(())
    }

    /// What an object is.
    pub fn class(&self, control: Control) -> Class {
        self.image.objects[self.origin(control) as usize].class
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
        if first.key == "me" && unit.form.is_some() {
            return object_of(unit, path.parts.get(1));
        }
        if let Some(control) = unit.controls.get(&first.key) {
            return Some(Found {
                control: *control,
                names: 1,
            });
        }
        if let Some(form) = self.forms.get(&first.key) {
            return object_of(&self.units[*form], path.parts.get(1));
        }

        let is_own = Property::named(&first.key)
            .is_some_and(|property| Class::Form.properties().contains(&property));
        let is_plain = path.parts.len() == 1 && path.parts[0].arguments.is_none();

        unit.form.filter(|_| is_own && is_plain).map(|form| Found {
            control: Control::Single(form),
            names: 0,
        })
    }

    /// The object of a path, and what the rest of that stands for. An index is pushed.
    fn member(&mut self, path: &Path, found: Found) -> Result<(u32, Member), Wrong> {
        let object = self.select_object(path, found)?;
        let member = self.member_of(path, found)?;

        Ok((object, member))
    }

    /// The second part of that.
    fn member_of(&mut self, path: &Path, found: Found) -> Result<Member, Wrong> {
        let class = self.class(found.control);
        let rest = &path.parts[found.names..];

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

        if part.name.key == "list" && matches!(class, Class::ListBox | Class::ComboBox) {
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
        let (object, member) = self.member(path, found)?;

        Ok(match member {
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
        let (object, member) = self.member(path, found)?;

        match member {
            Member::Property(property) => {
                if property.is_computed(self.class(found.control)) || property.is_fixed() {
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

    /// Adds `Load`, or `Unload` unless it `is_new`. The only argument is a form, or an element of a control
    /// array.
    pub fn load_object(
        &mut self,
        position: Position,
        arguments: &[Expression],
        is_new: bool,
    ) -> Result<(), Wrong> {
        let expected = || wrong(position, "Expected: form or element of a control array");
        let [
            Expression {
                term: Term::Path(path),
                ..
            },
        ] = arguments
        else {
            return expected();
        };
        let found = self.object(path);
        let Some(found) = found.filter(|found| found.names == path.parts.len()) else {
            return expected();
        };

        self.element_number(path, found)?;
        let op = match (found.control, is_new) {
            (Control::Array(array), true) => Op::LoadElement(array),
            (Control::Array(array), false) => Op::UnloadElement(array),
            (Control::Single(form), _) if self.class(found.control) == Class::Form => {
                if is_new {
                    Op::LoadForm(form)
                } else {
                    Op::UnloadForm(form)
                }
            }
            _ => return expected(),
        };
        self.emit(op);

        Ok(())
    }

    /// The form of this unit, if it has a method with this name, which then can stand alone.
    pub fn own_method(&self, key: &str) -> Option<Found> {
        Method::named(key).filter(|method| Class::Form.methods().contains(method))?;
        let form = self.units[self.unit].form?;

        Some(Found {
            control: Control::Single(form),
            names: 0,
        })
    }

    /// Adds a call of a method.
    pub fn call_method(&mut self, path: &Path, found: Found) -> Result<(), Wrong> {
        let [part] = &path.parts[found.names..] else {
            return wrong(path.position, "Expected: method");
        };
        let class = self.class(found.control);
        let method = Method::named(&part.name.key).filter(|m| class.methods().contains(m));
        let Some(method) = method else {
            return wrong(
                path.position,
                format!("Method not found: {}", part.name.text),
            );
        };

        let object = self.select_object(path, found)?;
        let arguments = part.arguments.as_deref().unwrap_or_default();
        match (method, arguments) {
            (Method::AddItem, [text]) => {
                self.expression_as(text, Kind::Text)?;
                self.constant(Value::Long(BEHIND));
            }
            (Method::AddItem, [text, index]) => {
                self.expression_as(text, Kind::Text)?;
                self.expression_as(index, Kind::Long)?;
            }
            (Method::RemoveItem, [index]) => self.expression_as(index, Kind::Long)?,
            (Method::Clear | Method::Cls, []) => {}
            (Method::Hide, []) => {
                self.emit(Op::Hide(object));
                return Ok(());
            }
            (Method::Show, [] | [_]) => {
                match arguments.first() {
                    Some(is_dialog) => self.expression_as(is_dialog, Kind::Integer)?,
                    None => self.constant(Value::Integer(0)),
                }
                self.emit(Op::Show(object));
                return Ok(());
            }
            _ => return wrong(path.position, "Wrong number of arguments"),
        }
        self.emit(Op::Method(object, method));

        Ok(())
    }
}

/// The control of another form, or that form itself if the next name is none.
fn object_of(form: &UnitScope, next: Option<&Part>) -> Option<Found> {
    let control = next.and_then(|part| form.controls.get(&part.name.key));

    match control {
        Some(control) => Some(Found {
            control: *control,
            names: 2,
        }),
        None => form.form.map(|form| Found {
            control: Control::Single(form),
            names: 1,
        }),
    }
}
