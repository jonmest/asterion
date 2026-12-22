//! The code in the documents for people who write programs. Each block marked `ml` compiles, and does
//! what the text beside it says (GRD-19). What a reader does not see is in a comment above a block:
//!
//! - `<!-- file: path -->`: the block is this file, and `<!-- from: path -->`: a part of it.
//!   `cargo xtask check` compares them, and the tests of that file run it.
//! - `<!-- goes on -->`: the block goes on from the block before it.
//! - `<!-- with`, lines of code, and `-->`: code that the block needs and does not show.
//! - `<!-- not run -->`: the block needs the network or the user, so it is only compiled.
//! - `<!-- warns -->`: the compiler warns about the block, as the text says.
//! - `<!-- wrong: TYP-15 -->`: the block has a mistake against this rule. A block of text after it
//!   that begins with `error` shows the message.
//! - `<!-- in: path -->` above a block of text: what the commands in it write in this folder of the
//!   repository, and `<!-- in: path, typing: 84.50|4 -->` with what the user types.

mod blocks;
mod checks;
mod programs;
mod sessions;
