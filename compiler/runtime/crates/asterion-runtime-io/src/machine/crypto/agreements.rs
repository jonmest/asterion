//! The secret that two keys have in common, public keys, and keys made of a secret (PRG-40).

use asterion_runtime_values::{bytes, text};
use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey};
use ring::hkdf::{self, KeyType};
use ring::rsa;
use ring::signature::{Ed25519KeyPair, KeyPair as _};
use zeroize::Zeroizing;

use super::secrets::{option, secret, secret_option};

/// The public key of a private key of this kind, or `None` if it is not one.
#[must_use]
pub fn public_key(kind: u64, private: u64) -> u64 {
    let private = secret(private);
    let public = match text::bytes(kind) {
        b"ed25519" => Ed25519KeyPair::from_seed_unchecked(&private)
            .ok()
            .map(|key| key.public_key().as_ref().to_vec()),
        b"rsa" => rsa::KeyPair::from_der(&private)
            .ok()
            .map(|key| key.public().as_ref().to_vec()),
        name => curve(name)
            .and_then(|curve| given(curve, &private))
            .and_then(|key| key.compute_public_key().ok())
            .map(|public| public.as_ref().to_vec()),
    };
    option(public.as_deref())
}

/// The secret that a private key and the public key of someone else have in common, or `None` if
/// one of them is not a key of this kind.
#[must_use]
pub fn agree(kind: u64, private: u64, public: u64) -> u64 {
    let agreed = || {
        let curve = curve(text::bytes(kind))?;
        let key = given(curve, &secret(private))?;
        let public = UnparsedPublicKey::new(curve, bytes::to_vec(public));
        let copied = |agreed: &[u8]| Zeroizing::new(agreed.to_vec());
        agreement::agree_ephemeral(key, &public, copied).ok()
    };
    let agreed = agreed();
    secret_option(agreed.as_ref().map(|agreed| agreed.as_slice()))
}

/// The curve with this name.
fn curve(name: &[u8]) -> Option<&'static agreement::Algorithm> {
    match name {
        b"x25519" => Some(&agreement::X25519),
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

/// How many bytes HKDF makes.
struct Length(usize);

impl KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

/// `length` bytes that HKDF (RFC 5869) makes of a secret, or `None` if they are too many or none.
#[must_use]
pub fn hkdf(name: u64, from: u64, salt: u64, info: u64, length: u64) -> u64 {
    let made = || {
        let algorithm = match text::bytes(name) {
            b"sha256" => hkdf::HKDF_SHA256,
            b"sha384" => hkdf::HKDF_SHA384,
            b"sha512" => hkdf::HKDF_SHA512,
            _ => return None,
        };
        let length = usize::try_from(length).ok().filter(|length| *length > 0)?;
        let key = hkdf::Salt::new(algorithm, &bytes::to_vec(salt)).extract(&secret(from));
        let info = bytes::to_vec(info);
        let info = [info.as_slice()];
        // This refuses a length that is too long, before the memory for it is there.
        let filler = key.expand(&info, Length(length)).ok()?;
        let mut made = Zeroizing::new(vec![0; length]);
        filler.fill(&mut made).ok()?;
        Some(made)
    };
    let made = made();
    secret_option(made.as_ref().map(|made| made.as_slice()))
}
