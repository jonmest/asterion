//! What a debugger shows of a program (PRG-76): the files and lines of its functions, their
//! variables, and the types of these. Only a program that is built for a debugger has it.

use std::collections::{BTreeMap, BTreeSet};

use asterion_abi::NumberType;

use crate::tree::{FunctionId, LocalId};

/// The names in a program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    /// The folder that the paths of the files start from.
    pub folder: String,
    /// The types of the variables, and of what is in them. A [`TypeId`] is a position in this list.
    pub types: Vec<NamedType>,
    /// The functions that are code of the program. Those of the standard library have none.
    pub functions: BTreeMap<FunctionId, NamedFunction>,
    /// A function without code that the runtime library calls once a panic is written, so that a
    /// debugger can stop there.
    pub panicked: Option<FunctionId>,
}

impl Names {
    /// The locals of a function that hold a variable.
    #[must_use]
    pub fn variables_of(&self, function: FunctionId) -> BTreeSet<LocalId> {
        let found = self.functions.get(&function);
        let variables = found.map(|found| &found.variables[..]).unwrap_or_default();
        variables.iter().map(|variable| variable.local).collect()
    }
}

/// A type in [`Names`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TypeId(pub u32);

/// A function of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedFunction {
    /// Its name, as a panic lists it.
    pub name: String,
    /// The path of its file.
    pub path: String,
    /// The line that it starts in.
    pub line: u32,
    /// The type of its result, if it is known.
    pub result: Option<TypeId>,
    /// Its variables, in the order in which they get their values.
    pub variables: Vec<Variable>,
}

/// A variable of a function. It is there from where its local gets a value to the end of the block
/// of that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Variable {
    /// Its name.
    pub name: String,
    /// Its type.
    pub ty: TypeId,
    /// The local that holds it.
    pub local: LocalId,
    /// Where its value is.
    pub held: Held,
    /// Whether it is a parameter.
    pub role: Role,
}

/// Where the value of a variable is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Held {
    /// In the local.
    Directly,
    /// In the one field of the object in the local, because closures or clauses share the variable.
    InCell,
}

/// What a variable is to its function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// The caller gives its value.
    Parameter,
    /// The function computes it, or found it outside.
    Inside,
}

/// A type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedType {
    /// Its name, as the program writes it.
    pub name: String,
    /// What its values are.
    pub form: Form,
}

/// What the values of a type are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Form {
    /// A number.
    Number(NumberType),
    /// `true` or `false`.
    Bool,
    /// A Unicode scalar value.
    Char,
    /// `()`.
    Unit,
    /// Text.
    Text,
    /// An array of values of a type.
    Array(TypeId),
    /// A record, or a tuple, whose fields have the names `0`, `1`, and so on.
    Record(Vec<NamedField>),
    /// One of these variants, in the order of the declaration.
    Variants(Vec<NamedVariant>),
    /// The same as another type, under a name of its own.
    Wrapper(TypeId),
    /// A function with the values that it captured.
    Function,
    /// Not known before the program runs, as for a type parameter.
    Unknown,
}

/// A variant of a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedVariant {
    /// Its name.
    pub name: String,
    /// What it holds. Fields without a name are called `0`, `1`, and so on.
    pub fields: Vec<NamedField>,
}

/// A field, whose position in this list is that in the object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedField {
    /// Its name.
    pub name: String,
    /// Its type.
    pub ty: TypeId,
}
