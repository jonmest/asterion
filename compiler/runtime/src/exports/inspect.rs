//! What compiled code calls for `Inspect` of `std/inspect` (PRG-55 to PRG-57).

use asterion_runtime_inspect as inspect;
use asterion_runtime_objects::pair::Pair;

pub(crate) extern "C" fn ast_inspect_tasks() -> u64 {
    inspect::tasks()
}

pub(crate) extern "C" fn ast_inspect_processor(millis: u64) -> Pair {
    inspect::processor(millis)
}

pub(crate) extern "C" fn ast_inspect_memory() -> u64 {
    inspect::memory()
}

pub(crate) extern "C" fn ast_inspect_numbers() -> u64 {
    inspect::numbers(&super::postgres::pools())
}
