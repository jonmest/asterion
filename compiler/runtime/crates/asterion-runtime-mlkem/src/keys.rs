//! The three functions of mlkem-native that are needed. The types say how large everything is, so
//! that a call cannot give the C code too few bytes. This is the only file with `unsafe`.

use std::ffi::c_int;

use zeroize::Zeroize;

/// The size of a public key.
pub const PUBLIC: usize = 1184;

/// The size of a private key.
pub const PRIVATE: usize = 2400;

/// The size of a hidden secret, which others call a ciphertext.
pub const HIDDEN: usize = 1088;

/// The size of a secret.
pub const SECRET: usize = 32;

/// How many random bytes a pair of keys is made of.
pub const PAIR_SEED: usize = 64;

/// How many random bytes a secret is made of.
pub const SECRET_SEED: usize = 32;

unsafe extern "C" {
    #[link_name = "PQCP_MLKEM_NATIVE_MLKEM768_keypair_derand"]
    fn keypair_derand(
        public: *mut [u8; PUBLIC],
        private: *mut [u8; PRIVATE],
        seed: *const [u8; PAIR_SEED],
    ) -> c_int;

    #[link_name = "PQCP_MLKEM_NATIVE_MLKEM768_enc_derand"]
    fn enc_derand(
        hidden: *mut [u8; HIDDEN],
        secret: *mut [u8; SECRET],
        public: *const [u8; PUBLIC],
        seed: *const [u8; SECRET_SEED],
    ) -> c_int;

    #[link_name = "PQCP_MLKEM_NATIVE_MLKEM768_dec"]
    fn dec(
        secret: *mut [u8; SECRET],
        hidden: *const [u8; HIDDEN],
        private: *const [u8; PRIVATE],
    ) -> c_int;
}

/// Bytes that nobody else may see. They have one place in memory, and are overwritten when they are
/// not needed any more.
pub struct Secret<const LENGTH: usize>(Box<[u8; LENGTH]>);

impl<const LENGTH: usize> Secret<LENGTH> {
    /// Zeros, to be written over.
    fn empty() -> Self {
        Secret(Box::new([0; LENGTH]))
    }

    /// The bytes.
    #[must_use]
    pub fn bytes(&self) -> &[u8; LENGTH] {
        &self.0
    }

    /// The bytes, for a test that puts in others.
    #[cfg(test)]
    pub(crate) fn bytes_mut(&mut self) -> &mut [u8; LENGTH] {
        &mut self.0
    }
}

impl<const LENGTH: usize> Drop for Secret<LENGTH> {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// A private key and its public key.
pub struct Pair {
    /// What `find` needs.
    pub private: Secret<PRIVATE>,
    /// What `hide` needs. Everybody may see it.
    pub public: [u8; PUBLIC],
}

/// A secret, and what tells it to the side with the private key.
pub struct Hidden {
    /// What is sent. Everybody may see it.
    pub hidden: [u8; HIDDEN],
    /// The secret.
    pub secret: Secret<SECRET>,
}

/// The pair of keys that is made of `seed`, which has to be random and secret. `None` if it cannot
/// be made, which does not happen.
#[must_use]
pub fn pair(seed: &[u8; PAIR_SEED]) -> Option<Pair> {
    let mut pair = Pair {
        private: Secret::empty(),
        public: [0; PUBLIC],
    };
    // SAFETY: The types of all three say the sizes that `mlkem_native.h` asks for. The first two are
    // borrowed to be changed, so none of the three has memory in common with another.
    let failed = unsafe { keypair_derand(&raw mut pair.public, &raw mut *pair.private.0, seed) };
    (failed == 0).then_some(pair)
}

/// Makes a secret of `seed`, which has to be random and secret, and hides it with a public key.
/// `None` if a number in the key is too large, which FIPS 203 asks to check in section 7.2.
#[must_use]
pub fn hide(public: &[u8; PUBLIC], seed: &[u8; SECRET_SEED]) -> Option<Hidden> {
    let mut made = Hidden {
        hidden: [0; HIDDEN],
        secret: Secret::empty(),
    };
    // SAFETY: The types of all four say the sizes that `mlkem_native.h` asks for. The first two are
    // our own, so they have no memory in common with another. The last two are only read.
    let failed = unsafe { enc_derand(&raw mut made.hidden, &raw mut *made.secret.0, public, seed) };
    (failed == 0).then_some(made)
}

/// The secret in `hidden`. If nothing was hidden there with the public key of `private`, it is
/// another secret that nobody knows, as FIPS 203 says. `None` if the private key is damaged.
#[must_use]
pub fn find(private: &Secret<PRIVATE>, hidden: &[u8; HIDDEN]) -> Option<Secret<SECRET>> {
    let mut secret = Secret::empty();
    // SAFETY: The types of all three say the sizes that `mlkem_native.h` asks for. The first is our
    // own, so it has no memory in common with another. The last two are only read.
    let failed = unsafe { dec(&raw mut *secret.0, hidden, private.bytes()) };
    (failed == 0).then_some(secret)
}
