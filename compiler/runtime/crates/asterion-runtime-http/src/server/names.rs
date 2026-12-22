//! The name in the certificate of a client (PRG-18): the common name of its subject. rustls has
//! checked the certificate before and read its outer form, but does not give out the names.

/// The object identifier of the common name, 2.5.4.3, in DER.
const COMMON_NAME: [u8; 3] = [0x55, 0x04, 0x03];

/// The tag of a sequence, and of an object identifier.
const SEQUENCE: u8 = 0x30;
const IDENTIFIER: u8 = 0x06;

/// The tag of the version, which the first certificates did not have.
const VERSION: u8 = 0xa0;

/// A value in DER: its tag and its content.
struct Value<'der> {
    tag: u8,
    content: &'der [u8],
}

/// Takes the next value off `rest`.
fn next<'der>(rest: &mut &'der [u8]) -> Option<Value<'der>> {
    let (&tag, after) = rest.split_first()?;
    let (&first, after) = after.split_first()?;
    let (length, after) = if first < 0x80 {
        (usize::from(first), after)
    } else {
        let (digits, after) = after.split_at_checked(usize::from(first & 0x7f))?;
        let length = digits.iter().try_fold(0_usize, |length, digit| {
            length.checked_mul(256)?.checked_add(usize::from(*digit))
        });
        (length?, after)
    };
    let (content, after) = after.split_at_checked(length)?;
    *rest = after;
    Some(Value { tag, content })
}

/// Whether `der` is one value from its beginning to its end.
pub(super) fn is_one_value(der: &[u8]) -> bool {
    let mut rest = der;
    next(&mut rest).is_some() && rest.is_empty()
}

/// The content of the next value, which is a sequence.
fn sequence<'der>(rest: &mut &'der [u8]) -> Option<&'der [u8]> {
    next(rest)
        .filter(|found| found.tag == SEQUENCE)
        .map(|found| found.content)
}

/// The first common name of the subject of a certificate in DER, if it has one.
pub(super) fn common_name(certificate: &[u8]) -> Option<String> {
    let mut whole = certificate;
    let mut signed = sequence(&mut whole)?;
    let mut fields = sequence(&mut signed)?;
    if fields.first() == Some(&VERSION) {
        next(&mut fields)?;
    }
    // The number, the algorithm of the signature, the issuer, and the time in which it is valid.
    for _ in 0..4 {
        next(&mut fields)?;
    }
    let mut subject = sequence(&mut fields)?;
    while let Some(set) = next(&mut subject) {
        let mut set = set.content;
        while let Some(mut part) = sequence(&mut set) {
            let kind = next(&mut part)?;
            let value = next(&mut part)?;
            if kind.tag == IDENTIFIER && kind.content == COMMON_NAME {
                return text(&value);
            }
        }
    }
    None
}

/// A text of DER, in the encodings that names of certificates have.
fn text(value: &Value<'_>) -> Option<String> {
    match value.tag {
        // UTF8String, PrintableString, and IA5String.
        0x0c | 0x13 | 0x16 => String::from_utf8(value.content.to_vec()).ok(),
        // TeletexString, which is read as Latin 1, as OpenSSL does.
        0x14 => Some(value.content.iter().copied().map(char::from).collect()),
        // BMPString.
        0x1e => {
            let (pairs, _) = value.content.as_chunks::<2>();
            let units: Vec<u16> = pairs.iter().copied().map(u16::from_be_bytes).collect();
            String::from_utf16(&units).ok()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use rustls::pki_types::CertificateDer;
    use rustls::pki_types::pem::PemObject;

    use super::common_name;

    /// The certificates of the tests of `asterion-cli`.
    const NAMED: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../crates/asterion-cli/tests/it/files/conformance/certificates/client.pem"
    ));
    const NAMELESS: &[u8] = include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../crates/asterion-cli/tests/it/files/conformance/certificates/",
        "client_without_name.pem"
    ));

    // [PRG-18]
    #[test]
    fn the_name_of_a_client_is_the_common_name_of_its_certificate() {
        let name = |pem| {
            let der = CertificateDer::from_pem_slice(pem).ok();
            der.and_then(|der| common_name(&der))
        };
        assert_eq!(name(NAMED).as_deref(), Some("Ada L\u{f6}velace"));
        assert_eq!(name(NAMELESS), None);
        assert_eq!(common_name(&[0x30, 0x84, 0xff]), None);
    }
}
