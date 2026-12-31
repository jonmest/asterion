//! The table of the functions of the runtime library, in the order that the compiled code expects.

use asterion_abi::{RuntimeFunction, with_runtime_functions};
use asterion_runtime_objects::entry;
use asterion_runtime_objects::pair::Pair;

use crate::exports;

/// The type of what a function of the table gives back.
macro_rules! result {
    (Nothing) => {
        ()
    };
    (Word) => {
        u64
    };
    (Lent) => {
        u64
    };
    (Pair) => {
        Pair
    };
    (Panic) => {
        u64
    };
}

/// The type of a function of the table.
macro_rules! signature {
    ($returns:ident; $($parameter:ident)*) => {
        extern "C" fn($($parameter: u64),*) -> result!($returns)
    };
}

/// Declares the table, with one field of the right type for each function, so that a function
/// with another signature does not compile.
macro_rules! table {
    ($($(#[$meta:meta])* fn $name:ident($($parameter:ident),*) -> $returns:ident = $variant:ident;)*) => {
        /// The addresses of the functions, which the loader copies into the image.
        #[repr(C)]
        pub(crate) struct Table {
            $($name: signature!($returns; $($parameter)*),)*
        }

        /// The table: an entry for each function, so that every call from the program is noted.
        pub(crate) static TABLE: Table = Table {
            $($name: entry!(
                exports::$name,
                ($($parameter),*),
                result!($returns),
                RuntimeFunction::$variant.needs_room()
            ),)*
        };
    };
}

with_runtime_functions!(table);
