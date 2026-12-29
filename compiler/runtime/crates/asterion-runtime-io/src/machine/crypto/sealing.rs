//! Hiding bytes and protecting them from changes with AES-256-GCM, and keys that are made of others
//! with HKDF-SHA-256 (PRG-36).

use asterion_runtime_values::bytes;
use ring::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::hkdf::{HKDF_SHA256, KeyType, Salt};
use zeroize::Zeroizing;

use super::secrets::{option, secret, secret_option};

/// The bytes `clear` hidden, with the 16 bytes that protect them at the end, or `None` if the key
/// or the nonce has the wrong length.
#[must_use]
pub fn seal(with: u64, nonce: u64, bound: u64, clear: u64) -> u64 {
    // The bytes are hidden in place, so no copy of them stays.
    let mut work = bytes::to_vec(clear);
    let sealed = hidden(
        &secret(with),
        &bytes::to_vec(nonce),
        &bytes::to_vec(bound),
        &mut work,
    );
    option(sealed.map(|()| work.as_slice()))
}

/// The bytes that `seal` hid in `sealed`, or `None` if anything is different.
#[must_use]
pub fn open(with: u64, nonce: u64, bound: u64, sealed: u64) -> u64 {
    let mut work = secret(sealed);
    let nonce = bytes::to_vec(nonce);
    secret_option(shown(
        &secret(with),
        &nonce,
        &bytes::to_vec(bound),
        &mut work,
    ))
}

fn key(bytes: &[u8]) -> Option<LessSafeKey> {
    let key = UnboundKey::new(&AES_256_GCM, bytes).ok()?;
    Some(LessSafeKey::new(key))
}

/// Hides the bytes in `work`, and puts the 16 bytes that protect them behind them.
fn hidden(with: &[u8], nonce: &[u8], bound: &[u8], work: &mut Vec<u8>) -> Option<()> {
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let sealed = key(with)?.seal_in_place_append_tag(nonce, Aad::from(bound), work);
    sealed.ok()
}

/// The bytes that `hidden` hid in `work`.
fn shown<'work>(
    with: &[u8],
    nonce: &[u8],
    bound: &[u8],
    work: &'work mut [u8],
) -> Option<&'work [u8]> {
    let nonce = Nonce::try_assume_unique_for_key(nonce).ok()?;
    let opened = key(with)?.open_in_place(nonce, Aad::from(bound), work);
    opened.ok().map(|opened| &*opened)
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
pub fn hkdf(from: u64, salt: u64, info: u64, length: u64) -> u64 {
    let made = usize::try_from(length).ok().and_then(|length| {
        let (salt, info) = (bytes::to_vec(salt), bytes::to_vec(info));
        derived(&secret(from), &salt, &info, length)
    });
    secret_option(made.as_ref().map(|made| made.as_slice()))
}

fn derived(from: &[u8], salt: &[u8], info: &[u8], length: usize) -> Option<Zeroizing<Vec<u8>>> {
    if length == 0 {
        return None;
    }
    let key = Salt::new(HKDF_SHA256, salt).extract(from);
    let info = [info];
    // This refuses a length that is too long, before the memory for it is there.
    let filler = key.expand(&info, Length(length)).ok()?;
    let mut made = Zeroizing::new(vec![0; length]);
    filler.fill(&mut made).ok()?;
    Some(made)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use super::{derived, hidden, shown};

    /// The tests in a file of Project Wycheproof: the texts and numbers of each, with those of the
    /// group around it. The file has one of them in each line.
    fn tests(file: &str) -> Vec<BTreeMap<String, String>> {
        let folder = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../tests/suites/crypto"
        );
        let path = format!("{folder}/wycheproof/testvectors_v1/{file}_test.json");
        let text = fs::read_to_string(path).unwrap();
        let mut found = Vec::new();
        let mut fields = BTreeMap::new();
        for line in text.lines() {
            let Some((name, value)) = line.trim().split_once("\": ") else {
                continue;
            };
            let value = value.trim_end_matches(',').trim_matches('"');
            let name = name.trim_start_matches('"');
            fields.insert(name.to_owned(), value.to_owned());
            // The last one of each test.
            if name == "result" {
                found.push(fields.clone());
            }
        }
        found
    }

    fn bytes(test: &BTreeMap<String, String>, name: &str) -> Vec<u8> {
        let digits = test.get(name).unwrap().as_bytes().chunks(2);
        digits
            .map(|pair| u8::from_str_radix(str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    // [PRG-36]
    #[test]
    fn aes_256_gcm_does_what_project_wycheproof_says() {
        let mut count = 0;
        for test in tests("aes_gcm") {
            let key = bytes(&test, "key");
            if key.len() != 32 {
                continue;
            }
            count += 1;
            let (nonce, bound) = (bytes(&test, "iv"), bytes(&test, "aad"));
            let sealed = [bytes(&test, "ct"), bytes(&test, "tag")].concat();
            let mut work = sealed.clone();
            let opened = shown(&key, &nonce, &bound, &mut work).map(<[u8]>::to_vec);
            // A nonce of another length than 12 bytes is refused, though it is right for others.
            let is_right = test.get("result").unwrap() == "valid" && nonce.len() == 12;
            assert_eq!(opened, is_right.then(|| bytes(&test, "msg")), "{test:?}");

            let mut work = bytes(&test, "msg");
            let made = hidden(&key, &nonce, &bound, &mut work);
            assert_eq!(made.is_some(), nonce.len() == 12, "{test:?}");
            assert!(!is_right || work == sealed, "{test:?}");
        }
        assert!(count > 60, "{count}");
    }

    // [PRG-36]
    #[test]
    fn hkdf_does_what_project_wycheproof_says() {
        let all = tests("hkdf_sha256");
        assert!(all.len() > 80, "{}", all.len());
        for test in all {
            let length = test.get("size").unwrap().parse().unwrap();
            let (salt, info) = (bytes(&test, "salt"), bytes(&test, "info"));
            let made = derived(&bytes(&test, "ikm"), &salt, &info, length);
            let is_right = test.get("result").unwrap() == "valid";
            let right = is_right.then(|| bytes(&test, "okm"));
            assert_eq!(made.map(|made| made.to_vec()), right, "{test:?}");
        }
    }
}
