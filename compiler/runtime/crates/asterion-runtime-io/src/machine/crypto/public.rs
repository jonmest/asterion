//! The public key of a private one (PRG-39).

use asterion_runtime_values::text;
use ring::agreement::{self, EphemeralPrivateKey};
use ring::rsa;
use ring::signature::{Ed25519KeyPair, KeyPair as _, RSA_PKCS1_SHA256};

use super::secrets::{option, secret};
use super::signatures::sign_rsa;

/// The public key of a private key of this kind, or `None` if it is not one.
#[must_use]
pub fn public_key(kind: u64, private: u64) -> u64 {
    let private = secret(private);
    let public = match text::bytes(kind) {
        b"ed25519" => Ed25519KeyPair::from_seed_unchecked(&private)
            .ok()
            .map(|key| key.public_key().as_ref().to_vec()),
        // A damaged number shows only here: `ring` compares what the key made with its public half.
        b"rsa" => rsa::KeyPair::from_der(&private)
            .ok()
            .filter(|key| sign_rsa(&RSA_PKCS1_SHA256, key, b"").is_some())
            .map(|key| key.public().as_ref().to_vec()),
        name => curve(name)
            .and_then(|curve| given(curve, &private))
            .and_then(|key| key.compute_public_key().ok())
            .map(|public| public.as_ref().to_vec()),
    };
    option(public.as_deref())
}

/// The curve with this name.
fn curve(name: &[u8]) -> Option<&'static agreement::Algorithm> {
    match name {
        b"p256" => Some(&agreement::ECDH_P256),
        b"p384" => Some(&agreement::ECDH_P384),
        _ => None,
    }
}

/// A private key that the program has. `ring` makes one only of random bytes, and these are the
/// random bytes that the program made before. It refuses those that are no key of the curve.
#[expect(
    deprecated,
    reason = "ring has no other way to use a private key again, and its version is fixed (decision 0041)"
)]
pub(crate) fn given(
    curve: &'static agreement::Algorithm,
    private: &[u8],
) -> Option<EphemeralPrivateKey> {
    let length = if *curve == agreement::ECDH_P384 {
        48
    } else {
        32
    };
    if private.len() != length {
        return None;
    }
    let bytes = ring::test::rand::FixedSliceRandom { bytes: private };
    EphemeralPrivateKey::generate(curve, &bytes).ok()
}
