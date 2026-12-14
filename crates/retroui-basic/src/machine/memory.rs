//! Variables and arrays.

use std::rc::Rc;

use super::Machine;
use crate::{
    Fault, Kind, Value,
    image::{ArrayPlan, Image, Op, Root},
};

/// Most values that all arrays can have together.
const MAX_ELEMENTS: usize = 1 << 18;
/// Most values that all variables can have together.
const MAX_CELLS: usize = 1 << 18;

/// A place in the [`Memory`].
#[derive(Clone, Copy, Debug)]
pub enum Reference {
    /// A variable.
    Cell(usize),
    /// A value in an array.
    Element {
        /// Index of the array.
        array: usize,
        /// Index of the value in there.
        cell: usize,
    },
}

/// Holds the variables of the whole program first, and then those of each running procedure.
pub struct Memory {
    /// The variables.
    pub cells: Vec<Value>,
    /// The arrays.
    pub arrays: Vec<Array>,
}

/// An array with its current size.
pub struct Array {
    /// What each element consists of.
    kinds: Rc<[Kind]>,
    /// First and last index of each dimension. Empty if it has no size yet.
    bounds: Vec<(i32, i32)>,
    /// Whether the size never changes.
    is_fixed: bool,
    /// All values. The first index counts fastest, so that the last dimension can change without
    /// moving anything.
    values: Vec<Value>,
}

impl Array {
    /// Makes an array as it is at first.
    fn new(plan: &ArrayPlan) -> Result<Self, Fault> {
        let count = count(&plan.bounds, plan.kinds.len())?;

        Ok(Self {
            kinds: plan.kinds.as_slice().into(),
            bounds: plan.bounds.clone(),
            is_fixed: !plan.bounds.is_empty(),
            values: initial(&plan.kinds, count),
        })
    }

    /// The index of the first value of an element.
    fn find(&self, subscripts: &[Value]) -> Result<usize, Fault> {
        if subscripts.len() != self.bounds.len() {
            return Err(Fault::SUBSCRIPT);
        }

        let mut place = 0;
        let mut stride = self.kinds.len();
        for (subscript, (first, last)) in subscripts.iter().zip(&self.bounds) {
            let index = subscript.to_long()?;
            if !(*first..=*last).contains(&index) {
                return Err(Fault::SUBSCRIPT);
            }
            place += stride * (extent(*first, index) - 1);
            stride *= extent(*first, *last);
        }

        Ok(place)
    }

    /// Changes the size. With `preserve` only the last dimension can change.
    fn resize(&mut self, bounds: Vec<(i32, i32)>, preserve: bool) -> Result<(), Fault> {
        let count = count(&bounds, self.kinds.len())?;

        if preserve && !self.bounds.is_empty() {
            let (last, others) = bounds.split_last().ok_or(Fault::SUBSCRIPT)?;
            let (old_last, old_others) = self.bounds.split_last().ok_or(Fault::SUBSCRIPT)?;
            if others != old_others || last.0 != old_last.0 {
                return Err(Fault::SUBSCRIPT);
            }
            self.values.truncate(count);
            let missing = count - self.values.len();
            self.values.extend(initial(&self.kinds, missing));
        } else {
            self.values = initial(&self.kinds, count);
        }
        self.bounds = bounds;

        Ok(())
    }
}

/// How many indices there are from `first` to `last`, which is at most one smaller.
fn extent(first: i32, last: i32) -> usize {
    usize::try_from(i64::from(last) - i64::from(first) + 1).unwrap_or(0)
}

/// How many values an array of this size has.
fn count(bounds: &[(i32, i32)], width: usize) -> Result<usize, Fault> {
    if bounds.is_empty() {
        return Ok(0);
    }

    bounds.iter().try_fold(width, |count, (first, last)| {
        if last < first {
            return Err(Fault::SUBSCRIPT);
        }
        let count = count.checked_mul(extent(*first, *last));

        count
            .filter(|count| *count <= MAX_ELEMENTS)
            .ok_or(Fault::OUT_OF_MEMORY)
    })
}

/// The first values of `count` variables, whose types repeat.
fn initial(kinds: &[Kind], count: usize) -> Vec<Value> {
    // This is much faster, and almost always the case.
    if let [kind] = kinds {
        return vec![kind.initial(); count];
    }

    let values: Vec<_> = kinds.iter().map(|kind| kind.initial()).collect();

    values.into_iter().cycle().take(count).collect()
}

impl Memory {
    /// Makes room for the variables of the whole program. Arrays that are too large have no elements.
    pub fn new(image: &Image) -> Self {
        let mut memory = Self {
            cells: image.cells.iter().map(|kind| kind.initial()).collect(),
            arrays: Vec::new(),
        };

        for plan in &image.arrays {
            let array = Array::new(plan)
                .ok()
                .filter(|array| memory.elements() + array.values.len() <= MAX_ELEMENTS);
            memory.arrays.push(array.unwrap_or_else(|| Array {
                kinds: plan.kinds.as_slice().into(),
                bounds: Vec::new(),
                is_fixed: true,
                values: Vec::new(),
            }));
        }

        memory
    }

    /// How many values all arrays have together.
    fn elements(&self) -> usize {
        self.arrays.iter().map(|array| array.values.len()).sum()
    }

    /// Adds the variables and arrays of a procedure. Returns how many values that are.
    pub fn enter(&mut self, cells: &[Kind], arrays: &[ArrayPlan]) -> Result<usize, Fault> {
        if self.cells.len() + cells.len() > MAX_CELLS {
            return Err(Fault::STACK);
        }

        let mut count = cells.len();
        for plan in arrays {
            let array = Array::new(plan)?;
            count += array.values.len();
            self.arrays.push(array);
        }
        if !arrays.is_empty() && self.elements() > MAX_ELEMENTS {
            return Err(Fault::OUT_OF_MEMORY);
        }
        self.cells.extend(cells.iter().map(|kind| kind.initial()));

        Ok(count)
    }

    /// The value at a place. There is none if the array became smaller in the meantime.
    fn get(&self, reference: Reference) -> Result<&Value, Fault> {
        match reference {
            Reference::Cell(cell) => Ok(&self.cells[cell]),
            Reference::Element { array, cell } => {
                self.arrays[array].values.get(cell).ok_or(Fault::SUBSCRIPT)
            }
        }
    }

    /// Changes the value at a place.
    fn set(&mut self, reference: Reference, value: Value) -> Result<(), Fault> {
        let place = match reference {
            Reference::Cell(cell) => &mut self.cells[cell],
            Reference::Element { array, cell } => self.arrays[array]
                .values
                .get_mut(cell)
                .ok_or(Fault::SUBSCRIPT)?,
        };
        *place = value;

        Ok(())
    }
}

impl Reference {
    /// The place of a later value in the same record.
    const fn offset(self, offset: usize) -> Self {
        match self {
            Self::Cell(cell) => Self::Cell(cell + offset),
            Self::Element { array, cell } => Self::Element {
                array,
                cell: cell + offset,
            },
        }
    }
}

impl Machine {
    /// Pushes the value of a variable.
    #[inline(never)]
    pub(super) fn load(&mut self, root: Root) -> Result<(), Fault> {
        let value = self.memory.get(self.resolve(root))?.clone();
        self.values.push(value);

        Ok(())
    }

    /// Changes a variable to the last value.
    #[inline(never)]
    pub(super) fn store(&mut self, root: Root) -> Result<(), Fault> {
        let value = self.pop();

        self.memory.set(self.resolve(root), value)
    }

    /// Carries out an operation that uses a place in the memory.
    #[inline(never)]
    pub(super) fn access(&mut self, op: Op) -> Result<(), Fault> {
        match op {
            Op::Refer(root) => self.references.push(self.resolve(root)),
            Op::ReferArray(root) => self.references.push(Reference::Element {
                array: self.array(root),
                cell: 0,
            }),
            Op::Element { array, dimensions } => self.find_element(array, dimensions)?,
            Op::Offset(offset) => {
                let reference = self.pop_reference().offset(offset as usize);
                self.references.push(reference);
            }
            Op::Fetch => self.fetch()?,
            Op::Assign => self.assign()?,
            Op::Copy(count) => self.copy(count as usize)?,
            _ => self.access_array(op)?,
        }

        Ok(())
    }

    /// Takes the indices of an element and pushes a reference to it.
    #[inline(never)]
    fn find_element(&mut self, array: Root, dimensions: u8) -> Result<(), Fault> {
        let array = self.array(array);
        let first = self.values.len() - usize::from(dimensions);
        let cell = self.memory.arrays[array].find(&self.values[first..])?;
        self.values.truncate(first);
        self.references.push(Reference::Element { array, cell });

        Ok(())
    }

    /// Takes a reference and pushes the value there.
    #[inline(never)]
    fn fetch(&mut self) -> Result<(), Fault> {
        let reference = self.pop_reference();
        let value = self.memory.get(reference)?.clone();
        self.values.push(value);

        Ok(())
    }

    /// Takes a reference and a value, and stores it there.
    #[inline(never)]
    fn assign(&mut self) -> Result<(), Fault> {
        let (reference, value) = (self.pop_reference(), self.pop());

        self.memory.set(reference, value)
    }

    /// Carries out an operation that uses a whole array.
    #[inline(never)]
    fn access_array(&mut self, op: Op) -> Result<(), Fault> {
        match op {
            Op::Dimension {
                array,
                dimensions,
                preserve,
            } => {
                let array = self.array(array);
                let limits = self.take(2 * usize::from(dimensions));
                self.resize(array, &limits, preserve)
            }
            Op::Erase(root) => {
                let index = self.array(root);
                let array = &mut self.memory.arrays[index];
                let count = array.values.len();
                if array.is_fixed {
                    array.values = initial(&array.kinds, count);
                } else {
                    array.values = Vec::new();
                    array.bounds.clear();
                }
                self.charge(count / 4);
                Ok(())
            }
            Op::Bound { array, is_upper } => {
                let dimension = usize::try_from(self.pop_long()?).unwrap_or(0);
                let array = &self.memory.arrays[self.array(array)];
                let bounds = dimension
                    .checked_sub(1)
                    .and_then(|index| array.bounds.get(index));
                let (first, last) = bounds.ok_or(Fault::SUBSCRIPT)?;
                self.values
                    .push(Value::Long(if is_upper { *last } else { *first }));
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Gives an array another size. `limits` are first and last index of each dimension.
    fn resize(&mut self, array: usize, limits: &[Value], preserve: bool) -> Result<(), Fault> {
        let mut bounds = Vec::new();
        for [first, last] in limits.as_chunks().0 {
            bounds.push((first.to_long()?, last.to_long()?));
        }

        let others = self.memory.elements() - self.memory.arrays[array].values.len();
        let array = &mut self.memory.arrays[array];
        if array.is_fixed {
            return Err(Fault::SUBSCRIPT);
        }
        let count = count(&bounds, array.kinds.len())?;
        if others + count > MAX_ELEMENTS {
            return Err(Fault::OUT_OF_MEMORY);
        }
        array.resize(bounds, preserve)?;
        self.charge(count / 4);

        Ok(())
    }

    /// Copies a record.
    #[inline(never)]
    fn copy(&mut self, count: usize) -> Result<(), Fault> {
        let (source, target) = (self.pop_reference(), self.pop_reference());

        for offset in 0..count {
            let value = self.memory.get(source.offset(offset))?.clone();
            self.memory.set(target.offset(offset), value)?;
        }
        self.charge(count);

        Ok(())
    }

    /// Takes the last reference.
    ///
    /// # Panics
    /// If there is none, which the compiler makes impossible.
    fn pop_reference(&mut self) -> Reference {
        self.references
            .pop()
            .expect("the operation before has left it")
    }

    /// Where a variable is at the moment.
    fn resolve(&self, root: Root) -> Reference {
        match root {
            Root::Global(index) => Reference::Cell(index as usize),
            Root::Local(index) => Reference::Cell(self.frame().cells + index as usize),
            Root::Parameter(index) => self.references[self.frame().references + index as usize],
        }
    }

    /// Where an array is at the moment.
    fn array(&self, root: Root) -> usize {
        match root {
            Root::Global(index) => index as usize,
            Root::Local(index) => self.frame().arrays + index as usize,
            Root::Parameter(_) => match self.resolve(root) {
                Reference::Element { array, .. } => array,
                Reference::Cell(_) => unreachable!("the compiler only passes arrays"),
            },
        }
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// No bounds overflow, and an array never has more than [`MAX_ELEMENTS`] values.
    #[kani::proof]
    #[kani::unwind(3)]
    fn counts_are_limited() {
        let bounds: [(i32, i32); 2] = kani::any();
        let width: usize = kani::any_where(|width| (1..=256).contains(width));

        if let Ok(count) = count(&bounds, width) {
            assert!((1..=MAX_ELEMENTS).contains(&count));
        }
    }

    /// Every index that is inside of the bounds leads to an element inside of the array. Larger
    /// bounds take the solver too long.
    #[kani::proof]
    #[kani::unwind(3)]
    fn elements_are_inside() {
        let bounds: [(i8, i8); 2] = kani::any();
        let bounds = bounds.map(|(first, last)| (i32::from(first), i32::from(last)));
        let Ok(count) = count(&bounds, 1) else {
            return;
        };
        let array = Array {
            kinds: [Kind::Integer].into(),
            bounds: bounds.to_vec(),
            is_fixed: true,
            values: Vec::new(),
        };

        let subscripts: [i32; 2] = kani::any();
        match array.find(&subscripts.map(Value::Long)) {
            Ok(place) => assert!(place < count),
            Err(_) => {
                assert!((0..2).any(|at| !(bounds[at].0..=bounds[at].1).contains(&subscripts[at])))
            }
        }
    }
}
