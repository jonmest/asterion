//! Things that a program has opened: databases, transactions, the rows of statements, and what other
//! programs send. A record of the program has the number of one, and a `Held` that has it.

use std::sync::Arc;

use asterion_runtime_io::handles::{self, HasHandle, Opened};
use asterion_runtime_values::values;

/// A new record of the program for something that was opened, with its number, the `Held` that has it, and `more`, which
/// are numbers.
pub fn keep<T: HasHandle + ?Sized>(open: Arc<T>, more: &[u64]) -> u64 {
    let Opened { number, held } = handles::opened(open);
    let mut fields = vec![number, held];
    fields.extend_from_slice(more);
    values::fields(0, &fields, 0b10)
}
