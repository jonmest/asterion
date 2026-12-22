//! The key exchange X25519MLKEM768 of TLS 1.3 (RFC 10024) for rustls: X25519 of `ring` together
//! with ML-KEM-768 (FIPS 203) of `mlkem-native`. Whoever records a connection has to break both to
//! read it, so a quantum computer is not enough. `ring` has no ML-KEM (decision 0067).
//!
//! The client sends a public key of each, and the server answers with a public key of X25519 and
//! with a secret that it hid with the key of ML-KEM. ML-KEM comes first everywhere.

use std::fmt::{self, Debug, Formatter};

use mlkem_native::mlkem768::{self, Ciphertext, PublicKey, SecretKey};
use ring::agreement::{self, EphemeralPrivateKey, UnparsedPublicKey, X25519};
use ring::rand::{SecureRandom, SystemRandom};
use rustls::crypto::{ActiveKeyExchange, CompletedKeyExchange, SharedSecret, SupportedKxGroup};
use rustls::ffdhe_groups::FfdheGroup;
use rustls::{Error, NamedGroup, PeerMisbehaved, ProtocolVersion};
use zeroize::Zeroizing;

/// The size of a public key and of a secret of X25519.
const X25519_BYTES: usize = 32;

/// The problem of a part from the other side that cannot be used. The connection ends with the
/// alert `illegal_parameter`.
pub(super) const REFUSED: Error = Error::PeerMisbehaved(PeerMisbehaved::InvalidKeyShare);

/// The key exchange, for the list of those that rustls offers.
pub(super) static X25519MLKEM768: &dyn SupportedKxGroup = &Mixed;

/// The key exchange.
pub(super) struct Mixed;

impl Debug for Mixed {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        self.name().fmt(formatter)
    }
}

impl SupportedKxGroup for Mixed {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        let seed = random()?;
        Ok(Started::new(new_x25519()?, &seed)?)
    }

    fn start_and_complete(&self, share: &[u8]) -> Result<CompletedKeyExchange, Error> {
        let seed = random()?;
        answer(share, new_x25519()?, &seed)
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }

    fn usable_for_version(&self, version: ProtocolVersion) -> bool {
        version == ProtocolVersion::TLSv1_3
    }
}

/// What a client keeps between its first message and the answer of the server.
pub(super) struct Started {
    x25519: EphemeralPrivateKey,
    x25519_public: agreement::PublicKey,
    mlkem: SecretKey,
    /// Both public keys, as they are sent.
    share: Vec<u8>,
}

impl Started {
    /// The keys of a client: `x25519`, and that of ML-KEM made of the random bytes `seed`.
    pub(super) fn new(
        x25519: EphemeralPrivateKey,
        seed: &[u8; mlkem768::KEYPAIR_COINS_BYTES],
    ) -> Result<Box<Started>, Error> {
        let x25519_public = x25519.compute_public_key().map_err(|_| failed())?;
        let mut started = Box::new(Started {
            x25519,
            x25519_public,
            mlkem: SecretKey::uninit(),
            share: Vec::new(),
        });
        let mut public = PublicKey::uninit();
        // The key is made in its place, so that no copy of it stays behind.
        mlkem768::keypair_derand(seed, &mut public, &mut started.mlkem).map_err(|_| failed())?;
        let mut mlkem_public = [0; mlkem768::PUBLIC_KEY_BYTES];
        public.export(&mut mlkem_public);
        started.share = [&mlkem_public, started.x25519_public.as_ref()].concat();
        Ok(started)
    }
}

impl ActiveKeyExchange for Started {
    fn complete(self: Box<Self>, share: &[u8]) -> Result<SharedSecret, Error> {
        let theirs = Parts::of(share)?;
        let hidden = Ciphertext::try_from(theirs.mlkem).map_err(|_| REFUSED)?;
        let mut mlkem_secret = mlkem768::SharedSecret::uninit();
        // This fails only for a damaged key of our own. If the server hid nothing with our key, the
        // secret is another one than that of the server, as FIPS 203 says, and nobody can go on.
        mlkem768::decapsulate(&self.mlkem, &hidden, &mut mlkem_secret).map_err(|_| failed())?;
        joined(&mlkem_secret, self.x25519, theirs.x25519)
    }

    /// The key of X25519 is sent alone as well, for a server that does not know the mix, so that it
    /// needs no second question.
    fn hybrid_component(&self) -> Option<(NamedGroup, &[u8])> {
        Some((NamedGroup::X25519, self.x25519_public.as_ref()))
    }

    fn complete_hybrid_component(self: Box<Self>, share: &[u8]) -> Result<SharedSecret, Error> {
        agreed(self.x25519, share, |secret| SharedSecret::from(secret))
    }

    fn pub_key(&self) -> &[u8] {
        &self.share
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }
}

/// The answer of a server to the keys of a client: `x25519` is its own key, and `seed` the random
/// bytes of the secret that it hides with the key of ML-KEM.
pub(super) fn answer(
    share: &[u8],
    x25519: EphemeralPrivateKey,
    seed: &[u8; mlkem768::ENCAPSULATION_COINS_BYTES],
) -> Result<CompletedKeyExchange, Error> {
    let theirs = Parts::of(share)?;
    let own_public = x25519.compute_public_key().map_err(|_| failed())?;
    let mut public = PublicKey::uninit();
    public.import(theirs.mlkem).map_err(|_| REFUSED)?;
    let mut hidden = Ciphertext::uninit();
    let mut mlkem_secret = mlkem768::SharedSecret::uninit();
    // This also checks the key of the client, as FIPS 203 asks in section 7.2.
    mlkem768::encapsulate_derand(&public, seed, &mut hidden, &mut mlkem_secret)
        .map_err(|_| REFUSED)?;
    Ok(CompletedKeyExchange {
        group: NamedGroup::X25519MLKEM768,
        pub_key: [hidden.as_bytes(), own_public.as_ref()].concat(),
        secret: joined(&mlkem_secret, x25519, theirs.x25519)?,
    })
}

/// What the other side sent. Whoever uses a part checks its length.
struct Parts<'share> {
    mlkem: &'share [u8],
    x25519: &'share [u8],
}

impl Parts<'_> {
    fn of(share: &[u8]) -> Result<Parts<'_>, Error> {
        let (mlkem, x25519) = share.split_last_chunk::<X25519_BYTES>().ok_or(REFUSED)?;
        Ok(Parts { mlkem, x25519 })
    }
}

/// The secret of ML-KEM with that of X25519 after it.
fn joined(
    mlkem_secret: &mlkem768::SharedSecret,
    x25519: EphemeralPrivateKey,
    theirs: &[u8],
) -> Result<SharedSecret, Error> {
    agreed(x25519, theirs, |x25519_secret| {
        // `concat` makes the memory large enough at once, so that no part stays behind when it
        // grows. rustls overwrites it after use.
        SharedSecret::from([mlkem_secret.as_bytes(), x25519_secret].concat())
    })
}

/// What `taken` makes of the secret of X25519. `ring` refuses a key of another length, and a key
/// for which the secret would be only zeros.
fn agreed(
    x25519: EphemeralPrivateKey,
    theirs: &[u8],
    taken: impl FnOnce(&[u8]) -> SharedSecret,
) -> Result<SharedSecret, Error> {
    let theirs = UnparsedPublicKey::new(&X25519, theirs);
    agreement::agree_ephemeral(x25519, &theirs, taken).map_err(|_| REFUSED)
}

fn new_x25519() -> Result<EphemeralPrivateKey, Error> {
    let random = SystemRandom::new();
    EphemeralPrivateKey::generate(&X25519, &random).map_err(|_| Error::FailedToGetRandomBytes)
}

/// Random bytes of the system, which are overwritten after use.
fn random<const LENGTH: usize>() -> Result<Zeroizing<[u8; LENGTH]>, Error> {
    let mut bytes = Zeroizing::new([0; LENGTH]);
    let filled = SystemRandom::new().fill(bytes.as_mut_slice());
    filled.map_err(|_| Error::FailedToGetRandomBytes)?;
    Ok(bytes)
}

/// The problem when something fails that no input of the other side can make fail.
fn failed() -> Error {
    Error::General("the keys of the connection cannot be made".to_owned())
}
