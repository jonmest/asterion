//! Percent and HTML coding straight into a caller's output, without a temporary `Vec`.

use super::{CAPITAL, DIGITS, NO_DIGIT, SPECIAL, Signs, digit, html_escape};

/// Gives `text` with the `%` codes of [`super::percent_encoded`] to `add`, in pieces. Gives false
/// and adds nothing when nothing changes.
pub(crate) fn percent_encoded_into(
    text: &[u8],
    signs: &[u8],
    add: &mut (impl FnMut(&[u8]) + ?Sized),
) -> bool {
    let stays = Signs::plain_and(signs);
    let Some(first) = text.iter().position(|byte| !stays.has(*byte)) else {
        return false;
    };
    let Some((before, rest)) = text.split_at_checked(first) else {
        return false;
    };
    if !before.is_empty() {
        add(before);
    }
    let mut run = 0usize;
    for (offset, byte) in rest.iter().enumerate() {
        if stays.has(*byte) {
            continue;
        }
        if let Some(plain) = rest.get(run..offset)
            && !plain.is_empty()
        {
            add(plain);
        }
        let encoded = [b'%', digit(CAPITAL, *byte >> 4), digit(CAPITAL, *byte)];
        add(&encoded);
        run = offset.saturating_add(1);
    }
    if let Some(plain) = rest.get(run..)
        && !plain.is_empty()
    {
        add(plain);
    }
    true
}

/// Gives `text` with the HTML escapes of [`super::html_escaped`] to `add`, in pieces. Gives false
/// and adds nothing when nothing changes.
pub(crate) fn html_escaped_into(text: &[u8], add: &mut (impl FnMut(&[u8]) + ?Sized)) -> bool {
    let Some(first) = text.iter().position(|byte| SPECIAL.has(*byte)) else {
        return false;
    };
    if let Some(before) = text.get(..first)
        && !before.is_empty()
    {
        add(before);
    }
    let mut run = first;
    for (offset, byte) in text.get(first..).unwrap_or_default().iter().enumerate() {
        let place = first.saturating_add(offset);
        if *byte > b'>' {
            continue;
        }
        let Some(escape) = html_escape(*byte) else {
            continue;
        };
        if let Some(plain) = text.get(run..place)
            && !plain.is_empty()
        {
            add(plain);
        }
        add(escape);
        run = place.saturating_add(1);
    }
    if let Some(plain) = text.get(run..)
        && !plain.is_empty()
    {
        add(plain);
    }
    true
}

/// Gives `text` with the `%` codes of [`super::percent_decoded`] to `add`, in pieces. Gives false
/// and adds nothing when nothing changes.
pub(crate) fn percent_decoded_into(
    text: &[u8],
    plus: u8,
    add: &mut (impl FnMut(&[u8]) + ?Sized),
) -> bool {
    let Some(first) = text
        .iter()
        .position(|byte| *byte == b'%' || *byte == b'+' && plus != b'+')
    else {
        return false;
    };
    let Some(before) = text.get(..first) else {
        return false;
    };
    if !before.is_empty() {
        add(before);
    }
    let mut rest = text.get(first..).unwrap_or_default();
    let mut at = first;
    let mut run = first;
    while let [byte, after @ ..] = rest {
        match (byte, after) {
            (b'%', [high, low, after @ ..]) if (DIGITS.of(*high) | DIGITS.of(*low)) < NO_DIGIT => {
                if let Some(plain) = text.get(run..at)
                    && !plain.is_empty()
                {
                    add(plain);
                }
                let decoded = [DIGITS.of(*high) << 4 | DIGITS.of(*low)];
                add(&decoded);
                rest = after;
                at = at.saturating_add(3);
                run = at;
            }
            (b'+', _) if plus != b'+' => {
                if let Some(plain) = text.get(run..at)
                    && !plain.is_empty()
                {
                    add(plain);
                }
                add(&[plus]);
                rest = after;
                at = at.saturating_add(1);
                run = at;
            }
            _ => {
                rest = after;
                at = at.saturating_add(1);
            }
        }
    }
    if let Some(plain) = text.get(run..)
        && !plain.is_empty()
    {
        add(plain);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{
        super::{html_escaped, percent_decoded, percent_encoded},
        html_escaped_into, percent_decoded_into, percent_encoded_into,
    };

    fn collect(write: impl FnOnce(&mut dyn FnMut(&[u8])) -> bool) -> Option<Vec<u8>> {
        let mut pieces = Vec::new();
        let changed = write(&mut |part| pieces.extend_from_slice(part));
        changed.then_some(pieces)
    }

    // [PRG-107]
    #[test]
    fn percent_and_html_into_match_the_buffered_functions() {
        let samples: [&[u8]; 7] = [
            b"",
            b"plain",
            b"a b%20c+d",
            b"%C3%A9\0",
            b"<a href=\"x\">'&amp;'</a>",
            b"%4g%zz%%41",
            b"\xff\xfe",
        ];
        for sample in samples {
            for signs in [&b""[..], b"-_.~", b"!*'()"] {
                assert_eq!(
                    collect(|add| percent_encoded_into(sample, signs, add)),
                    percent_encoded(sample, signs)
                );
            }
            assert_eq!(
                collect(|add| html_escaped_into(sample, add)),
                html_escaped(sample)
            );
            for plus in [b'+', b' '] {
                assert_eq!(
                    collect(|add| percent_decoded_into(sample, plus, add)),
                    percent_decoded(sample, plus)
                );
            }
        }
        assert_eq!(collect(|add| percent_encoded_into(b"abc", b"", add)), None);
        assert_eq!(collect(|add| html_escaped_into(b"abc", add)), None);
        assert_eq!(collect(|add| percent_decoded_into(b"abc", b' ', add)), None);
    }
}
