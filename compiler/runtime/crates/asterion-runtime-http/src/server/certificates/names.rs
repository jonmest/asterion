//! The name in the certificate of a client (PRG-18): the common name of its subject. rustls has
//! checked the certificate before and read its outer form, but does not look at the names or give
//! them out. What is not written as DER asks for gives no name, so that nobody is taken for
//! somebody else.

/// The object identifier of the common name, 2.5.4.3, in DER.
const COMMON_NAME: [u8; 3] = [0x55, 0x04, 0x03];

/// The tag of a sequence, of a set, and of an object identifier.
const SEQUENCE: u8 = 0x30;
const SET: u8 = 0x31;
const IDENTIFIER: u8 = 0x06;

/// The tag of the version, which the first certificates did not have.
const VERSION: u8 = 0xa0;

/// A value in DER: its tag and its content.
struct Value<'der> {
    tag: u8,
    content: &'der [u8],
}

/// Takes the next value off `rest`. Tags of more than one byte, which certificates do not have, and
/// lengths that are missing or longer than they need to be are refused.
fn next<'der>(rest: &mut &'der [u8]) -> Option<Value<'der>> {
    let (&tag, after) = rest.split_first()?;
    if tag & 0x1f == 0x1f {
        return None;
    }
    let (&first, after) = after.split_first()?;
    let (length, after) = if first < 0x80 {
        (usize::from(first), after)
    } else {
        let (digits, after) = after.split_at_checked(usize::from(first & 0x7f))?;
        let length = digits.iter().try_fold(0_usize, |length, digit| {
            length.checked_mul(256)?.checked_add(usize::from(*digit))
        });
        let is_shortest = digits.first() != Some(&0) && length.is_some_and(|length| length >= 0x80);
        (length.filter(|_| is_shortest)?, after)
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

/// The common name of the subject of a certificate in DER, if it has exactly one.
pub(in crate::server) fn common_name(certificate: &[u8]) -> Option<String> {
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
    name_in(sequence(&mut fields)?)
}

/// The common name in the content of a subject, if it has exactly one.
fn name_in(mut subject: &[u8]) -> Option<String> {
    let mut name = None;
    while !subject.is_empty() {
        let mut set = next(&mut subject).filter(|found| found.tag == SET)?.content;
        while !set.is_empty() {
            let mut part = sequence(&mut set)?;
            let kind = next(&mut part)?;
            let value = next(&mut part)?;
            if kind.tag != IDENTIFIER || !part.is_empty() {
                return None;
            }
            if kind.content == COMMON_NAME && name.replace(value).is_some() {
                return None;
            }
        }
    }
    text(&name?).filter(|name| !name.is_empty() && !name.contains('\0'))
}

/// A text of DER, in the encodings that names of certificates have.
fn text(value: &Value<'_>) -> Option<String> {
    match value.tag {
        // PrintableString and IA5String have only ASCII, and UTF8String has all characters.
        0x13 | 0x16 if !value.content.is_ascii() => None,
        0x0c | 0x13 | 0x16 => String::from_utf8(value.content.to_vec()).ok(),
        // UniversalString.
        0x1c => {
            let (characters, rest) = value.content.as_chunks::<4>();
            let characters = characters.iter().copied().map(u32::from_be_bytes);
            let text = characters.map(char::from_u32).collect::<Option<String>>();
            text.filter(|_| rest.is_empty())
        }
        // TeletexString, which is read as Latin 1, as OpenSSL does.
        0x14 => Some(value.content.iter().copied().map(char::from).collect()),
        // BMPString.
        0x1e => {
            let (pairs, rest) = value.content.as_chunks::<2>();
            let units: Vec<u16> = pairs.iter().copied().map(u16::from_be_bytes).collect();
            String::from_utf16(&units).ok().filter(|_| rest.is_empty())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use rustls::pki_types::CertificateDer;
    use rustls::pki_types::pem::PemObject;

    use super::{common_name, name_in};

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

    /// A value in DER with a short length.
    fn value(tag: u8, content: &[u8]) -> Vec<u8> {
        let length = u8::try_from(content.len()).unwrap_or(u8::MAX);
        [&[tag, length], content].concat()
    }

    /// A common name in a set of its own, with this value.
    fn named(tag: u8, content: &[u8]) -> Vec<u8> {
        let part = [value(0x06, &[0x55, 0x04, 0x03]), value(tag, content)].concat();
        value(0x31, &value(0x30, &part))
    }

    // [PRG-18]
    #[test]
    fn a_name_is_read_in_each_encoding_that_certificates_have() {
        let names = [
            named(0x0c, "Zo\u{eb}".as_bytes()),
            named(0x14, b"Zo\xeb"),
            named(0x1c, b"\0\0\0Z\0\0\0o\0\0\0\xeb"),
            named(0x1e, b"\0Z\0o\0\xeb"),
        ];
        for name in names {
            assert_eq!(name_in(&name).as_deref(), Some("Zo\u{eb}"));
        }
        assert_eq!(name_in(&named(0x13, b"Ada")).as_deref(), Some("Ada"));
    }

    // [PRG-18]
    #[test]
    fn a_subject_that_is_not_as_it_should_be_gives_no_name() {
        let ada = named(0x0c, b"Ada");
        let part = |bytes: &[u8]| value(0x31, &value(0x30, bytes));
        let subjects = [
            // A zero in the name, an empty one, and bytes that are no text.
            named(0x0c, b"admin\0.guest"),
            named(0x0c, b""),
            named(0x0c, b"A\xff"),
            named(0x13, b"A\xeb"),
            named(0x1c, b"\0\0\0A\0"),
            named(0x1e, b"\0A\0"),
            // Two names, in two sets and in one.
            [ada.clone(), named(0x0c, b"Eve")].concat(),
            value(0x31, &[&ada[2..], &ada[2..]].concat()),
            // Not a set, and something after a name.
            value(0x30, &ada[2..]),
            [ada.clone(), vec![0]].concat(),
            part(&[6, 3, 0x55, 4, 3, 0x0c, 1, b'A', 5, 0]),
            // A length that is left open, one that is too long, and a long tag.
            part(&[6, 3, 0x55, 4, 3, 0x0c, 0x80, b'A', 0, 0]),
            part(&[6, 3, 0x55, 4, 3, 0x0c, 0x81, 1, b'A']),
            part(&[6, 3, 0x55, 4, 3, 0x1f, 0x0c, 1, b'A']),
        ];
        for subject in subjects {
            assert_eq!(name_in(&subject), None, "{subject:x?}");
        }
    }
}
