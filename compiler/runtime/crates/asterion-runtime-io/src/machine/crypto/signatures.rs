//! Signatures (PRG-39). The keys of Ed25519 are their 32 bytes, those of ECDSA the number and the
//! point without a wrapper, and those of RSA the DER of PKCS#1.

use asterion_runtime_values::{bytes, text};
use ring::rand::SystemRandom;
use ring::rsa;
use ring::signature::{self, EcdsaKeyPair, EcdsaSigningAlgorithm, Ed25519KeyPair, RsaEncoding};
use ring::signature::{UnparsedPublicKey, VerificationAlgorithm};

use super::secrets::{option, secret};

/// The signature of the bytes `of` with a private key, or `None` if it is not a key of the
/// algorithm with this name. ECDSA and PSS take random bytes from the system.
#[must_use]
pub fn sign(algorithm: u64, private: u64, public: u64, of: u64) -> u64 {
    let private = secret(private);
    let public = bytes::to_vec(public);
    let of = bytes::to_vec(of);
    let made = match text::bytes(algorithm) {
        b"ed25519" => Ed25519KeyPair::from_seed_and_public_key(&private, &public)
            .ok()
            .map(|key| key.sign(&of).as_ref().to_vec()),
        name => match (elliptic(name), padding(name)) {
            (Some(algorithm), _) => sign_elliptic(algorithm, &private, &public, &of),
            (None, Some(padding)) => rsa::KeyPair::from_der(&private)
                .ok()
                .and_then(|key| sign_rsa(padding, &key, &of)),
            (None, None) => None,
        },
    };
    option(made.as_deref())
}

/// The form of ECDSA with this name.
fn elliptic(name: &[u8]) -> Option<&'static EcdsaSigningAlgorithm> {
    match name {
        b"p256" => Some(&signature::ECDSA_P256_SHA256_FIXED_SIGNING),
        b"p256-der" => Some(&signature::ECDSA_P256_SHA256_ASN1_SIGNING),
        b"p384" => Some(&signature::ECDSA_P384_SHA384_FIXED_SIGNING),
        b"p384-der" => Some(&signature::ECDSA_P384_SHA384_ASN1_SIGNING),
        _ => None,
    }
}

/// The form of RSA with this name.
fn padding(name: &[u8]) -> Option<&'static dyn RsaEncoding> {
    match name {
        b"rsa-pkcs1-sha256" => Some(&signature::RSA_PKCS1_SHA256),
        b"rsa-pkcs1-sha384" => Some(&signature::RSA_PKCS1_SHA384),
        b"rsa-pkcs1-sha512" => Some(&signature::RSA_PKCS1_SHA512),
        b"rsa-pss-sha256" => Some(&signature::RSA_PSS_SHA256),
        b"rsa-pss-sha384" => Some(&signature::RSA_PSS_SHA384),
        b"rsa-pss-sha512" => Some(&signature::RSA_PSS_SHA512),
        _ => None,
    }
}

fn sign_elliptic(
    algorithm: &'static EcdsaSigningAlgorithm,
    private: &[u8],
    public: &[u8],
    of: &[u8],
) -> Option<Vec<u8>> {
    let random = SystemRandom::new();
    let key = EcdsaKeyPair::from_private_key_and_public_key(algorithm, private, public, &random);
    let signature = key.ok()?.sign(&random, of).ok()?;
    Some(signature.as_ref().to_vec())
}

/// A signature with an RSA key, or `None` if its numbers do not belong together.
pub(super) fn sign_rsa(
    padding: &'static dyn RsaEncoding,
    key: &rsa::KeyPair,
    of: &[u8],
) -> Option<Vec<u8>> {
    let mut made = vec![0; key.public().modulus_len()];
    key.sign(padding, &SystemRandom::new(), of, &mut made)
        .ok()?;
    Some(made)
}

/// Whether `made` is a signature of the bytes `of` with the private key of `public`.
#[must_use]
pub fn verify(name: u64, public: u64, of: u64, made: u64) -> bool {
    let algorithm: &dyn VerificationAlgorithm = match text::bytes(name) {
        b"ed25519" => &signature::ED25519,
        b"p256" => &signature::ECDSA_P256_SHA256_FIXED,
        b"p256-der" => &signature::ECDSA_P256_SHA256_ASN1,
        b"p384" => &signature::ECDSA_P384_SHA384_FIXED,
        b"p384-der" => &signature::ECDSA_P384_SHA384_ASN1,
        b"rsa-pkcs1-sha256" => &signature::RSA_PKCS1_2048_8192_SHA256,
        b"rsa-pkcs1-sha384" => &signature::RSA_PKCS1_2048_8192_SHA384,
        b"rsa-pkcs1-sha512" => &signature::RSA_PKCS1_2048_8192_SHA512,
        b"rsa-pss-sha256" => &signature::RSA_PSS_2048_8192_SHA256,
        b"rsa-pss-sha384" => &signature::RSA_PSS_2048_8192_SHA384,
        b"rsa-pss-sha512" => &signature::RSA_PSS_2048_8192_SHA512,
        _ => return false,
    };
    let public = bytes::to_vec(public);
    if text::bytes(name) == b"ed25519" && has_small_order(&public) {
        return false;
    }
    UnparsedPublicKey::new(algorithm, public)
        .verify(&bytes::to_vec(of), &bytes::to_vec(made))
        .is_ok()
}

/// The points of Ed25519 that a few additions bring to zero, in every way to write them, without the
/// highest bit. They have no private key, and one signature is right for many messages.
const SMALL_ORDER: [[u8; 32]; 7] = [
    ends(0x00, 0x00, 0x00),
    ends(0x01, 0x00, 0x00),
    ends(0xec, 0xff, 0x7f),
    ends(0xed, 0xff, 0x7f),
    ends(0xee, 0xff, 0x7f),
    [
        0x26, 0xe8, 0x95, 0x8f, 0xc2, 0xb2, 0x27, 0xb0, 0x45, 0xc3, 0xf4, 0x89, 0xf2, 0xef, 0x98,
        0xf0, 0xd5, 0xdf, 0xac, 0x05, 0xd3, 0xc6, 0x33, 0x39, 0xb1, 0x38, 0x02, 0x88, 0x6d, 0x53,
        0xfc, 0x05,
    ],
    [
        0xc7, 0x17, 0x6a, 0x70, 0x3d, 0x4d, 0xd8, 0x4f, 0xba, 0x3c, 0x0b, 0x76, 0x0d, 0x10, 0x67,
        0x0f, 0x2a, 0x20, 0x53, 0xfa, 0x2c, 0x39, 0xcc, 0xc6, 0x4e, 0xc7, 0xfd, 0x77, 0x92, 0xac,
        0x03, 0x7a,
    ],
];

/// 32 bytes with this first and last one, and all others the same.
const fn ends(first: u8, others: u8, last: u8) -> [u8; 32] {
    let mut all = [others; 32];
    let [start, .., end] = &mut all;
    *start = first;
    *end = last;
    all
}

/// Whether a public key of Ed25519 is one of these points.
fn has_small_order(public: &[u8]) -> bool {
    SMALL_ORDER
        .iter()
        .any(|point| match (point.split_last(), public.split_last()) {
            (Some((last, others)), Some((end, given))) => others == given && *last == end & 0x7f,
            _ => false,
        })
}

#[cfg(test)]
mod tests {
    use asterion_runtime_values::{bytes, text};
    use ring::signature::{self, UnparsedPublicKey};

    use super::{SMALL_ORDER, verify};

    // [PRG-39]
    #[test]
    fn a_key_whose_signature_fits_many_messages_is_right_for_none() {
        // The point zero and the number 0, a signature that needs no private key.
        let mut made = [0_u8; 64];
        if let Some(first) = made.first_mut() {
            *first = 1;
        }
        for point in SMALL_ORDER {
            let raw = UnparsedPublicKey::new(&signature::ED25519, point);
            let mut messages = 0..64_u8;
            assert!(messages.any(|message| raw.verify(&[message], &made).is_ok()));
            for highest in [0, 0x80] {
                let mut key = point;
                if let Some(last) = key.last_mut() {
                    *last |= highest;
                }
                let refused = (0..64_u8).all(|message| {
                    let key = bytes::array(&key);
                    let message = bytes::array(&[message]);
                    !verify(text::new("ed25519"), key, message, bytes::array(&made))
                });
                assert!(refused, "{point:02x?}");
            }
        }
    }
}
