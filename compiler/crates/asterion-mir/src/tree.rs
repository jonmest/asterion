//! MIR: code in which every intermediate result has a name, evaluation goes from top to bottom, and
//! control flow is structured: `if`, `switch`, `loop`, and blocks with labels, but no free jumps
//! (ARC-11). Every value is one word: a number, or the address of an object.

use asterion_abi::{Kind, RESULT_WORDS};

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

/// An effect whose handlers the program has in locals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EffectId(pub u32);

/// A function of a trait, whose callers do not know which implementation they call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct MemberId(pub u32);

/// An effect with its type arguments, such as `State[i32]`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Effect {
    /// Its text, which is the key of its handler in an object of handlers.
    pub key: String,
    /// The position of its declaration among those of the program, which all of its versions share.
    pub declaration: u32,
    /// How many operations it has. As many fields of a handler are their clauses.
    pub operations: u32,
    /// Whether a type parameter is in its text: then it can stand for each version of the effect.
    pub is_open: bool,
}

/// What every implementation of a function of a trait gets besides its own parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Its name, for people.
    pub name: String,
    /// The effects whose handlers come after the object of handlers, in this order.
    pub handlers: Vec<EffectId>,
}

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
    /// The effects that locals have handlers of. An [`EffectId`] is a position in this list.
    pub effects: Vec<Effect>,
    /// The functions of traits that get handlers. A [`MemberId`] is a position in this list.
    pub members: Vec<Member>,
    /// The places of the code. A [`SiteId`] is a position in this list.
    pub sites: Vec<Site>,
    /// What a debugger shows of it, in a program that is built for one.
    pub names: Option<Names>,
}

impl Program {
    /// An effect of the program.
    #[must_use]
    pub fn effect(&self, EffectId(effect): EffectId) -> Option<&Effect> {
        self.effects.get(usize::try_from(effect).ok()?)
    }

    /// Whether a handler of one effect can be where one of the other is needed: they are the same, or versions of the
    /// same effect of which one has a type parameter that can stand for what the other one has.
    #[must_use]
    pub fn is_same_effect(&self, one: EffectId, other: EffectId) -> bool {
        let pair = self.effect(one).zip(self.effect(other));
        pair.is_some_and(|(left, right)| {
            let is_open = left.is_open || right.is_open;
            one == other || is_open && left.declaration == right.declaration
        })
    }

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
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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
    /// An array with elements that are known before the program runs.
    Array {
        /// Its kind: numbers or objects.
        kind: Kind,
        /// Its elements.
        elements: Vec<StaticField>,
    },
}

/// A field of a static object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
    /// By compiled code that finds it in the object of an implementation: like a closure, with the handlers of the
    /// function of the trait after the object of handlers.
    Member(MemberId),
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
    /// The classes of the words that it gives back besides the one of `Return` (`Further`). A class that is known only
    /// at run time names a parameter with the word of types. Only calls that name the function can know of them, so a
    /// function whose address is a value has none.
    pub further: Vec<Class>,
    /// Its code, which ends with `Return` on every path that does not stop the program.
    pub body: Block,
}

impl Function {
    /// Whether it gives back more words than each machine has registers for.
    #[must_use]
    pub fn gives_too_many(&self) -> bool {
        self.further.len() >= RESULT_WORDS
    }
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
    /// The handler of an effect. It lives longer than the code that it handles, so whoever gets it as an argument
    /// has it without a count, and gives it only to other calls, to clauses, and to handlers further in.
    Handler(EffectId),
    /// The closure for a function of a trait, from the object of an implementation.
    Member(MemberId),
    /// An object that the caller keeps until the function ends, or a part of one. So the local has no count and is of the
    /// class of a number, and what is read from the object stays, also when the local gets another one.
    Kept,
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
    /// Comes right before a `Return`: the function also gives back these, which it takes over. There are as many as
    /// `Function::further` says.
    Further(Vec<LocalId>),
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
    /// Tries to put an element into an array at a position that only this function can reach, and says whether it
    /// did. It takes the array over, and gives it back in `result`, changed or not. The runtime library asks the same
    /// question in `Own::at_once`: the count is one, the array is not a part, and nobody took places behind its
    /// elements. `second` is the second word of a wide element, when it is one.
    TrySet {
        /// 1 if it changed the array, otherwise 0.
        changed: LocalId,
        /// The array, which the statement gives back.
        result: LocalId,
        /// The array that it takes over.
        array: LocalId,
        /// The position.
        position: LocalId,
        /// The element, or its first word when it is wide.
        first: LocalId,
        /// The second word of a wide element.
        second: Option<LocalId>,
    },
    /// Tries to add an element at the end of an array that only this function can reach and has room for it, and
    /// says whether it did. It takes the array over, and gives it back in `result`, changed or not. `second` is the
    /// second word of a wide element, when it is one. `objects` says whether a narrow element is an object, as for
    /// `ArrayPushOwned`.
    TryPush {
        /// 1 if it changed the array, otherwise 0.
        changed: LocalId,
        /// The array, which the statement gives back.
        result: LocalId,
        /// The array that it takes over.
        array: LocalId,
        /// The element, or its first word when it is wide.
        first: LocalId,
        /// The second word of a wide element.
        second: Option<LocalId>,
        /// Whether a narrow element is an object.
        objects: Option<LocalId>,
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
