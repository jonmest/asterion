//! The type of the functions in the list of [`with_runtime_functions`](crate::with_runtime_functions),
//! and what is known of each.

use crate::generated::SHAPES;
use crate::image::{HEADER_SIZE, IMAGE_MAGIC};
use crate::machine::X64_NEEDS;

/// What a function of the runtime library gives back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Returns {
    /// Nothing.
    Nothing,
    /// One word.
    Word,
    /// An object that its first argument is or keeps. It has no reference of its own: the caller has it for as long as
    /// it has the argument.
    Lent,
    /// A value and a stop signal, in two registers.
    Pair,
    /// A panic. Without `catch_panic` around it, it ends the program and never returns. Inside
    /// `catch_panic` it gives back the message, as new text, which the caller passes on with the
    /// stop signal [`PANICKED`](crate::PANICKED) (MOD-30).
    Panic,
}

/// Writes the list as text, for [`FINGERPRINT`].
macro_rules! signatures {
    ($($(#[$meta:meta])* fn $name:ident($($parameter:ident),*) -> $returns:ident = $variant:ident;)*) => {
        concat!($(stringify!($name), "(", $(stringify!($parameter), ",",)* ")", stringify!($returns), ";",)*)
    };
}

/// A number that differs between two versions of what compiled code and the runtime library agree
/// on: the list of the functions with their order, parameters, and results, the types of the library
/// that they take and give, with their fields and variants in order, what compiled code needs of a processor, and the
/// form of the image. The start program has it ([`StartMark`]), so that the compiler can tell whether the
/// runtime library fits, and the trailer of an executable has it as well.
pub const FINGERPRINT: u64 = {
    let functions = fnv(
        FNV_START,
        crate::with_runtime_functions!(signatures).as_bytes(),
    );
    let shapes = fnv(functions, SHAPES.as_bytes());
    let mut needs = shapes;
    let mut left = X64_NEEDS.as_slice();
    while let [first, rest @ ..] = left {
        needs = fnv(needs, first.as_bytes());
        left = rest;
    }
    let form = fnv(needs, &IMAGE_MAGIC.to_le_bytes());
    fnv(form, &HEADER_SIZE.to_le_bytes())
};

/// The number that the hash FNV-1a starts with.
const FNV_START: u64 = 0xcbf2_9ce4_8422_2325;

/// Goes on with the hash FNV-1a from `hash` over `bytes`.
const fn fnv(mut hash: u64, mut bytes: &[u8]) -> u64 {
    while let [first, rest @ ..] = bytes {
        // Widening a byte loses nothing, and `From` cannot be used in a constant.
        hash ^= u64::from_le_bytes([*first, 0, 0, 0, 0, 0, 0, 0]);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
        bytes = rest;
    }
    hash
}

/// How a start program says which compiler it fits: 16 bytes to find it by, and then the
/// [`FINGERPRINT`]. It starts at a multiple of 16 bytes in the file, as in memory.
#[derive(Debug)]
#[repr(C, align(16))]
pub struct StartMark {
    name: [u8; 16],
    fingerprint: [u8; 8],
}

/// The name that a [`StartMark`] starts with.
const MARK_NAME: [u8; 16] = *b"asterion-start:\n";

impl StartMark {
    /// The mark of the start program that is built with this version.
    pub const HERE: StartMark = StartMark {
        name: MARK_NAME,
        fingerprint: FINGERPRINT.to_le_bytes(),
    };

    /// The mark as bytes, which a start program contains.
    #[must_use]
    pub fn bytes(&self) -> Vec<u8> {
        [self.name.as_slice(), self.fingerprint.as_slice()].concat()
    }

    /// The fingerprint in the mark.
    #[must_use]
    pub fn fingerprint(&self) -> u64 {
        u64::from_le_bytes(self.fingerprint)
    }

    /// Whether the start program in `bytes` has the mark of this version.
    #[must_use]
    pub fn is_in(bytes: &[u8]) -> bool {
        let mut left = bytes.chunks_exact(MARK_NAME.len());
        while let Some(chunk) = left.next() {
            if chunk == MARK_NAME && left.clone().next().is_some_and(starts_with_fingerprint) {
                return true;
            }
        }
        false
    }
}

fn starts_with_fingerprint(chunk: &[u8]) -> bool {
    chunk.starts_with(&FINGERPRINT.to_le_bytes())
}

/// Counts names.
macro_rules! count {
    () => { 0usize };
    ($head:ident $($tail:ident)*) => { 1usize + count!($($tail)*) };
}

/// Declares [`RuntimeFunction`] from the list.
macro_rules! declare {
    ($($(#[$meta:meta])* fn $name:ident($($parameter:ident),*) -> $returns:ident = $variant:ident;)*) => {
        /// A function of the runtime library.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum RuntimeFunction {
            $($(#[$meta])* $variant,)*
        }

        impl RuntimeFunction {
            /// All functions, in the order of the table that the code calls them through.
            pub const ALL: &'static [RuntimeFunction] = &[$(RuntimeFunction::$variant,)*];

            /// Its name in the runtime library.
            #[must_use]
            pub fn name(self) -> &'static str {
                match self {
                    $(RuntimeFunction::$variant => stringify!($name),)*
                }
            }

            /// How many words it takes.
            #[must_use]
            pub fn parameters(self) -> usize {
                match self {
                    $(RuntimeFunction::$variant => count!($($parameter)*),)*
                }
            }

            fn parameter_names(self) -> &'static [&'static str] {
                match self {
                    $(RuntimeFunction::$variant => &[$(stringify!($parameter)),*],)*
                }
            }

            /// What it gives back.
            #[must_use]
            pub const fn returns(self) -> Returns {
                match self {
                    $(RuntimeFunction::$variant => Returns::$returns,)*
                }
            }
        }
    };
}

crate::with_runtime_functions!(declare);

/// The names in the list of parameters that always get an object. The test below has all other names: a parameter with one
/// of those can be a number, or nobody has made sure that it is not.
const OBJECTS: [&str; 7] = ["array", "body", "cell", "closure", "map", "object", "text"];

impl RuntimeFunction {
    /// Whether the parameter at a position always gets an object. If not, that says nothing: `value` can be both.
    #[must_use]
    pub fn takes_object(self, position: usize) -> bool {
        let name = self.parameter_names().get(position);
        name.is_some_and(|name| OBJECTS.contains(name))
    }

    /// Whether it gets handlers that it can give to a task: it has a parameter with that name, and does more than look
    /// one up or run code with them right here. Nothing else can make two tasks use one handler.
    #[must_use]
    pub fn hands_on_handlers(self) -> bool {
        let is_here = matches!(self, Self::FiberStart | Self::RestsRun | Self::CatchPanic);
        self.parameter_names().contains(&"handlers") && !self.is_lookup() && !is_here
    }

    /// Its position in the table.
    #[must_use]
    pub fn index(self) -> usize {
        let position = RuntimeFunction::ALL.iter().position(|other| *other == self);
        position.unwrap_or_default()
    }
}

// What each function does with the references that it gets. The pass that adds the counts, the check of MIR, and the
// simplifier all follow this. A wrong line would mislead all three, and none of them would notice. So the tests of the
// runtime library call the functions and compare the counts with what is said here.

/// What a function does with the reference of its first argument. It borrows all others.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum First {
    /// It borrows it, too. If it needs an argument for longer than it runs, it adds a reference by itself.
    Borrowed,
    /// It borrows it, and changes what is in it.
    Changed,
    /// It takes the object over, to change it in place if nobody else has it.
    Taken,
    /// It takes over the value of a stop, whose one reference is in a local without counts.
    Stop,
}

/// Whether code of the program can run while a function of the runtime library does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Runs {
    /// Only the function itself.
    Nothing,
    /// Maybe code of the program: a function that it gets, or that of another task or fiber while it waits. This is
    /// said of each function of which nobody made sure that it is not so.
    Program,
}

impl RuntimeFunction {
    /// What it does with the reference of its first argument.
    #[must_use]
    pub const fn first(self) -> First {
        if matches!(self, Self::DeferLeave | Self::StopReplaced) {
            First::Stop
        } else if self.takes_first() {
            First::Taken
        } else if matches!(self, Self::EmptyPlace | Self::MapTake) {
            First::Changed
        } else {
            First::Borrowed
        }
    }

    const fn takes_first(self) -> bool {
        matches!(
            self,
            Self::ArrayPushOwned
                | Self::ArrayConcatOwned
                | Self::ArrayConcatRangeOwned
                | Self::ArrayWithOwned
                | Self::ArraySliceOwned
                | Self::ArrayTakeOwned
                | Self::ArrayInsertOwned
                | Self::ArrayRemoveOwned
                | Self::ArraySortByOwned
                | Self::ArraySortByKeysOwned
                | Self::ArrayPushOwnedWide
                | Self::ArrayConcatOwnedWide
                | Self::ArrayWithOwnedWide
                | Self::ArraySliceOwnedWide
                | Self::ArrayTakeOwnedWide
                | Self::ArrayInsertOwnedWide
                | Self::ArrayRemoveOwnedWide
                | Self::MapHold
                | Self::MapPutOwned
                | Self::MapWithoutOwned
                | Self::MapWalkOn
                | Self::TextAppendOwned
                | Self::TextAppendJsonEscaped
                | Self::TextAppendI64
                | Self::TextAppendU64
                | Self::TextAppendF64
        )
    }

    /// Whether it gives something that its first argument is or keeps, without a reference to it. It does nothing else.
    #[must_use]
    pub const fn lends(self) -> bool {
        matches!(self.returns(), Returns::Lent)
    }

    /// Whether it only looks a handler up in an object of handlers. It gives the same each time.
    #[must_use]
    pub const fn is_lookup(self) -> bool {
        matches!(
            self,
            Self::Handler | Self::RowHandlers | Self::CalleeHandlers
        )
    }

    /// Whether it only calculates from its arguments and reads the objects that they give, without a call, a lock, a
    /// wait, an allocation, a panic, or a change that another task can see. If the stack ends inside of it, nothing was
    /// begun, so its entry does not ask for room.
    #[must_use]
    pub const fn is_pure(self) -> bool {
        matches!(
            self,
            Self::Rested
                | Self::TextEqual
                | Self::TextCompare
                | Self::TextContains
                | Self::TextStartsWith
                | Self::TextEndsWith
                | Self::TextUnit
                | Self::TextUntil
                | Self::TextStandsAt
                | Self::TextCharCount
                | Self::CharIsLetter
                | Self::IsWholeNumber
                | Self::IsDecimalNumber
                | Self::Fits
                | Self::ReadInteger
                | Self::HashWord
                | Self::HashDouble
                | Self::HashText
                | Self::HashBoth
                | Self::MapHold
                | Self::MapValue
                | Self::MapKey
                | Self::MapNextLeaf
        )
    }

    /// Whether it asks for room on the stack before it begins. A stack that ends inside of a function leaves its locks
    /// taken for ever, and other tasks wait for them. A pure function leaves nothing begun and asks for none. The
    /// functions that make, keep, and free an object, and those that change an array or a map in place, are too short to
    /// ask each time: they take locks only in their rare ways, which ask themselves.
    #[must_use]
    pub const fn needs_room(self) -> bool {
        if self.is_pure() {
            return false;
        }
        let is_short = matches!(
            self,
            Self::Alloc
                | Self::Release
                | Self::Retain
                | Self::Drop
                | Self::RetainShared
                | Self::Share
                | Self::CellSwap
                | Self::CellRead
                | Self::CellReplace
                | Self::CellSwapWord
                | Self::CellReadWord
                | Self::CellReplaceWord
                | Self::MakeStatic
        );
        !is_short && matches!(self.runs(), Runs::Program)
    }

    /// What can run while it does.
    #[must_use]
    pub const fn runs(self) -> Runs {
        match self.first() {
            First::Changed | First::Taken => Runs::Nothing,
            First::Borrowed if self.lends() || matches!(self, Self::ArrayWithRoom) => Runs::Nothing,
            First::Borrowed | First::Stop => Runs::Program,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::{FINGERPRINT, FNV_START, OBJECTS, Returns, RuntimeFunction, StartMark, fnv};

    // [ARC-18]
    #[test]
    fn a_start_program_is_known_by_its_mark() {
        let mut start = vec![1; 4096];
        assert!(!StartMark::is_in(&start));
        start.extend(StartMark::HERE.bytes());
        assert!(!StartMark::is_in(&start), "the file ends in the mark");
        start.extend([0; 100]);
        assert!(StartMark::is_in(&start));
        start[4096 + 16] ^= 1;
        assert!(!StartMark::is_in(&start), "the mark of another version");
    }

    // [ARC-18]
    #[test]
    fn the_fingerprint_is_that_of_the_whole_list() {
        // The example of the authors of FNV.
        assert_eq!(fnv(FNV_START, b"foobar"), 0x8594_4171_f739_67e8);
        assert_eq!(StartMark::HERE.fingerprint(), FINGERPRINT);
    }

    /// The names of parameters that can get a number, at least sometimes, or of which nobody made sure.
    const OTHERS: &[&str] = &[
        "added",
        "address",
        "after",
        "algorithm",
        "arrival",
        "at",
        "base",
        "before",
        "between",
        "bits",
        "bound",
        "by",
        "bytes",
        "call",
        "capacity",
        "certificates",
        "changed",
        "channel",
        "characters",
        "clause",
        "client",
        "code",
        "columns",
        "command",
        "connection",
        "connections",
        "costs",
        "count",
        "depth",
        "descending",
        "digest",
        "digits",
        "encoding",
        "end",
        "errors",
        "fiber",
        "fifth",
        "file",
        "fill",
        "first",
        "for_url",
        "fourth",
        "from",
        "group",
        "handler",
        "handlers",
        "headers",
        "how",
        "inbox",
        "incoming",
        "info",
        "is_endless",
        "is_lasting",
        "is_small",
        "isolation",
        "item",
        "json",
        "keep_dates",
        "key",
        "keys",
        "kind",
        "kinds",
        "last",
        "leave_out",
        "left",
        "length",
        "level",
        "link",
        "links",
        "list",
        "listener",
        "listening",
        "lock",
        "login",
        "marks",
        "member",
        "membership",
        "message",
        "messages",
        "method",
        "micros",
        "migrations",
        "millis",
        "mode",
        "more",
        "most",
        "name",
        "negative",
        "nonce",
        "notice",
        "notices",
        "number",
        "objects",
        "one",
        "order",
        "other",
        "others",
        "out",
        "outgoing",
        "packs",
        "part",
        "parts",
        "password",
        "path",
        "pattern",
        "permissions",
        "place",
        "places",
        "plus",
        "point",
        "pool",
        "position",
        "power",
        "private",
        "process",
        "public",
        "publisher",
        "query",
        "read",
        "read_only",
        "reader",
        "readers",
        "request",
        "response",
        "rests",
        "right",
        "rows",
        "salt",
        "scope",
        "second",
        "seconds",
        "secret",
        "separator",
        "server",
        "servers",
        "settings",
        "signal",
        "signature",
        "signs",
        "sixth",
        "size",
        "start",
        "status",
        "system",
        "table",
        "task",
        "third",
        "to",
        "topic",
        "trailers",
        "transaction",
        "turn",
        "two",
        "upload",
        "url",
        "user",
        "value",
        "values",
        "wait",
        "walk",
        "watch",
        "within",
        "word",
        "worker",
        "x",
        "y",
    ];

    /// Whoever adds a function with a new name for a parameter has to say whether it always gets an object. The check of
    /// MIR relies on it (ARC-19).
    #[test]
    fn each_name_of_a_parameter_says_whether_it_is_always_an_object() {
        let mut used = BTreeSet::new();
        for function in RuntimeFunction::ALL {
            for name in function.parameter_names() {
                let is_known = OBJECTS.contains(name) != OTHERS.contains(name);
                assert!(
                    is_known,
                    "`{name}` of {} is in no list, or in both",
                    function.name()
                );
                used.insert(*name);
            }
        }
        let known = OBJECTS.iter().chain(OTHERS);
        let gone: Vec<&&str> = known.filter(|name| !used.contains(*name)).collect();
        assert!(
            gone.is_empty(),
            "no function has a parameter with these names: {gone:?}"
        );
    }

    // [EXP-48]
    #[test]
    fn a_pure_function_needs_no_room_for_the_stack() {
        for function in RuntimeFunction::ALL {
            if function.is_pure() {
                assert!(!function.needs_room(), "{}", function.name());
                assert_ne!(function.returns(), Returns::Panic, "{}", function.name());
            }
        }
        for function in [
            RuntimeFunction::Rested,
            RuntimeFunction::TextEqual,
            RuntimeFunction::HashText,
            RuntimeFunction::MapNextLeaf,
        ] {
            assert!(function.is_pure(), "{}", function.name());
            assert!(!function.needs_room(), "{}", function.name());
        }
        for function in [
            RuntimeFunction::TextJoin,
            RuntimeFunction::MapFind,
            RuntimeFunction::ArraySortBy,
            RuntimeFunction::Print,
            RuntimeFunction::Panic,
        ] {
            assert!(!function.is_pure(), "{}", function.name());
        }
        assert!(RuntimeFunction::TextJoin.needs_room());
        assert!(RuntimeFunction::MapFind.needs_room());
    }

    #[test]
    fn functions_know_their_place_and_signature() {
        let join = RuntimeFunction::TextJoin;
        assert_eq!(RuntimeFunction::ALL.get(join.index()), Some(&join));
        assert_eq!(join.name(), "ast_text_join");
        assert_eq!(join.parameters(), 2);
        assert_eq!(join.returns(), Returns::Word);
        let read = RuntimeFunction::CellRead;
        assert!(read.takes_object(0) && !read.takes_object(1));
        assert!(!RuntimeFunction::Alloc.takes_object(0));
        assert_eq!(RuntimeFunction::Panic.returns(), Returns::Panic);
    }
}
