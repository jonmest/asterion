//! The effects of the system that need no reactor: the clock, arguments and environment variables,
//! standard input, random bytes, cryptography, and time zones.

pub mod clock;
pub mod crypto;
pub mod env;
pub mod input;
pub mod random;
pub mod zones;
