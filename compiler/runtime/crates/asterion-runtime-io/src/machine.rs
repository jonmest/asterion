//! The effects of the system that need no reactor: the clock, arguments and environment variables,
//! standard input, random bytes, digests, the keys of passwords, and time zones.

pub mod clock;
pub mod digests;
pub mod env;
pub mod input;
pub mod passwords;
pub mod random;
pub mod zones;
