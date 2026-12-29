//! Cryptography (PRG-30, PRG-36, PRG-37, PRG-39): the functions of `ring` and `argon2` on the arrays of
//! programs. An algorithm is named with a text. A function that can refuse its arguments gives back
//! an `Option` and no reason, and the copies that it makes of secrets are overwritten.

mod digests;
mod passwords;
mod public;
mod sealing;
mod secrets;
mod signatures;

pub use digests::{add, digest, end, freed, hmac, start};
pub use passwords::{Place, Work, derive, place, work};
#[cfg(all(test, feature = "tls"))]
pub(crate) use public::given;
pub use public::public_key;
pub use sealing::{hkdf, open, seal};
pub use secrets::{hide, same, secret_option};
pub use signatures::{sign, verify};
