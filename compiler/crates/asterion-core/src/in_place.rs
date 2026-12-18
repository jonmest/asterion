//! Lets a target change an array in place where nobody can tell the difference (EXP-07).
//!
//! `items = items.push(x)` and `items[i] = x` give a variable a new array. Copying the old one each
//! time makes a loop take time that grows with the square of the length. The new array can be the
//! old one, changed, if nothing else can reach the old one. Whether that is so is checked while the
//! program runs: the target marks an array that only one variable can reach, and changes only such
//! an array in place. This finds the variables where the mark can be trusted, and the code that
//! keeps it right:
//! - The variable is `mut` and holds an array, and no closure, clause of a handler, or deferred
//!   code uses it. So only the code around it reads and changes it, one step after another, and a
//!   call can neither read nor change it.
//! - A change reads the old array straight from the variable, and no other change of the variable
//!   is inside of it. The changes are [`BuiltIn::ArrayPushOwned`] and the others like it.
//! - Every other read gives the array to someone else, so it goes through
//!   [`BuiltIn::ArrayShare`], which takes the mark away. Reading an element or the length keeps
//!   nothing, so it does not.

mod library;
mod tree;
mod variables;
