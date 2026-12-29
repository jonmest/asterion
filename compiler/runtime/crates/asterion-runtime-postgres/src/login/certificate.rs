//! The three things that the client has to know of a certificate and that `rustls` does not say:
//! how it was signed, who signed it, and until when it holds. This reads as much of its form (DER)
//! as that needs. The certificate can be anything, as it comes from a server that nobody knows yet.

use ring::digest;

/// An element of DER: its kind, what is in it, and what comes after it.
struct Element<'raw> {
    kind: u8,
    inside: &'raw [u8],
    rest: &'raw [u8],
}

const SEQUENCE: u8 = 0x30;
const SET: u8 = 0x31;
const NAME: u8 = 0x06;
const TIME: u8 = 0x17;
const LONG_TIME: u8 = 0x18;

/// The number that says that a part of the name of a person or machine is its common name.
const COMMON_NAME: &[u8] = &[0x55, 0x04, 0x03];

/// The same for the name of an organization.
const ORGANIZATION: &[u8] = &[0x55, 0x04, 0x0a];

/// The number of RSA with SHA-256 and so on, without its last byte.
const RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1];

/// The same for ECDSA with SHA-1.
const ECDSA_SHA1: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 4, 1];

/// The number of ECDSA with SHA-224 and so on, without its last byte.
const ECDSA: &[u8] = &[0x2a, 0x86, 0x48, 0xce, 0x3d, 4, 3];

fn element(raw: &[u8]) -> Option<Element<'_>> {
    let (&[kind, length], rest) = raw.split_first_chunk()?;
    let (length, rest) = if length < 0x80 {
        (usize::from(length), rest)
    } else {
        let (digits, rest) = rest.split_at_checked(usize::from(length & 0x7f))?;
        if digits.len() > 4 {
            return None;
        }
        let digits = digits.iter();
        let length = digits.fold(0, |length, &digit| length << 8 | usize::from(digit));
        (length, rest)
    };
    let (inside, rest) = rest.split_at_checked(length)?;
    Some(Element { kind, inside, rest })
}

/// What is in an element of this kind.
fn inside(raw: &[u8], kind: u8) -> Option<&[u8]> {
    element(raw)
        .filter(|found| found.kind == kind)
        .map(|found| found.inside)
}

/// The hash of a certificate to which a login is bound (RFC 5929), with the hash of its signature,
/// or `None` for a signature without one of its own, such as Ed25519.
pub(super) fn end_point(certificate: &[u8]) -> Option<Vec<u8>> {
    let whole = inside(certificate, SEQUENCE)?;
    let signature = element(whole)?.rest;
    let name = inside(inside(signature, SEQUENCE)?, NAME)?;
    let (&last, start) = name.split_last()?;
    let algorithm = match (start, last) {
        // MD5 and SHA-1 are replaced by SHA-256, says the RFC.
        (RSA, 4 | 5 | 11) | (ECDSA, 2) => &digest::SHA256,
        (RSA, 12) | (ECDSA, 3) => &digest::SHA384,
        (RSA, 13) | (ECDSA, 4) => &digest::SHA512,
        _ if name == ECDSA_SHA1 => &digest::SHA256,
        _ => return None,
    };
    Some(digest::digest(algorithm, certificate).as_ref().to_vec())
}

/// What stands in a certificate after its number and its algorithm: who signed it, from when to
/// when it holds, and so on.
fn issuer_and_after(certificate: &[u8]) -> Option<&[u8]> {
    let mut rest = inside(inside(certificate, SEQUENCE)?, SEQUENCE)?;
    // The version, which old ones do not have.
    if rest.first() == Some(&0xa0) {
        rest = element(rest)?.rest;
    }
    let number = element(rest)?;
    Some(element(number.rest)?.rest)
}

/// The name of who signed a certificate.
pub(super) fn signer(certificate: &[u8]) -> Option<String> {
    let mut parts = inside(issuer_and_after(certificate)?, SEQUENCE)?;
    let mut found = None;
    while !parts.is_empty() {
        let part = element(parts).filter(|part| part.kind == SET)?;
        let kind = element(inside(part.inside, SEQUENCE)?)?;
        let text = element(kind.rest).map(|text| String::from_utf8_lossy(text.inside).into_owned());
        if kind.inside == COMMON_NAME {
            return text;
        }
        if kind.inside == ORGANIZATION {
            found = text;
        }
        parts = part.rest;
    }
    found
}

/// The first and the last second in which a certificate holds, as `20261223120000Z`.
pub(super) fn times(certificate: &[u8]) -> Option<(String, String)> {
    let after = element(issuer_and_after(certificate)?)?.rest;
    let first = element(inside(after, SEQUENCE)?)?;
    let last = element(first.rest)?;
    Some((time(&first)?, time(&last)?))
}

fn time(element: &Element<'_>) -> Option<String> {
    let text = str::from_utf8(element.inside).ok()?;
    match element.kind {
        // Two digits for the year: 50 to 99 are those of 1950 to 1999.
        TIME if text.starts_with(['5', '6', '7', '8', '9']) => Some(format!("19{text}")),
        TIME => Some(format!("20{text}")),
        LONG_TIME => Some(text.to_owned()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use rustls::pki_types::CertificateDer;
    use rustls::pki_types::pem::PemObject;

    use super::{end_point, signer, times};

    // [PRG-128]
    #[test]
    fn a_certificate_says_who_signed_it_and_how_long_it_holds() {
        let pem = include_bytes!("../tests/server.pem");
        let certificate = CertificateDer::from_pem_slice(pem).unwrap();
        assert_eq!(
            signer(&certificate).as_deref(),
            Some("Asterion test authority")
        );
        let (first, last) = times(&certificate).unwrap();
        assert!(first.len() == 15 && first < last, "{first} {last}");
        assert_eq!(end_point(&certificate).map(|hash| hash.len()), Some(32));
        // A part of it, or with other bytes, is no reason to end the program.
        for end in 0..certificate.len() {
            let part = &certificate[..end];
            assert!(signer(part).is_none() && times(part).is_none() && end_point(part).is_none());
            let mut wrong = certificate.to_vec();
            wrong[end] ^= 0xff;
            drop((signer(&wrong), times(&wrong), end_point(&wrong)));
        }
    }
}
