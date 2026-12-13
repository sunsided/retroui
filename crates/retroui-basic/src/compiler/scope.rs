//! What names stand for.

use std::collections::BTreeMap;

use crate::{
    Kind, Value,
    image::{ArrayPlan, Passing, Root},
    problem::Position,
    syntax::Exit,
};

/// What a name stands for, except for procedures.
#[derive(Clone, Debug)]
pub enum Symbol {
    /// A fixed value.
    Constant(Value),
    /// A variable or an array.
    Variable(Variable),
}

/// A variable.
#[derive(Clone, Copy, Debug)]
pub struct Variable {
    /// Where it is.
    pub root: Root,
    /// What it, or each element of it, consists of.
    pub shape: Shape,
    /// Whether it is an array, and how that gets its size.
    pub array: Option<Sizing>,
}

/// How an array gets its size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sizing {
    /// It always has the same one.
    Fixed,
    /// By `ReDim`.
    Dynamic,
    /// It belongs to the caller.
    Unknown,
}

/// What a variable consists of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// A single value.
    Plain(Kind),
    /// The values of the [`Record`] with this index.
    Record(usize),
}

/// A type made of others.
#[derive(Debug)]
pub struct Record {
    /// Its name in lower case.
    pub name: String,
    /// The types of all values. Those of inner records are a part of them.
    pub kinds: Vec<Kind>,
    /// Its parts by name: where they begin, and what they are.
    pub fields: BTreeMap<String, (u32, Shape)>,
}

/// What others know of a procedure.
#[derive(Clone, Debug)]
pub struct Signature {
    /// The parameters.
    pub parameters: Vec<Parameter>,
    /// The type of the result if it is a function.
    pub result: Option<Kind>,
}

/// What others know of a parameter.
#[derive(Clone, Copy, Debug)]
pub struct Parameter {
    /// What it, or each element, consists of.
    pub shape: Shape,
    /// Whether it is an array.
    pub is_array: bool,
    /// Whether it is a copy.
    pub by_value: bool,
}

impl Signature {
    /// How the arguments reach the procedure.
    pub fn passings(&self) -> Vec<Passing> {
        let passing = |parameter: &Parameter| match parameter.shape {
            Shape::Plain(kind) if parameter.by_value => Passing::Value(kind),
            Shape::Plain(kind) if !parameter.is_array => Passing::Reference(kind),
            _ => Passing::Compound,
        };

        self.parameters.iter().map(passing).collect()
    }
}

/// The names of a unit.
#[derive(Debug, Default)]
pub struct UnitScope {
    /// Whether it is a form, whose procedures are its own.
    pub is_form: bool,
    /// Variables and constants.
    pub names: BTreeMap<String, Symbol>,
    /// Its own procedures.
    pub procedures: BTreeMap<String, u32>,
    /// Whether all variables have to be declared.
    pub explicit: bool,
    /// The first index of arrays that do not tell it.
    pub base: i32,
    /// See [`syntax::Unit::defaults`](crate::syntax::Unit::defaults).
    pub defaults: Vec<(char, char, Kind)>,
}

impl UnitScope {
    /// Without any names.
    pub fn new(is_form: bool) -> Self {
        Self {
            is_form,
            ..Self::default()
        }
    }
}

/// The names of a procedure, and what is not finished yet.
#[derive(Debug, Default)]
pub struct Scope {
    /// Variables and constants.
    pub names: BTreeMap<String, Symbol>,
    /// Types of its variables.
    pub cells: Vec<Kind>,
    /// Its arrays.
    pub arrays: Vec<ArrayPlan>,
    /// How many of the parameters are references.
    pub references: u32,
    /// Which variable is the result.
    pub result: Option<u32>,
    /// Whether it is a function.
    pub is_function: bool,
    /// The operations that labels stand for.
    pub labels: BTreeMap<String, u32>,
    /// Jumps to labels: the operation, the name, and where it is in the text.
    pub jumps: Vec<(usize, String, Position)>,
    /// Jumps to the end of the procedure.
    pub exits: Vec<usize>,
    /// The loops around the current statement, with the jumps that leave them.
    pub loops: Vec<(Exit, Vec<usize>)>,
}
