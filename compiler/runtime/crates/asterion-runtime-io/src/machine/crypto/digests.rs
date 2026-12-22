//! Digests of bytes, with a secret key or without one, at once or in parts (PRG-37).

use std::sync::Arc;

use asterion_abi::{COUNT, Kind, MASK, SHAPE, Shape};
use asterion_runtime_objects::{memory, objects};
use asterion_runtime_panics::failure;
use asterion_runtime_values::{bytes, text};
use ring::{digest, hmac};

use super::secrets::secret;

/// The first word of a digest in parts, which no `Held` and no value of the tasks has.
const DIGEST: u64 = 201;

/// A digest whose bytes come in parts, which never changes: adding a part makes another one.
#[derive(Clone)]
enum Unfinished {
    Plain(digest::Context),
    Keyed(hmac::Context),
}

/// The digest with this name.
fn plain(name: u64) -> &'static digest::Algorithm {
    match text::bytes(name) {
        b"sha1" => &digest::SHA1_FOR_LEGACY_USE_ONLY,
        b"sha256" => &digest::SHA256,
        b"sha384" => &digest::SHA384,
        b"sha512" => &digest::SHA512,
        _ => failure::panic("there is no digest with this name"),
    }
}

/// The digest with a key with this name.
fn keyed(name: u64) -> hmac::Algorithm {
    match text::bytes(name) {
        b"sha1" => hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
        b"sha256" => hmac::HMAC_SHA256,
        b"sha384" => hmac::HMAC_SHA384,
        b"sha512" => hmac::HMAC_SHA512,
        _ => failure::panic("there is no digest with this name"),
    }
}

/// The digest of the bytes `of`, as a new array.
#[must_use]
pub fn digest(name: u64, of: u64) -> u64 {
    bytes::array(digest::digest(plain(name), &bytes::to_vec(of)).as_ref())
}

/// The HMAC of the bytes `of` with the bytes `key`, as a new array.
#[must_use]
pub fn hmac(name: u64, key: u64, of: u64) -> u64 {
    let key = hmac::Key::new(keyed(name), &secret(key));
    bytes::array(hmac::sign(&key, &bytes::to_vec(of)).as_ref())
}

/// A new digest whose bytes come in parts, with the key if `has_key` is not zero.
#[must_use]
pub fn start(name: u64, key: u64, has_key: u64) -> u64 {
    if has_key == 0 {
        return object(Unfinished::Plain(digest::Context::new(plain(name))));
    }
    let key = hmac::Key::new(keyed(name), &secret(key));
    object(Unfinished::Keyed(hmac::Context::with_key(&key)))
}

/// The value of the program for a digest in parts.
fn object(unfinished: Unfinished) -> u64 {
    let object = objects::allocate(40);
    memory::write(object, COUNT, 1);
    let shape = Shape {
        kind: Kind::Native,
        tag: 0,
        fields: 2,
    };
    memory::write(object, SHAPE, shape.word());
    memory::write(object, MASK, 0);
    memory::write(object, objects::field_offset(0), DIGEST);
    let word = memory::arc_word(Arc::new(unfinished));
    memory::write(object, objects::field_offset(1), word);
    object
}

/// The digest in parts that a value of the program holds.
fn held(digest: u64) -> Unfinished {
    Unfinished::clone(&memory::arc_clone(objects::field(digest, 1)))
}

/// A digest that has the bytes `part` as well.
#[must_use]
pub fn add(digest: u64, part: u64) -> u64 {
    let mut unfinished = held(digest);
    let part = bytes::to_vec(part);
    match &mut unfinished {
        Unfinished::Plain(context) => context.update(&part),
        Unfinished::Keyed(context) => context.update(&part),
    }
    object(unfinished)
}

/// The digest of all the bytes that were added, as a new array.
#[must_use]
pub fn end(digest: u64) -> u64 {
    match held(digest) {
        Unfinished::Plain(context) => bytes::array(context.finish().as_ref()),
        Unfinished::Keyed(context) => bytes::array(context.sign().as_ref()),
    }
}

/// Lets go of a digest whose last reference went. It is `false` for another value.
#[must_use]
pub fn freed(object: u64) -> bool {
    if objects::field(object, 0) != DIGEST {
        return false;
    }
    drop(memory::arc_take::<Unfinished>(objects::field(object, 1)));
    true
}
