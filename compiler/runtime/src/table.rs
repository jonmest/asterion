//! The table of the functions of the runtime library, in the order that the compiled code expects.

use asterion_abi::with_runtime_functions;
use asterion_runtime_objects::pair::Pair;

use crate::exports;

/// The type of a function of the table.
macro_rules! signature {
    (Nothing; $($parameter:ident)*) => { extern "C" fn($($parameter: u64),*) };
    (Word; $($parameter:ident)*) => { extern "C" fn($($parameter: u64),*) -> u64 };
    (Pair; $($parameter:ident)*) => { extern "C" fn($($parameter: u64),*) -> Pair };
    (Panic; $($parameter:ident)*) => { extern "C" fn($($parameter: u64),*) -> u64 };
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

        /// The table.
        pub(crate) static TABLE: Table = Table {
            $($name: exports::$name,)*
        };
    };
}

with_runtime_functions!(table);
