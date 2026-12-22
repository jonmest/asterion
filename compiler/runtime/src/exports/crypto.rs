//! What compiled code calls for cryptography (PRG-30, PRG-36).

use asterion_runtime_io::machine::crypto;
use asterion_runtime_io::reactor::{self, Waited, Work};
use asterion_runtime_io::results;
use asterion_runtime_objects::pair::Pair;
use asterion_runtime_values::text;

pub(crate) extern "C" fn ast_crypto_digest(algorithm: u64, bytes: u64) -> u64 {
    crypto::digest(algorithm, bytes)
}

pub(crate) extern "C" fn ast_crypto_hmac(algorithm: u64, key: u64, bytes: u64) -> u64 {
    crypto::hmac(algorithm, key, bytes)
}

pub(crate) extern "C" fn ast_crypto_digest_start(algorithm: u64, key: u64, keyed: u64) -> u64 {
    crypto::start(algorithm, key, keyed)
}

pub(crate) extern "C" fn ast_crypto_digest_add(digest: u64, bytes: u64) -> u64 {
    crypto::add(digest, bytes)
}

pub(crate) extern "C" fn ast_crypto_digest_end(digest: u64) -> u64 {
    crypto::end(digest)
}

pub(crate) extern "C" fn ast_crypto_seal(
    algorithm: u64,
    key: u64,
    nonce: u64,
    bound: u64,
    bytes: u64,
) -> u64 {
    crypto::seal(algorithm, key, nonce, bound, bytes)
}

pub(crate) extern "C" fn ast_crypto_open(
    algorithm: u64,
    key: u64,
    nonce: u64,
    bound: u64,
    bytes: u64,
) -> u64 {
    crypto::open(algorithm, key, nonce, bound, bytes)
}

pub(crate) extern "C" fn ast_crypto_public_key(kind: u64, private: u64) -> u64 {
    crypto::public_key(kind, private)
}

pub(crate) extern "C" fn ast_crypto_sign(
    algorithm: u64,
    private: u64,
    public: u64,
    bytes: u64,
) -> u64 {
    crypto::sign(algorithm, private, public, bytes)
}

pub(crate) extern "C" fn ast_crypto_verify(
    algorithm: u64,
    public: u64,
    bytes: u64,
    signature: u64,
) -> u64 {
    u64::from(crypto::verify(algorithm, public, bytes, signature))
}

pub(crate) extern "C" fn ast_crypto_agree(kind: u64, private: u64, public: u64) -> u64 {
    crypto::agree(kind, private, public)
}

pub(crate) extern "C" fn ast_crypto_hkdf(
    algorithm: u64,
    secret: u64,
    salt: u64,
    info: u64,
    length: u64,
) -> u64 {
    crypto::hkdf(algorithm, secret, salt, info, length)
}

pub(crate) extern "C" fn ast_crypto_slow_key(
    algorithm: u64,
    password: u64,
    salt: u64,
    costs: u64,
    length: u64,
) -> Pair {
    let Some(work) = crypto::work(algorithm, password, salt, costs, length) else {
        return Pair {
            value: text::none(),
            status: 0,
        };
    };
    let place = match reactor::wait(Work::Password, crypto::place()) {
        Waited::Done(place) => place,
        Waited::Stopped(stop) => return stop,
    };
    let waited = reactor::wait_blocking(Work::Password, move || {
        let _place = place;
        crypto::derive(&work)
    });
    results::answer(waited, |key| {
        crypto::secret_option(key.as_ref().map(|key| key.as_slice()))
    })
}

pub(crate) extern "C" fn ast_crypto_hide(bytes: u64) -> u64 {
    crypto::hide(bytes)
}

pub(crate) extern "C" fn ast_crypto_same(bytes: u64, others: u64) -> u64 {
    u64::from(crypto::same(bytes, others))
}
