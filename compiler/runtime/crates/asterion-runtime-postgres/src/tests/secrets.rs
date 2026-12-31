//! Encryption and the login, against a server that a test plays. `real.rs` has the logins that
//! work, for which a server has to know a password.

use std::fs;
use std::io;
use std::mem;
use std::path::PathBuf;
use std::sync::Arc;

use asterion_runtime_database::Problem;
use asterion_runtime_io::tls;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};

use super::actor::{self, Actor, Client, message, run};
use crate::address::Target;

/// The files of the certificates of these tests.
pub(super) fn file(name: &str) -> String {
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/tests");
    folder.join(name).to_str().unwrap().to_owned()
}

/// Agrees to encrypt the connection and does so.
fn encrypts(client: &mut Client) -> io::Result<Option<()>> {
    client.content()?;
    client.say(b"S")?;
    let certificate = fs::read(file("server.pem"))?;
    let certificate = CertificateDer::from_pem_slice(&certificate).unwrap();
    let key = PrivateKeyDer::from_pem_file(file("server.key")).unwrap();
    let provider = tls::provider();
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .unwrap();
    let session = ServerConnection::new(Arc::new(config)).unwrap();
    let plain = mem::replace(&mut client.stream, Box::new(io::Cursor::new(Vec::new())));
    client.stream = Box::new(StreamOwned::new(session, plain));
    Ok(Some(()))
}

/// What becomes of a connection to `server` with this at the end of its address.
fn opened(server: &Actor, host: &str, end: &str) -> Result<(), Problem> {
    let port = server.address.port();
    let target = Target::read(&format!("postgres://ada:secret@{host}:{port}/shop?{end}"))?;
    let pool = actor::pool(actor::settings(target, 1, 5000, 1000))?;
    run(&pool, "select 7 as id", vec![]).map(drop)
}

fn reason(result: Result<(), Problem>) -> String {
    match result {
        Err(Problem::NotConnected(message)) => message,
        other => panic!("{other:?}"),
    }
}

/// A server that encrypts and then wants this.
fn wants(asks: &'static [u8]) -> Actor {
    Actor::with_start(
        encrypts,
        move |client| {
            if asks != [0; 4] {
                client.say(&message(b'R', asks))?;
                client.listen()?;
            }
            client.welcome()
        },
        |client| client.answer().map(drop),
    )
}

// [PRG-128]
#[test]
fn a_certificate_is_checked_against_the_file_of_the_address() {
    let server = wants(&[0; 4]);
    let root = format!("sslmode=verify-full&sslrootcert={}", file("authority.pem"));
    assert_eq!(opened(&server, "localhost", &root), Ok(()));
    // The certificate of the server itself does as well.
    let own = format!("sslrootcert={}", file("server.pem"));
    assert_eq!(opened(&server, "127.0.0.1", &own), Ok(()));
    let other = format!("sslrootcert={}", file("client.pem"));
    let unknown = reason(opened(&server, "localhost", &other));
    let expected = "the certificate of the server is signed by `Asterion test authority`, whom \
                    this system does not know: `sslrootcert=<file>` in the address names a file";
    assert!(unknown.contains(expected), "{unknown}");
    let named = reason(opened(&server, "127.0.0.2", &root));
    assert!(named.contains("127.0.0.2"), "{named}");
    let gone = opened(&server, "localhost", "sslrootcert=/no/such.pem");
    let message = "the file `/no/such.pem` of `sslrootcert` in the address cannot be read as PEM";
    assert_eq!(gone, Err(Problem::BadValue(message.into())));
}

// [PRG-128]
#[test]
fn a_password_goes_only_to_a_server_that_was_checked() {
    let checked = format!("sslrootcert={}", file("authority.pem"));
    for asks in [&[0, 0, 0, 3][..], &[0, 0, 0, 5, 1, 2, 3, 4]] {
        let server = wants(asks);
        assert_eq!(opened(&server, "localhost", &checked), Ok(()));
        let refused = reason(opened(&server, "localhost", "sslmode=no-verify"));
        assert!(
            refused.contains("the server asks for the password as plain text"),
            "{refused}"
        );
    }
    // Without a password at all, there is nothing that somebody could take.
    let server = wants(&[0; 4]);
    assert_eq!(opened(&server, "localhost", "sslmode=no-verify"), Ok(()));
}

// [PRG-128]
#[test]
fn a_login_that_has_to_be_bound_is_nothing_less() {
    let root = file("authority.pem");
    let bound = format!("sslrootcert={root}&channel_binding=require");
    for asks in [&[0; 4][..], &[0, 0, 0, 3], b"\0\0\0\x0aSCRAM-SHA-256\0\0"] {
        let refused = reason(opened(&wants(asks), "localhost", &bound));
        assert!(
            refused.contains("does not support channel binding"),
            "{refused}"
        );
    }
    // A server that does not prove that it knows the password is not the right one.
    let server = wants(b"\0\0\0\x0aSCRAM-SHA-256\0\0");
    let refused = reason(opened(&server, "localhost", &format!("sslrootcert={root}")));
    assert!(refused.contains("did not prove"), "{refused}");
}

// [PRG-28], [PRG-128]
#[test]
fn a_server_without_encryption_is_a_failure_that_says_what_to_do() {
    let server = Actor::with_start(
        |client| {
            client.content()?;
            client.say(b"N")?;
            Ok(None)
        },
        |_| Ok(()),
        |_| Ok(()),
    );
    let refused = reason(opened(&server, "localhost", ""));
    assert!(
        refused.contains("the server does not speak TLS; `?sslmode=disable`"),
        "{refused}"
    );
}
