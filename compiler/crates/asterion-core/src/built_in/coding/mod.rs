//! The functions that write bytes as text and read them again, and those that write what means something in the
//! text around it in another way.

/// A loop over the bytes of an array or a text (PRG-36, PRG-101, PRG-107).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodingOperation {
    /// Bytes in base64, and whether with the letters for addresses.
    ToBase64,
    /// The bytes of a text in base64, or `None`.
    FromBase64,
    /// Bytes as digits of base 16.
    ToHex,
    /// The bytes that such digits stand for, or `None`.
    FromHex,
    /// A text with `%` codes for everything but letters of English, digits, and the signs in another text.
    ToPercent,
    /// The text that `%` codes stand for, with a byte for each `+`.
    FromPercent,
    /// The same with each `+` as it is, or `None` if the bytes are no UTF-8.
    FromPercentExactly,
    /// A text without the characters that mean something in HTML.
    ToHtml,
    /// Whether a text that begins in the text of an HTML element stays there with only tags that
    /// have no attributes, no `script`, and no `style`.
    HtmlPlain,
    /// The digits of a `u64` in a base from 2 to 36.
    InBase,
    /// The same with a `-` before them if the third argument is not zero.
    InBaseSigned,
}

impl CodingOperation {
    /// All of them.
    pub(super) const ALL: [Self; 11] = [
        Self::ToBase64,
        Self::FromBase64,
        Self::ToHex,
        Self::FromHex,
        Self::ToPercent,
        Self::FromPercent,
        Self::FromPercentExactly,
        Self::ToHtml,
        Self::HtmlPlain,
        Self::InBase,
        Self::InBaseSigned,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::ToBase64 => "bytes_to_base64",
            Self::FromBase64 => "bytes_from_base64",
            Self::ToHex => "bytes_to_hex",
            Self::FromHex => "bytes_from_hex",
            Self::ToPercent => "text_to_percent",
            Self::FromPercent => "text_from_percent",
            Self::FromPercentExactly => "text_from_percent_exactly",
            Self::ToHtml => "text_to_html",
            Self::HtmlPlain => "text_html_plain",
            Self::InBase => "digits_in_base",
            Self::InBaseSigned => "digits_in_base_signed",
        }
    }
}
