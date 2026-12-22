//! The functions of cryptography, which only the native target has (decision 0041).

/// A function of cryptography (PRG-30, PRG-36 to PRG-41). An algorithm is a text such as `sha256`,
/// and keys, messages, and signatures are arrays of bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CryptoOperation {
    /// The digest of bytes.
    Digest,
    /// The digest of bytes with a secret key, HMAC.
    Hmac,
    /// Starts a digest whose bytes come in parts, with a key for HMAC or without one.
    DigestStart,
    /// Such a digest with more bytes.
    DigestAdd,
    /// The end of such a digest.
    DigestEnd,
    /// Hides bytes with a key, and protects them and others from changes.
    Seal,
    /// The bytes that were hidden, if nothing was changed.
    Open,
    /// The public key of a private one, if that is one.
    PublicKey,
    /// The signature of bytes with a private key.
    Sign,
    /// Whether a signature of bytes is that of a public key.
    Verify,
    /// The secret that a private key and the public key of someone else have in common.
    Agree,
    /// Makes keys of a secret, with HKDF.
    Hkdf,
    /// Makes a key of a password, slowly. It waits, so that other tasks run meanwhile.
    SlowKey,
    /// Bytes that are secret: their memory is overwritten when it is freed.
    Hide,
    /// Whether two arrays of bytes are the same, compared in constant time.
    Same,
}

impl CryptoOperation {
    /// All of them.
    pub(super) const ALL: [Self; 15] = [
        Self::Digest,
        Self::Hmac,
        Self::DigestStart,
        Self::DigestAdd,
        Self::DigestEnd,
        Self::Seal,
        Self::Open,
        Self::PublicKey,
        Self::Sign,
        Self::Verify,
        Self::Agree,
        Self::Hkdf,
        Self::SlowKey,
        Self::Hide,
        Self::Same,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Digest => "crypto_digest",
            Self::Hmac => "crypto_hmac",
            Self::DigestStart => "crypto_digest_start",
            Self::DigestAdd => "crypto_digest_add",
            Self::DigestEnd => "crypto_digest_end",
            Self::Seal => "crypto_seal",
            Self::Open => "crypto_open",
            Self::PublicKey => "crypto_public_key",
            Self::Sign => "crypto_sign",
            Self::Verify => "crypto_verify",
            Self::Agree => "crypto_agree",
            Self::Hkdf => "crypto_hkdf",
            Self::SlowKey => "crypto_slow_key",
            Self::Hide => "crypto_hide",
            Self::Same => "crypto_same",
        }
    }
}
