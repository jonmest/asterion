//! Cryptography (PRG-30, PRG-36 to PRG-41): the functions of `ring` and `argon2` on the arrays of
//! programs. An algorithm is named with a text. A function that can refuse its arguments gives back
//! an `Option` and no reason, and the copies that it makes of secrets are overwritten.

mod agreements;
mod digests;
mod passwords;
mod sealing;
mod secrets;
mod signatures;

#[cfg(all(test, feature = "tls"))]
pub(crate) use agreements::given;
pub use agreements::{agree, hkdf, public_key};
pub use digests::{add, digest, end, freed, hmac, start};
pub use passwords::{Place, Work, derive, place, work};
pub use sealing::{open, seal};
pub use secrets::{hide, same, secret_option};
pub use signatures::{sign, verify};
