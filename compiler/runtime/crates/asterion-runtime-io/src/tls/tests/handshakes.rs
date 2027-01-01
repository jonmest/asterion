//! Whole handshakes in memory: with and without the mix on the other side, with a second question,
//! and with a side that sends a broken part.

use std::sync::Arc;

use rustls::crypto::{
    ActiveKeyExchange, CompletedKeyExchange, CryptoProvider, SharedSecret, SupportedKxGroup, ring,
};
use rustls::ffdhe_groups::FfdheGroup;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use rustls::version::{TLS12, TLS13};
use rustls::{
    AlertDescription, ClientConfig, ClientConnection, Error, HandshakeKind, NamedGroup,
    RootCertStore, ServerConfig, ServerConnection, SupportedProtocolVersion,
};

use crate::tls;
use crate::tls::mixed::{Mixed, REFUSED};

/// A file of the certificates of the tests of `asterion-cli`.
macro_rules! file {
    ($name:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../crates/asterion-cli/tests/it/files/conformance/certificates/",
            $name
        ))
    };
}

const BOTH: &[&SupportedProtocolVersion] = &[&TLS12, &TLS13];

/// The cryptography of a side that knows only these key exchanges.
fn only(groups: &[&'static dyn SupportedKxGroup]) -> Arc<CryptoProvider> {
    let mut provider = ring::default_provider();
    provider.kx_groups = groups.to_vec();
    Arc::new(provider)
}

fn client(
    provider: Arc<CryptoProvider>,
    versions: &[&'static SupportedProtocolVersion],
) -> Arc<ClientConfig> {
    let mut roots = RootCertStore::empty();
    roots.add_parsable_certificates(CertificateDer::from_pem_slice(file!("root.pem")));
    let builder = ClientConfig::builder_with_provider(provider);
    let builder = builder.with_protocol_versions(versions).unwrap();
    Arc::new(builder.with_root_certificates(roots).with_no_client_auth())
}

fn server(
    provider: Arc<CryptoProvider>,
    versions: &[&'static SupportedProtocolVersion],
) -> Arc<ServerConfig> {
    let chain = CertificateDer::from_pem_slice(file!("localhost.pem")).unwrap();
    let key = PrivateKeyDer::from_pem_slice(file!("key.pem")).unwrap();
    let builder = ServerConfig::builder_with_provider(provider);
    let builder = builder.with_protocol_versions(versions).unwrap();
    let config = builder.with_no_client_auth();
    Arc::new(config.with_single_cert(vec![chain], key).unwrap())
}

/// Two sides of one connection.
struct Pair {
    client: ClientConnection,
    server: ServerConnection,
}

/// Why a handshake ended, on each side.
#[derive(Debug, PartialEq)]
struct Ended {
    client: Option<Error>,
    server: Option<Error>,
}

impl Pair {
    fn new(client: &Arc<ClientConfig>, server: &Arc<ServerConfig>) -> Pair {
        let name = ServerName::try_from("localhost").unwrap();
        Pair {
            client: ClientConnection::new(Arc::clone(client), name).unwrap(),
            server: ServerConnection::new(Arc::clone(server)).unwrap(),
        }
    }

    /// Brings what each side writes to the other one until both have nothing left to say.
    fn talk(&mut self) -> Ended {
        let mut ended = Ended {
            client: None,
            server: None,
        };
        loop {
            let (mut to_server, mut to_client) = (Vec::new(), Vec::new());
            while self.client.wants_write() {
                self.client.write_tls(&mut to_server).unwrap();
            }
            let mut arrived = to_server.as_slice();
            while !arrived.is_empty() && ended.server.is_none() {
                self.server.read_tls(&mut arrived).unwrap();
                ended.server = self.server.process_new_packets().err();
            }
            while self.server.wants_write() {
                self.server.write_tls(&mut to_client).unwrap();
            }
            let mut arrived = to_client.as_slice();
            while !arrived.is_empty() && ended.client.is_none() {
                self.client.read_tls(&mut arrived).unwrap();
                ended.client = self.client.process_new_packets().err();
            }
            if to_server.is_empty() && to_client.is_empty() {
                return ended;
            }
        }
    }

    /// The key exchange that both used, and whether the server asked a second time.
    fn agreed(&mut self) -> (NamedGroup, bool) {
        let ended = self.talk();
        assert_eq!((ended.client, ended.server), (None, None));
        let used = self.client.negotiated_key_exchange_group().unwrap().name();
        let by_server = self.server.negotiated_key_exchange_group().unwrap().name();
        assert_eq!(used, by_server);
        let kind = self.client.handshake_kind();
        let again = kind == Some(HandshakeKind::FullWithHelloRetryRequest);
        (used, again)
    }
}

// [PRG-16]
#[test]
fn the_cryptography_of_the_program_is_made_once() {
    assert!(Arc::ptr_eq(&tls::provider(), &tls::provider()));
}

// [PRG-16], [PRG-18]
#[test]
fn two_programs_use_the_mix_without_a_second_question() {
    let (client, server) = (client(tls::provider(), BOTH), server(tls::provider(), BOTH));
    // The second connection goes on with what the first one agreed on, with new keys.
    for _ in 0..2 {
        let used = Pair::new(&client, &server).agreed();
        assert_eq!(used, (NamedGroup::X25519MLKEM768, false));
    }
}

// [PRG-16], [PRG-18]
#[test]
fn a_side_that_does_not_know_the_mix_gets_x25519_without_a_second_question() {
    let old = || only(&[ring::kx_group::X25519, ring::kx_group::SECP256R1]);
    let new = tls::provider;
    let used = Pair::new(&client(new(), BOTH), &server(old(), BOTH)).agreed();
    assert_eq!(used, (NamedGroup::X25519, false));
    let used = Pair::new(&client(old(), BOTH), &server(new(), BOTH)).agreed();
    assert_eq!(used, (NamedGroup::X25519, false));
}

// [PRG-16], [PRG-18]
#[test]
fn tls_1_2_goes_on_with_x25519() {
    let new = tls::provider;
    let used = Pair::new(&client(new(), BOTH), &server(new(), &[&TLS12])).agreed();
    assert_eq!(used, (NamedGroup::X25519, false));
    let used = Pair::new(&client(new(), &[&TLS12]), &server(new(), BOTH)).agreed();
    assert_eq!(used, (NamedGroup::X25519, false));
}

// [PRG-16]
#[test]
fn a_server_that_knows_only_another_curve_asks_for_it() {
    let client = client(tls::provider(), BOTH);
    let server = server(only(&[ring::kx_group::SECP256R1]), BOTH);
    let used = Pair::new(&client, &server).agreed();
    assert_eq!(used, (NamedGroup::secp256r1, true));
    // The client remembers it.
    let used = Pair::new(&client, &server).agreed();
    assert_eq!(used, (NamedGroup::secp256r1, false));
}

// [PRG-16], [PRG-18]
#[test]
fn a_server_asks_for_the_mix_when_the_client_knows_it_and_sent_only_x25519() {
    let client = client(tls::provider(), BOTH);
    let old = server(only(&[ring::kx_group::X25519]), BOTH);
    let used = Pair::new(&client, &old).agreed();
    assert_eq!(used, (NamedGroup::X25519, false));
    // The client remembers X25519 for this name, and the server knows the mix now.
    let new = server(tls::provider(), BOTH);
    let used = Pair::new(&client, &new).agreed();
    assert_eq!(used, (NamedGroup::X25519MLKEM768, true));
}

/// How a side that is not honest breaks its part.
#[derive(Debug, Clone, Copy)]
enum Broken {
    Short,
    Long,
    /// A key of ML-KEM whose numbers are too large. As the answer of a server it is one like others.
    TooLarge,
    /// A key of X25519 for which the secret is only zeros.
    Zeros,
}

impl Broken {
    fn applied(self, share: &[u8]) -> Vec<u8> {
        let mut share = share.to_vec();
        let length = share.len();
        match self {
            Broken::Short => share.truncate(length - 1),
            Broken::Long => share.push(0),
            Broken::TooLarge => share[..1000].fill(0xff),
            Broken::Zeros => share[length - 32..].fill(0),
        }
        share
    }
}

/// The mix with a broken part.
#[derive(Debug)]
struct Dishonest(Broken);

struct Active {
    share: Vec<u8>,
}

impl SupportedKxGroup for Dishonest {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        let share = self.0.applied(Mixed.start()?.pub_key());
        Ok(Box::new(Active { share }))
    }

    fn start_and_complete(&self, share: &[u8]) -> Result<CompletedKeyExchange, Error> {
        let mut completed = Mixed.start_and_complete(share)?;
        completed.pub_key = self.0.applied(&completed.pub_key);
        Ok(completed)
    }

    fn ffdhe_group(&self) -> Option<FfdheGroup<'static>> {
        None
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }
}

impl ActiveKeyExchange for Active {
    fn complete(self: Box<Self>, _share: &[u8]) -> Result<SharedSecret, Error> {
        Ok(SharedSecret::from(vec![0; 64]))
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

/// What the side with the broken part hears.
const ILLEGAL: Error = Error::AlertReceived(AlertDescription::IllegalParameter);

fn dishonest(broken: Broken) -> Arc<CryptoProvider> {
    only(&[Box::leak(Box::new(Dishonest(broken)))])
}

// [PRG-16], [PRG-18]
#[test]
fn a_broken_part_ends_the_connection_with_an_alert() {
    for broken in [Broken::Short, Broken::Long, Broken::Zeros] {
        let honest = server(tls::provider(), BOTH);
        let ended = Pair::new(&client(dishonest(broken), &[&TLS13]), &honest).talk();
        let expected = Ended {
            client: Some(ILLEGAL),
            server: Some(REFUSED),
        };
        assert_eq!(ended, expected, "{broken:?}");
        let honest = client(tls::provider(), BOTH);
        let ended = Pair::new(&honest, &server(dishonest(broken), &[&TLS13])).talk();
        let expected = Ended {
            client: Some(REFUSED),
            server: Some(ILLEGAL),
        };
        assert_eq!(ended, expected, "{broken:?}");
    }
}

// [PRG-18]
#[test]
fn a_key_with_numbers_that_are_too_large_ends_the_connection_with_an_alert() {
    let client = client(dishonest(Broken::TooLarge), &[&TLS13]);
    let ended = Pair::new(&client, &server(tls::provider(), BOTH)).talk();
    let expected = Ended {
        client: Some(ILLEGAL),
        server: Some(REFUSED),
    };
    assert_eq!(ended, expected);
}

// [PRG-16]
#[test]
fn an_answer_that_hides_nothing_ends_the_connection() {
    // The lengths are right, so both sides have a secret, but not the same one.
    let server = server(dishonest(Broken::TooLarge), &[&TLS13]);
    let ended = Pair::new(&client(tls::provider(), BOTH), &server).talk();
    assert_eq!(ended.client, Some(Error::DecryptError));
}
