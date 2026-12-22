//! Keys that are made of passwords, slowly (PRG-30).

use std::num::NonZeroU32;
use std::sync::{Condvar, Mutex, PoisonError};
use std::thread;

use argon2::{Algorithm, Argon2, Block, Params, Version};
use asterion_runtime_panics::failure;
use asterion_runtime_values::{arrays, bytes, text};
use ring::pbkdf2;
use zeroize::Zeroizing;

use super::secrets::secret;

/// What a key is made of, without values of the program, so that another thread can make it.
pub struct Work {
    function: Function,
    password: Zeroizing<Vec<u8>>,
    salt: Vec<u8>,
    length: usize,
}

/// The function that makes a key, and how much work it is.
enum Function {
    Pbkdf2(pbkdf2::Algorithm, NonZeroU32),
    Argon2id(Params),
}

/// The work for a key of `length` bytes, or `None` if there is no such function. `costs` is the
/// number of rounds of PBKDF2, or the memory in KiB, the passes, and the lanes of Argon2.
#[must_use]
pub fn work(name: u64, password: u64, salt: u64, costs: u64, length: u64) -> Option<Work> {
    let cost = |position| {
        (position < arrays::length(costs))
            .then(|| arrays::element(costs, position))
            .and_then(|cost| u32::try_from(cost).ok())
    };
    let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
    let argon2id = || {
        let params = Params::new(cost(0)?, cost(1)?, cost(2)?, Some(length)).ok()?;
        Some(Function::Argon2id(params))
    };
    let pbkdf2 = |algorithm| Some(Function::Pbkdf2(algorithm, NonZeroU32::new(cost(0)?)?));
    let function = match text::bytes(name) {
        b"argon2id" => argon2id(),
        b"pbkdf2-sha1" => pbkdf2(pbkdf2::PBKDF2_HMAC_SHA1),
        b"pbkdf2-sha256" => pbkdf2(pbkdf2::PBKDF2_HMAC_SHA256),
        b"pbkdf2-sha384" => pbkdf2(pbkdf2::PBKDF2_HMAC_SHA384),
        b"pbkdf2-sha512" => pbkdf2(pbkdf2::PBKDF2_HMAC_SHA512),
        _ => None,
    }?;
    Some(Work {
        function,
        password: secret(password),
        salt: bytes::to_vec(salt),
        length,
    })
}

/// Makes the key, or gives `None` if the function refuses the salt. It takes long.
#[must_use]
pub fn derive(work: &Work) -> Option<Zeroizing<Vec<u8>>> {
    let mut key = Zeroizing::new(vec![0_u8; work.length]);
    match &work.function {
        Function::Pbkdf2(algorithm, rounds) => {
            pbkdf2::derive(*algorithm, *rounds, &work.salt, &work.password, &mut key);
        }
        Function::Argon2id(params) => {
            let _place = Place::take();
            let mut memory: Vec<Block> = Vec::new();
            if memory.try_reserve_exact(params.block_count()).is_err() {
                failure::panic("there is no memory left to make the key of a password");
            }
            memory.resize(params.block_count(), Block::default());
            Argon2::new(Algorithm::Argon2id, Version::V0x13, params.clone())
                .hash_password_into_with_memory(&work.password, &work.salt, &mut key, &mut memory)
                .ok()?;
        }
    }
    Some(key)
}

/// How many keys of Argon2 are being made. Each needs much memory, so that many people who sign in
/// at once would need all of it: only as many are made at once as there are processors.
static BUSY: Mutex<usize> = Mutex::new(0);

/// Says that a key is made, so that another one can start.
static FREE: Condvar = Condvar::new();

/// The right to make a key of Argon2.
struct Place;

impl Place {
    /// Waits until there is a place.
    fn take() -> Place {
        let places = thread::available_parallelism().map_or(1, usize::from);
        let busy = BUSY.lock().unwrap_or_else(PoisonError::into_inner);
        let mut busy = FREE
            .wait_while(busy, |busy| *busy >= places)
            .unwrap_or_else(PoisonError::into_inner);
        *busy += 1;
        Place
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        *BUSY.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
        FREE.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use asterion_runtime_objects::objects;
    use asterion_runtime_values::{bytes, text};

    use super::{derive, work};

    /// How many bytes the key has that a function makes with these costs and this salt.
    fn length(name: &str, costs: &[u8], salt: &[u8]) -> Option<usize> {
        let arguments = [
            text::new(name),
            bytes::array(b"password"),
            bytes::array(salt),
            bytes::array(costs),
        ];
        let [name, password, salt, costs] = arguments;
        let work = work(name, password, salt, costs, 32);
        for argument in arguments {
            objects::release(argument);
        }
        derive(&work?).map(|key| key.len())
    }

    // [PRG-30]
    #[test]
    fn work_that_a_function_refuses_makes_no_key() {
        assert_eq!(length("argon2id", &[64, 2, 1], b"somesalt"), Some(32));
        assert_eq!(length("argon2id", &[7, 2, 1], b"somesalt"), None);
        assert_eq!(length("argon2id", &[64, 0, 1], b"somesalt"), None);
        assert_eq!(length("argon2id", &[64, 2], b"somesalt"), None);
        assert_eq!(length("argon2id", &[64, 2, 1], b"short"), None);
        assert_eq!(length("pbkdf2-sha512", &[1], b"somesalt"), Some(32));
        assert_eq!(length("pbkdf2-sha512", &[0], b"somesalt"), None);
        assert_eq!(length("md5", &[1], b"somesalt"), None);
    }
}
