//! The effects of the system that need no reactor: the clock, arguments and environment variables,
//! standard input, random bytes, and the keys of passwords.

pub mod clock;
pub mod env;
pub mod input;
pub mod passwords;
pub mod random;
