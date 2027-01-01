//! How many instructions a call from compiled code into the runtime library takes, for every function of the table
//! (decision 0127). `border.txt` keeps the numbers, so whoever makes a call longer sees it at once.
//!
//! `just border` compares. It needs the runtime library as people get it, optimized, so an ordinary test run only
//! looks whether each function has a line. The count is that of the usual case (`usual.rs`): a short text, an array
//! with room that nobody else has, a map that has the key.

mod counted;
mod list;
mod steps;
mod usual;
