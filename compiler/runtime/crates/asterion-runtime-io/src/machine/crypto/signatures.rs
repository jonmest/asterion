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
            (None, Some(padding)) => sign_rsa(padding, &private, &of),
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

fn sign_rsa(padding: &'static dyn RsaEncoding, private: &[u8], of: &[u8]) -> Option<Vec<u8>> {
    let key = rsa::KeyPair::from_der(private).ok()?;
    let mut made = vec![0; key.public().modulus_len()];
    key.sign(padding, &SystemRandom::new(), of, &mut made)
        .ok()?;
    Some(made)
}

/// Whether `made` is a signature of the bytes `of` with the private key of `public`.
#[must_use]
pub fn verify(algorithm: u64, public: u64, of: u64, made: u64) -> bool {
    let algorithm: &dyn VerificationAlgorithm = match text::bytes(algorithm) {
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
    UnparsedPublicKey::new(algorithm, bytes::to_vec(public))
        .verify(&bytes::to_vec(of), &bytes::to_vec(made))
        .is_ok()
}
