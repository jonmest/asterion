//! Tests of the mix against a known example, and with parts that no honest program sends.

use ring::agreement::{EphemeralPrivateKey, X25519};
use rustls::crypto::{ActiveKeyExchange, CompletedKeyExchange, SupportedKxGroup};
use rustls::{Error, NamedGroup};

use crate::machine::crypto;
use crate::tls::mixed::{self, Mixed, REFUSED, Started};

const MLKEM_PUBLIC: usize = 1184;
const CLIENT_SHARE: usize = 1216;
const SERVER_SHARE: usize = 1120;

/// Keys of X25519 for which the secret of everybody is only zeros: 0, 1, two of order 8, and
/// p - 1, p, and p + 1, as in the list of cr.yp.to/ecdh.html.
const SMALL_ORDER: [&str; 7] = [
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0100000000000000000000000000000000000000000000000000000000000000",
    "e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800",
    "5f9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f1157",
    "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "eeffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
];

fn from_hex(text: &str) -> Vec<u8> {
    let digit = |digit: &u8| u8::try_from(char::from(*digit).to_digit(16).unwrap()).unwrap();
    let digits: Vec<u8> = text.as_bytes().iter().map(digit).collect();
    digits
        .chunks(2)
        .map(|pair| pair[0] * 16 + pair[1])
        .collect()
}

/// The bytes with this name in the example.
fn example(name: &str) -> Vec<u8> {
    let mut lines = include_str!("example.txt").lines();
    let found = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(" = "));
    from_hex(found.unwrap())
}

fn x25519(name: &str) -> EphemeralPrivateKey {
    crypto::given(&X25519, &example(name)).unwrap()
}

/// The client of the example.
fn client() -> Box<Started> {
    let seed = example("client seed").try_into().unwrap();
    Started::new(x25519("client x25519"), &seed).unwrap()
}

/// What the server of the example answers to `share`.
fn answered(share: &[u8]) -> Result<CompletedKeyExchange, Error> {
    let seed = example("server seed").try_into().unwrap();
    mixed::answer(share, x25519("server x25519"), &seed)
}

/// Why the client of the example does not go on with `share`.
fn refused_by_client(share: &[u8]) -> Option<Error> {
    client().complete(share).err()
}

/// Why the server of the example does not go on with `share`.
fn refused_by_server(share: &[u8]) -> Option<Error> {
    answered(share).err()
}

// [PRG-16]
#[test]
fn both_sides_make_the_shares_and_the_secret_of_the_example() {
    let client = client();
    assert_eq!(client.group(), NamedGroup::from(0x11ec));
    assert_eq!(client.pub_key(), example("client share"));
    let server = answered(client.pub_key()).unwrap();
    assert_eq!(server.group, NamedGroup::from(0x11ec));
    assert_eq!(server.pub_key, example("server share"));
    assert_eq!(server.secret.secret_bytes(), example("secret"));
    let secret = client.complete(&server.pub_key).unwrap();
    assert_eq!(secret.secret_bytes(), example("secret"));
}

// [PRG-16]
#[test]
fn the_part_of_x25519_is_offered_and_used_alone() {
    let client = client();
    let share = example("client share");
    let expected = (NamedGroup::X25519, &share[MLKEM_PUBLIC..]);
    assert_eq!(client.hybrid_component(), Some(expected));
    let server = example("server share");
    let secret = client.complete_hybrid_component(&server[SERVER_SHARE - 32..]);
    assert_eq!(secret.unwrap().secret_bytes(), &example("secret")[32..]);
}

// [PRG-16]
#[test]
fn each_connection_has_new_keys() {
    let first = Mixed.start().unwrap();
    let second = Mixed.start().unwrap();
    assert_eq!(first.pub_key().len(), CLIENT_SHARE);
    assert_ne!(first.pub_key()[..32], second.pub_key()[..32]);
    let (one, other) = (first.hybrid_component(), second.hybrid_component());
    assert_ne!(one, other);
    let answers = [(); 2].map(|()| Mixed.start_and_complete(first.pub_key()).unwrap());
    assert_eq!(answers[0].pub_key.len(), SERVER_SHARE);
    assert_ne!(answers[0].pub_key[..32], answers[1].pub_key[..32]);
    assert_ne!(answers[0].pub_key[1088..], answers[1].pub_key[1088..]);
}

// [PRG-16]
#[test]
fn a_share_of_another_length_is_refused() {
    let (client, server) = (example("client share"), example("server share"));
    for length in [0, 1, 31, 32, 33, 1088, 1120, 1184, 1215] {
        assert_eq!(refused_by_server(&client[..length]), Some(REFUSED));
    }
    for length in [0, 1, 31, 32, 33, 1056, 1088, 1119] {
        assert_eq!(refused_by_client(&server[..length]), Some(REFUSED));
    }
    for more in [1, 32, 64, 60_000] {
        let more = vec![7; more];
        let longer = [client.clone(), more.clone()].concat();
        assert_eq!(refused_by_server(&longer), Some(REFUSED));
        let longer = [server.clone(), more].concat();
        assert_eq!(refused_by_client(&longer), Some(REFUSED));
    }
}

// [PRG-16]
#[test]
fn a_key_of_mlkem_with_numbers_that_are_too_large_is_refused() {
    let share = example("client share");
    // Each number has 12 bits, and has to be less than 3329. These places are the first, one in the
    // middle, and the last pair of numbers.
    for place in [0, 576, 1149] {
        let mut broken = share.clone();
        broken[place..place + 3].copy_from_slice(&[0x01, 0x0d, 0x00]);
        assert_eq!(refused_by_server(&broken), Some(REFUSED), "3329 at {place}");
        broken[place..place + 3].copy_from_slice(&[0x00, 0x0d, 0x00]);
        assert_eq!(refused_by_server(&broken), None, "3328 at {place}");
    }
}

// [PRG-16]
#[test]
fn a_key_of_x25519_that_gives_only_zeros_is_refused() {
    for key in SMALL_ORDER.map(from_hex) {
        let mut share = example("client share");
        share[MLKEM_PUBLIC..].copy_from_slice(&key);
        assert_eq!(refused_by_server(&share), Some(REFUSED));
        let mut share = example("server share");
        share[SERVER_SHARE - 32..].copy_from_slice(&key);
        assert_eq!(refused_by_client(&share), Some(REFUSED));
        let alone = client().complete_hybrid_component(&key);
        assert_eq!(alone.err(), Some(REFUSED));
    }
}

// [PRG-16]
#[test]
fn a_changed_answer_gives_another_secret() {
    let secret = example("secret");
    for place in [0, 500, 1087] {
        let mut share = example("server share");
        share[place] ^= 1;
        let other = client().complete(&share).unwrap();
        assert_eq!(other.secret_bytes().len(), 64);
        assert_ne!(other.secret_bytes()[..32], secret[..32]);
        assert_eq!(other.secret_bytes()[32..], secret[32..]);
    }
}
