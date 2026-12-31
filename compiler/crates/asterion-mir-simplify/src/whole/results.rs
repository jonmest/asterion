//! Gives back the parts of an object in its place, where a function always makes one.
//!
//! A function that gives back a pair, a record, or an `Option` makes an object, and most callers open it at once. If every
//! `Return` of a function gives an object that was made right there, the function gives back the variant and the fields
//! instead, as words of their own (`Statement::Further`). A caller makes the object again from the words. Where it only
//! opens it, the object is then taken apart like every other one that never leaves its function (`passes/scalars.rs`), and
//! nothing is made at all.
//!
//! # When this is right
//!
//! - All calls name the function. Nobody has its address, and the runtime library does not call it.
//! - Every object that it gives back is made in the function, is a part of the program, or comes from another such
//!   function. So the function knows the variant and the fields. An object never changes, so its fields are as good as it.
//!
//! It is only worth it if some caller opens the object or gives it on. Otherwise the object is just made elsewhere.

mod change;
mod direct;
mod find;
mod layout;
mod made;
mod open;
mod origins;
mod useful;

pub(crate) use change::give_parts;
