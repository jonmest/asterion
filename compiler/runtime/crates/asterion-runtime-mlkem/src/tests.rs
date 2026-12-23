//! The examples of NIST, and keys that are damaged.

use crate::keys;

fn from_hex(text: &str) -> Vec<u8> {
    let digit = |digit: &u8| u8::try_from(char::from(*digit).to_digit(16).unwrap()).unwrap();
    let digits: Vec<u8> = text.as_bytes().iter().map(digit).collect();
    digits
        .chunks(2)
        .map(|pair| pair[0] * 16 + pair[1])
        .collect()
}

/// The bytes with this name in the examples.
fn example<const LENGTH: usize>(name: &str) -> [u8; LENGTH] {
    let mut lines = include_str!("examples.txt").lines();
    let found = lines.find_map(|line| line.strip_prefix(name)?.strip_prefix(" = "));
    from_hex(found.unwrap()).try_into().unwrap()
}

// [PRG-16]
#[test]
fn keys_and_secrets_are_those_of_the_examples() {
    let pair = keys::pair(&example("pair seed")).unwrap();
    assert_eq!(pair.public, example("pair public"));
    assert_eq!(*pair.private.bytes(), example("pair private"));
    let made = keys::hide(&example("hide public"), &example("hide seed")).unwrap();
    assert_eq!(made.hidden, example("hide hidden"));
    assert_eq!(*made.secret.bytes(), example("hide secret"));
}

// [PRG-16]
#[test]
fn the_private_key_finds_what_was_hidden_and_another_secret_in_anything_else() {
    let pair = keys::pair(&example("pair seed")).unwrap();
    let mut made = keys::hide(&pair.public, &[7; keys::SECRET_SEED]).unwrap();
    let found = keys::find(&pair.private, &made.hidden).unwrap();
    assert_eq!(found.bytes(), made.secret.bytes());
    made.hidden[1087] ^= 1;
    let other = keys::find(&pair.private, &made.hidden).unwrap();
    assert_ne!(other.bytes(), made.secret.bytes());
    let mut private = keys::pair(&example("pair seed")).unwrap().private;
    *private.bytes_mut() = example("find private");
    let found = keys::find(&private, &example("find hidden")).unwrap();
    assert_eq!(*found.bytes(), example("find secret"));
}

// [PRG-16]
#[test]
fn damaged_keys_are_refused() {
    let pair = keys::pair(&example("pair seed")).unwrap();
    let mut public = pair.public;
    // Two numbers of 12 bits, of which the first is 3329. The largest that is allowed is 3328.
    public[..3].copy_from_slice(&[0x01, 0x0d, 0x00]);
    assert!(keys::hide(&public, &[7; keys::SECRET_SEED]).is_none());
    public[..3].copy_from_slice(&[0x00, 0x0d, 0x00]);
    assert!(keys::hide(&public, &[7; keys::SECRET_SEED]).is_some());
    let mut private = pair.private;
    private.bytes_mut()[1152] ^= 1;
    assert!(keys::find(&private, &[0; keys::HIDDEN]).is_none());
}
