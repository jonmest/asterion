//! MIR: code in which every intermediate result has a name, evaluation goes from top to bottom, and
//! control flow is structured: `if`, `switch`, `loop`, and blocks with labels, but no free jumps
//! (ARC-11). Every value is one word: a number, or the address of an object.

use asterion_abi::Kind;

use crate::names::Names;
use crate::values::{Taken, Value};

/// A local variable of a function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LocalId(pub u32);

/// A function of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FunctionId(pub u32);

/// An object that is part of the program and never freed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StaticId(pub u32);

/// A value outside of functions, which the program computes once before it starts (PRG-04).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GlobalId(pub u32);

/// What `Break` and `Continue` refer to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LabelId(pub u32);

/// A place in the code of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SiteId(pub u32);

/// A place in the code of the program.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Site {
    /// The function that it is in, as the program names it.
    pub function: String,
    /// The path of the file in its package. Empty for the place of code that makes an object, whose
    /// function is `new` and the type, and which is inside of the place around it.
    pub file: String,
    /// The line.
    pub line: u32,
    /// Whether a panic can list it: whether it is that of a call, or of something else that can
    /// panic (MODE-42).
    pub is_listed: bool,
    /// The call that the function was copied into by the inliner.
    pub inside: Option<SiteId>,
}

/// A whole program.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Program {
    /// All functions. A [`FunctionId`] is a position in this list.
    pub functions: Vec<Function>,
    /// All static objects. A [`StaticId`] is a position in this list.
    pub statics: Vec<Static>,
    /// How many values outside of functions there are.
    pub globals: u32,
    /// The function that computes the values outside of functions.
    pub start: Option<FunctionId>,
    /// `main`, for a program that runs.
    pub main: Option<FunctionId>,
    /// The tests, for a program that is tested.
    pub tests: Vec<Test>,
    /// The places of the code. A [`SiteId`] is a position in this list.
    pub sites: Vec<Site>,
    /// What a debugger shows of it, in a program that is built for one.
    pub names: Option<Names>,
}

impl Program {
    /// Whether the program can make a profile of itself, for which it gets more names (PRG-56,
    /// PRG-57): then the code that makes objects has places of its own, which are in no file.
    #[must_use]
    pub fn is_profiled(&self) -> bool {
        self.sites.iter().any(|site| site.file.is_empty())
    }
}

/// A test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Test {
    /// The name of its module, as text.
    pub module: StaticId,
    /// Its name, as text.
    pub name: StaticId,
    /// Its code.
    pub function: FunctionId,
}

/// An object that is part of the program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Static {
    /// Text.
    Text(String),
    /// An object with fields that are known before the program runs.
    Object {
        /// Its kind: fields or a closure.
        kind: Kind,
        /// The position of its variant.
        tag: u16,
        /// Its fields.
        fields: Vec<StaticField>,
    },
}

/// A field of a static object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticField {
    /// A number.
    Number(u64),
    /// Another static object.
    Static(StaticId),
    /// The address of the code of a function.
    Code(FunctionId),
}

/// How a function is called.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Convention {
    /// By compiled code. It gives back its value and a stop
    /// signal, which is zero unless the code was stopped (ARC-26).
    Code,
    /// By the runtime library, without parameters. It gives back zero, or a value and a stop signal
    /// (`Unwind`).
    Entry,
}

/// A function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Function {
    /// Its name, for people.
    pub name: String,
    /// How it is called.
    pub convention: Convention,
    /// Its parameters. The caller keeps its references to their values, and the function borrows them, but for
    /// those in `taken`.
    pub parameters: Vec<LocalId>,
    /// The parameters whose references the function takes over. Only calls that name the function can know this,
    /// so a function whose address is a value has none.
    pub taken: Taken,
    /// All its locals. A [`LocalId`] is a position in this list.
    pub locals: Vec<Local>,
    /// Its code, which ends with `Return` on every path that does not stop the program.
    pub body: Block,
}

/// A local variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Local {
    /// Its name, for people.
    pub name: String,
    /// Whether it holds objects.
    pub class: Class,
    /// Where the code that computes its value is. The standard library has no places.
    pub site: Option<SiteId>,
    /// Whether it holds the value itself, or a cell.
    pub holds: Holds,
}

/// What the object in a local is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Holds {
    /// A value, which nobody can see change.
    Value,
    /// A cell: an object whose one field is a variable that closures or clauses share. Whoever has it can give the
    /// variable another value at any call.
    Cell,
}

/// Whether a local holds objects, which have reference counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Class {
    /// A number, a `Bool`, a `Char`, or `()`.
    Number,
    /// The address of an object.
    Object,
    /// An object if bit `bit` of the local `types` is set. That local holds a word that says, for
    /// each type parameter of the function, whether its values are objects (TYP-31).
    Unknown {
        /// The local with the bits.
        types: LocalId,
        /// The bit.
        bit: u32,
    },
}

impl Class {
    /// Whether values of the class can be objects.
    #[must_use]
    pub fn is_counted(self) -> bool {
        match self {
            Class::Number => false,
            Class::Object | Class::Unknown { .. } => true,
        }
    }
}

/// Statements that run after each other.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Block(pub Vec<Statement>);

/// A step of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    /// Gives a local its value. Each local gets its value once, except those that `Set` changes.
    Let(LocalId, Value),
    /// Says that a local exists, so that blocks after it can give it its value with `Set`.
    Declare(LocalId),
    /// Gives a local that already exists the value of another, which it takes over.
    Set(LocalId, LocalId),
    /// Gives a value outside of functions its value, which it takes over.
    SetGlobal(GlobalId, LocalId),
    /// Runs one of two blocks. The condition is 0 or 1.
    If {
        /// The condition.
        condition: LocalId,
        /// What runs if it is 1.
        then: Block,
        /// What runs if it is 0.
        otherwise: Block,
    },
    /// Runs the block with the position of the value, or the last block if there is none.
    Switch {
        /// The position.
        value: LocalId,
        /// One block for each position, and the last one for all others.
        cases: Vec<Block>,
    },
    /// Runs a block again and again, until a `Break` leaves it.
    Loop(LabelId, Block),
    /// Runs a block that a `Break` can leave.
    Labeled(LabelId, Block),
    /// Leaves the loop or block with the label.
    Break(LabelId),
    /// Starts the next round of the loop with the label.
    Continue(LabelId),
    /// Ends the function with a value, which it takes over.
    Return(LocalId),
    /// Comes right after the `Let` of a call that can be stopped (ARC-26). If the call gave back a
    /// stop signal, the local of the call gets zero, `value` and `signal` get what the call gave
    /// back, and the block runs, which leaves. `value` is the result of the `handle` that `signal`
    /// names, and the block takes it over.
    Stopped {
        /// The value that the call gave back with the signal.
        value: LocalId,
        /// The signal.
        signal: LocalId,
        /// What runs if the call was stopped.
        then: Block,
    },
    /// Ends the function with a stop signal and a value, which it takes over (ARC-26).
    Unwind {
        /// The result of the `handle` that the signal names.
        value: LocalId,
        /// The signal: never zero.
        signal: LocalId,
    },
    /// Changes a field of an object that only this function and its closures reach: a cell that
    /// holds a variable that can change, which they share. It takes over the new value and lets go
    /// of the old one.
    SetField {
        /// The object.
        object: LocalId,
        /// The position of the field.
        field: u32,
        /// The new value.
        value: LocalId,
    },
    /// Stops the program with a message. The place is where the code is that a panic lists, if it is not that of the
    /// message.
    Panic(LocalId, Option<SiteId>),
    /// Adds a reference to the object in a local.
    Dup(LocalId),
    /// Lets go of a reference to the object in a local.
    Drop(LocalId),
}
