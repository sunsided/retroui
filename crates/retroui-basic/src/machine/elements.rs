//! Control arrays: controls with the same name, whose number the program computes. It can also make
//! more of them.

use std::collections::BTreeMap;

use super::{Machine, object};
use crate::{
    Fault, Value,
    image::ControlArray,
    object::{Event, Object, Property},
    project::MAX_ITEMS,
};

/// All control arrays.
#[derive(Debug, Default)]
pub struct Elements {
    /// Each of them: the objects by their numbers.
    arrays: Vec<BTreeMap<i16, u32>>,
    /// How many objects there were at first. These always stay.
    designed: u32,
    /// For each object, the one whose procedures it shares.
    origins: Vec<u32>,
    /// Objects that nobody uses any more.
    vacant: Vec<u32>,
}

impl Elements {
    /// Finds the elements as they were designed.
    pub fn new(arrays: &[ControlArray], objects: &[Object]) -> Self {
        let mut origins: Vec<_> = (0..).take(objects.len()).collect();
        let arrays = arrays.iter().map(|array| {
            for object in array.elements.values() {
                origins[*object as usize] = array.origin;
            }
            array.elements.clone()
        });

        Self {
            arrays: arrays.collect(),
            designed: u32::try_from(objects.len()).unwrap_or(u32::MAX),
            origins,
            vacant: Vec::new(),
        }
    }

    /// The object whose procedures handle the events of another one.
    pub fn origin(&self, object: u32) -> u32 {
        self.origins[object as usize]
    }

    /// Forgets an element that the program has made.
    fn release(&mut self, object: u32) {
        for array in &mut self.arrays {
            array.retain(|_, element| *element != object);
        }
        self.vacant.push(object);
    }
}

impl Machine {
    /// Takes the number of an element and pushes its object.
    #[inline(never)]
    pub(super) fn select_element(&mut self, array: u32) -> Result<(), Fault> {
        let origin = self.image.controls[array as usize].origin;
        if self.is_loading(origin)? {
            return Ok(());
        }

        let number = i16::try_from(self.pop_long()?).map_err(|_| Fault::NO_ELEMENT)?;
        let elements = &self.elements.arrays[array as usize];
        let object = *elements.get(&number).ok_or(Fault::NO_ELEMENT)?;
        // There are never so many objects.
        self.values
            .push(Value::Long(i32::try_from(object).unwrap_or(i32::MAX)));

        Ok(())
    }

    /// Takes the object that [`Machine::select_element`] has pushed. It may be gone since then.
    pub(super) fn pop_element(&mut self) -> Result<u32, Fault> {
        let object = u32::try_from(self.pop_long()?).map_err(|_| Fault::NO_ELEMENT)?;

        if self.elements.vacant.contains(&object) {
            Err(Fault::NO_ELEMENT)
        } else {
            Ok(object)
        }
    }

    /// Takes a number and makes an element with it. That is like the first one, but invisible.
    #[inline(never)]
    pub(super) fn load_element(&mut self, array: u32) -> Result<(), Fault> {
        let origin = self.image.controls[array as usize].origin;
        if self.is_loading(origin)? {
            return Ok(());
        }

        let number = self.pop_long()?;
        let number = i16::try_from(number)
            .ok()
            .filter(|number| *number >= 0)
            .ok_or(Fault::ILLEGAL_CALL)?;
        let elements = &self.elements.arrays[array as usize];
        if elements.contains_key(&number) {
            return Err(Fault::ELEMENT_LOADED);
        }

        let first = *elements.values().next().ok_or(Fault::NO_ELEMENT)?;
        let mut object = self.objects[first as usize].clone();
        object.lines.clear();
        object.marks.clear();
        object.select(None);
        object.set(Property::Index, Value::Integer(number))?;
        if object.class.properties().contains(&Property::Visible) {
            object.set(Property::Visible, Value::flag(false))?;
        }
        let place = self.add_object(object, origin)?;
        self.elements.arrays[array as usize].insert(number, place);

        Ok(())
    }

    /// Finds room for a new object on the form of `origin`.
    fn add_object(&mut self, object: Object, origin: u32) -> Result<u32, Fault> {
        let content = self.content + object::content(&object);
        if content > object::MAX_CONTENT || self.controls(origin).len() >= MAX_ITEMS {
            return Err(Fault::OUT_OF_MEMORY);
        }
        self.content = content;

        let place = if let Some(place) = self.elements.vacant.pop() {
            self.objects[place as usize] = object;
            self.elements.origins[place as usize] = origin;
            place
        } else {
            let place = u32::try_from(self.objects.len()).map_err(|_| Fault::OUT_OF_MEMORY)?;
            self.objects.push(object);
            self.elements.origins.push(origin);
            place
        };
        self.forms.add(place, origin);

        Ok(place)
    }

    /// Takes a number and removes the element with it, which the program must have made.
    #[inline(never)]
    pub(super) fn unload_element(&mut self, array: u32) -> Result<(), Fault> {
        self.select_element(array)?;
        let object = self.pop_element()?;
        if object < self.elements.designed {
            return Err(Fault::DESIGNED_ELEMENT);
        }

        self.forms.remove(object);
        self.release(object);

        Ok(())
    }

    /// Forgets an object that the program has made, and everything that has happened to it.
    pub(super) fn release(&mut self, object: u32) {
        let place = &mut self.objects[object as usize];
        self.content -= object::content(place);
        *place = Object::new(place.class);

        self.events.retain(|next| next.object != object);
        self.elements.release(object);
    }

    /// Whether the form is loaded to which an object belongs, and the object was not unloaded.
    #[must_use]
    pub fn is_there(&self, object: u32) -> bool {
        (object as usize) < self.objects.len()
            && !self.elements.vacant.contains(&object)
            && self.forms.is_loaded(object)
    }

    /// The last element of the same control array that was designed. What the program adds comes after it.
    /// All other objects stand for themselves.
    #[must_use]
    pub fn predecessor(&self, object: u32) -> u32 {
        let Elements {
            arrays, designed, ..
        } = &self.elements;
        if object < *designed {
            return object;
        }

        let elements = arrays.iter().map(BTreeMap::values);
        let mut elements =
            elements.filter(|elements| elements.clone().any(|other| *other == object));
        let designed = elements
            .next()
            .and_then(|elements| elements.copied().filter(|other| other < designed).max());

        designed.unwrap_or(object)
    }

    /// The number of an element, if an object is one and its procedures want to know that.
    pub(super) fn number(&self, object: u32, event: Event) -> Option<Value> {
        // `Form_Load` and the like have no number.
        if event.is_of_form() {
            return None;
        }
        let number = self.objects[object as usize].get(Property::Index);

        (number != Value::Integer(-1)).then_some(number)
    }
}
