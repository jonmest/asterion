//! Lets a target change an array in place where nobody can tell the difference (EXP-07).
//!
//! `items = items.push(x)` and `items[i] = x` give a variable a new array. Copying the old one each
//! time makes a loop take time that grows with the square of the length. The new array can be the
//! old one, changed, if nothing else can reach the old one. Whether that is so is checked while the
//! program runs: the target marks an array that only one variable can reach, and changes only such
//! an array in place. This finds the variables where the mark can be trusted, and the code that
//! keeps it right:
//! - The variable is `mut` and holds an array. Closures, clauses of handlers, and deferred code
//!   may use it too: they are in the same body, so all reads and changes are known.
//! - A change reads the old array straight from the variable, and nothing between that read and
//!   the change can change the variable. The changes are [`BuiltIn::ArrayPushOwned`] and the others
//!   like it. If only the code of the block changes the variable, that means no change of it is
//!   inside. If clauses change it, also no operation, `resume`, or call with effects. If closures
//!   change it, also no call that can run one of them (`users`).
//! - Every other read gives the array to someone else, so it goes through
//!   [`BuiltIn::ArrayShare`], which takes the mark away. Reading an element or the length keeps
//!   nothing, so it does not, as long as nothing can change the variable during the read.
//! - An array in a field of the record in such a variable is changed in the same way, when a
//!   step gives the variable a new record made from the old one (`records`).
//! - An array in a field of a record that is an element of the array in such a variable is changed
//!   in place while that outer array keeps the mark, when a step puts a record made from the
//!   element back at the same position (`elements`).
//! - `map = map.insert(key, value)` calls a function that changes the map with several built-in ones, so
//!   the code of the function is put into the step first (`inlined`). A map is an array here, as far as
//!   this pass is concerned. `update` also takes the value out of the map of a variable that nothing
//!   shares (`inlined/holds`).
//! - What makes the new value in branches, or by several changes, is written as steps of these forms first
//!   (`branches`, `chains`).
//! - Nothing that can panic or leave a step runs after a change in place in it (`exits`).

mod branches;
mod chains;
mod elements;
mod exits;
mod inlined;
mod library;
mod positions;
mod records;
mod refusals;
mod tree;
mod users;
mod variables;

pub(crate) use branches::{into_branches, new_record};
pub use refusals::{Around, Holds, Natively, Reason, Refusal, Repeat};
pub(crate) use tree::{Reach, children, children_mut, declared_by};
pub use variables::InPlace;
