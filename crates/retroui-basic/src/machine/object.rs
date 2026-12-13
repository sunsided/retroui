//! Forms and controls while the program runs.

use super::{Happening, Machine, draw};
use crate::{
    Fault, Kind, Value,
    image::{Op, Passing, SELECTED},
    object::{Class, Event, Method, Object, Property},
};

/// Most lines of a list.
const MAX_LINES: usize = 10_000;
/// How much all texts and lines of all objects can take together. They are drawn in every frame, for
/// which a module only has limited time.
pub const MAX_CONTENT: usize = 256 << 10;
/// What a line counts in addition to its text.
const LINE_CONTENT: usize = 32;
/// The index for a line behind all others.
pub const BEHIND: i32 = i32::MAX;
/// Most events that can wait. Nobody clicks faster.
const MAX_EVENTS: usize = 64;

/// How much a property counts towards [`MAX_CONTENT`]: the length of its text, if it has one.
fn length(object: &Object, property: Property) -> usize {
    let property = match (object.class, property) {
        // It follows from the selected line.
        (Class::ComboBox, Property::ListIndex) => Property::Text,
        (_, property) => property,
    };
    let is_fixed = property == Property::Text && object.has_fixed_text();

    if property.kind() == Kind::Text && !is_fixed {
        object.text(property).len()
    } else {
        0
    }
}

/// The same for a whole object.
pub fn content(object: &Object) -> usize {
    let properties = object.class.properties().iter();
    let texts = properties
        .filter(|property| property.kind() == Kind::Text)
        .map(|property| length(object, *property));
    let lines = object.lines.iter().map(|line| LINE_CONTENT + line.len());

    texts.chain(lines).sum::<usize>() + draw::content(object)
}

/// The same for all objects.
pub fn contents(objects: &[Object]) -> usize {
    objects.iter().map(content).sum()
}

/// The event after a change of a property.
const fn event(class: Class, property: Property) -> Option<Event> {
    match (class, property) {
        (Class::TextBox | Class::ComboBox, Property::Text)
        | (Class::HScrollBar | Class::VScrollBar, Property::Value) => Some(Event::Change),
        (Class::CheckBox | Class::OptionButton, Property::Value)
        | (Class::ListBox | Class::ComboBox, Property::ListIndex) => Some(Event::Click),
        (Class::Form, Property::Width | Property::Height) => Some(Event::Resize),
        _ => None,
    }
}

impl Machine {
    /// All forms and controls. A form is in front of its controls.
    #[must_use]
    pub fn objects(&self) -> &[Object] {
        &self.objects
    }

    /// Changes a property, whether the program or the user wants that. The event for it follows.
    ///
    /// # Errors
    /// The faults of [`Object::set`], and [`Fault::OUT_OF_MEMORY`] if all texts together are too
    /// long.
    ///
    /// # Panics
    /// If there is no such object.
    pub fn set(&mut self, object: u32, property: Property, value: Value) -> Result<(), Fault> {
        let place = &mut self.objects[object as usize];
        let others = self.content - length(place, property);
        if matches!(&value, Value::Text(text) if others + text.len() > MAX_CONTENT) {
            return Err(Fault::OUT_OF_MEMORY);
        }

        let is_new = place.set(property, value)?;
        self.content = others + length(place, property);
        let class = place.class;
        if class == Class::OptionButton && property == Property::Value {
            if !place.is(Property::Value) {
                return Ok(());
            }
            self.clear_other_options(object);
        }

        if is_new && let Some(event) = event(class, property) {
            self.fire(object, event);
        }

        Ok(())
    }

    /// Makes an option the only one of its form or frame that is chosen.
    fn clear_other_options(&mut self, chosen: u32) {
        let parent = self.objects[chosen as usize].parent;
        for index in self.controls(chosen) {
            let object = &mut self.objects[index as usize];
            let is_other =
                object.class == Class::OptionButton && object.parent == parent && index != chosen;
            if is_other {
                // Nobody gets to know, as in Visual Basic.
                let _ = object.set(Property::Value, Value::flag(false));
            }
        }
    }

    /// Whether there is a procedure for an event.
    #[must_use]
    pub fn handles(&self, object: u32, event: Event) -> bool {
        let origin = self.elements.origin(object);

        self.image.handlers.contains_key(&(origin, event))
    }

    /// Lets the procedure for an event run as soon as possible, if there is one.
    pub fn fire(&mut self, object: u32, event: Event) {
        self.fire_with(object, event, &[]);
    }

    /// The same with numbers for its parameters, see [`Event::parameters`].
    pub fn fire_with(&mut self, object: u32, event: Event, arguments: &[i16]) {
        let is_known = self.handles(object, event);
        // These only tell that something is the case, so once is enough.
        let is_waiting = matches!(event, Event::Resize | Event::Timer)
            && self.events.iter().any(|next| next.is((object, event)));

        if !is_known || is_waiting {
            return;
        }

        let arguments = arguments.iter().copied().map(Value::Integer).collect();
        // Of a movement, only its end matters.
        let is_moving = event == Event::MouseMove;
        let last = self.events.back_mut().filter(|_| is_moving);
        if let Some(last) = last.filter(|last| last.is((object, event))) {
            last.arguments = arguments;
        } else if self.events.len() < MAX_EVENTS {
            self.events.push_back(Happening {
                object,
                event,
                arguments,
            });
        }
    }

    /// Whether the procedure for such an event is running, or is going to.
    #[must_use]
    pub fn is_handling(&self, event: Event) -> bool {
        let is_waiting = self.events.iter().any(|next| next.event == event);
        let mut running = self.frames.iter().filter_map(|frame| frame.event);

        is_waiting || running.any(|(_, other)| other == event)
    }

    /// Starts the procedure for the next event. Returns whether there was one.
    #[inline(never)]
    pub(super) fn begin_event(&mut self) -> bool {
        let Some(next) = self.events.pop_front() else {
            return false;
        };
        let Happening {
            object,
            event,
            arguments,
        } = next;

        // With too many running procedures there is nothing better than to forget it.
        let has_begun = self.handle_event(object, event, arguments).unwrap_or(true);
        if !has_begun && event == Event::Unload {
            self.unload(object);
        }

        true
    }

    /// Starts the procedure for an event, if there is one. Returns whether that is so.
    pub(super) fn handle_event(
        &mut self,
        object: u32,
        event: Event,
        mut arguments: Vec<Value>,
    ) -> Result<bool, Fault> {
        let image = self.image.clone();
        let origin = self.elements.origin(object);
        let Some(index) = image.handlers.get(&(origin, event)) else {
            return Ok(false);
        };
        let procedure = &image.procedures[*index as usize];

        arguments.splice(..0, self.number(object, event));
        // The parameters can be left out.
        arguments.truncate(procedure.parameters.len());
        for (argument, passing) in arguments.iter_mut().zip(&procedure.parameters) {
            if let Passing::Value(kind) | Passing::Reference(kind) = passing {
                *argument = argument.clone().convert(*kind)?;
            }
        }
        let event = Some((object, event));
        self.enter_event(*index as usize, procedure, arguments, event)
            .map_err(|_| Fault::STACK)?;

        Ok(true)
    }

    /// Carries out an operation that uses an object.
    #[inline(never)]
    pub(super) fn use_object(&mut self, op: Op) -> Result<(), Fault> {
        match op {
            Op::Get(object, property) => {
                let object = self.object(object)?;
                let value = self.objects[object as usize].get(property);
                self.charge_text(&value);
                self.values.push(value);
            }
            Op::Set(object, property) => {
                let value = self.pop();
                self.charge_text(&value);
                let object = self.object(object)?;
                self.set(object, property, value)?;
            }
            Op::GetLine(object) => {
                let index = self.pop_long()?;
                let object = self.object(object)?;
                let index = line(index, &self.objects[object as usize], 0)?;
                let text = self.objects[object as usize].lines[index].clone();
                self.values.push(Value::Text(text));
            }
            Op::SetLine(object) => {
                let (text, index) = (self.pop().to_text()?, self.pop_long()?);
                let object = self.object(object)?;
                let place = &mut self.objects[object as usize];
                let index = line(index, place, 0)?;
                let content = self.content - place.lines[index].len() + text.len();
                if content > MAX_CONTENT {
                    return Err(Fault::OUT_OF_MEMORY);
                }
                place.lines[index] = text;
                self.content = content;
            }
            Op::Method(object, method) => self.call_method(object, method)?,
            Op::Draw(object, figure) => self.draw(object, figure)?,
            _ => self.use_form(op)?,
        }

        Ok(())
    }

    /// The object of an operation that has taken everything else already, see [`SELECTED`].
    pub(super) fn object(&mut self, object: u32) -> Result<u32, Fault> {
        if object == SELECTED {
            self.pop_element()
        } else {
            Ok(object)
        }
    }

    /// Carries out a method of a list.
    fn call_method(&mut self, object: u32, method: Method) -> Result<(), Fault> {
        // These have their own operations.
        if matches!(method, Method::Hide | Method::Show) {
            return Ok(());
        }
        let count = match method {
            Method::AddItem => 2,
            Method::RemoveItem => 1,
            _ => 0,
        };
        let mut arguments = self.take(count).into_iter();
        let object = self.object(object)? as usize;
        let mut next = || arguments.next().ok_or(Fault::ILLEGAL_CALL);

        match method {
            Method::AddItem => {
                let (text, index) = (next()?.to_text()?, next()?.to_long()?);
                let list = &mut self.objects[object];
                let index = match index {
                    BEHIND => list.lines.len(),
                    index => line(index, list, 1)?,
                };
                let content = self.content + LINE_CONTENT + text.len();
                if list.lines.len() >= MAX_LINES || content > MAX_CONTENT {
                    return Err(Fault::OUT_OF_MEMORY);
                }

                list.lines.insert(index, text);
                if let Some(selected) = list.selected().filter(|selected| *selected >= index) {
                    list.select(Some(selected + 1));
                }
                self.content = content;
            }
            Method::RemoveItem => {
                let index = next()?.to_long()?;
                let list = &mut self.objects[object];
                let index = line(index, list, 0)?;

                let text = list.lines.remove(index);
                match list.selected() {
                    Some(selected) if selected == index => list.select(None),
                    Some(selected) if selected > index => list.select(Some(selected - 1)),
                    _ => {}
                }
                self.content -= LINE_CONTENT + text.len();
            }
            Method::Clear => {
                let list = &mut self.objects[object];
                let lines = std::mem::take(&mut list.lines);
                list.select(None);
                let freed: usize = lines.iter().map(|line| LINE_CONTENT + line.len()).sum();
                self.content -= freed;
            }
            Method::Cls => self.clear_drawing(u32::try_from(object).unwrap_or(0)),
            Method::Hide | Method::Show => {}
        }

        // The lines behind have to move.
        let count = self.objects[object].lines.len();
        self.charge(count / 16);

        Ok(())
    }
}

/// The index of a line in a list, or of one of `more` lines behind the last one.
fn line(index: i32, list: &Object, more: usize) -> Result<usize, Fault> {
    usize::try_from(index)
        .ok()
        .filter(|index| *index < list.lines.len() + more)
        .ok_or(Fault::INVALID_INDEX)
}
