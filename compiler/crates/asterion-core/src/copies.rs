//! Makes the functions that have a body in a trait for each type that uses them (TYP-70).
//!
//! Such a function is written once, for any `Self`. If a call knows how its type implements the
//! trait, it gets a copy in which `Self` is that type, one for each implementation. The copy
//! calls the functions of the implementation directly, compares and calculates with numbers as
//! code for this one type does, and goes through an array as a `for` over an array does. A call through
//! a type parameter uses the shared function, as before.
//!
//! Only calls that know the implementation lead to a copy, and a copy belongs to an implementation
//! and not to a type, so `Array[i32]` and `Array[String]` share one. So there are at most as many
//! as functions with a body times implementations.

mod body;
mod closures;
mod made;
mod simple;
mod within;
