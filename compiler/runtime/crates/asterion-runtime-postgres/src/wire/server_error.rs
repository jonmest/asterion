//! A failure as the server describes it.

use fallible_iterator::FallibleIterator;
use postgres_protocol::message::backend::ErrorFields;

use super::incoming::Unreadable;

/// A failure of the server. Its detail is left out, because it holds the values of rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ServerError {
    /// The code, such as `23505`.
    pub(crate) code: String,
    pub(crate) message: String,
    pub(crate) hint: Option<String>,
    /// The place in the text of the statement, in characters from 1.
    pub(crate) position: Option<usize>,
    /// Which part of the work it was, such as the line of a `copy`.
    pub(crate) context: Option<String>,
    pub(crate) table: Option<String>,
    pub(crate) column: Option<String>,
    pub(crate) constraint: Option<String>,
    /// The connection ends with it.
    pub(crate) is_last: bool,
}

impl ServerError {
    pub(super) fn new(mut fields: ErrorFields<'_>) -> Result<ServerError, Unreadable> {
        let mut error = ServerError::default();
        while let Some(field) = fields.next()? {
            // A server says why a login failed in its own encoding.
            let text = String::from_utf8_lossy(field.value_bytes()).into_owned();
            match field.type_() {
                // `V` is after `S`, which can be in the language of the server. Poolers send only `S`.
                b'S' | b'V' => error.is_last = matches!(text.as_str(), "FATAL" | "PANIC"),
                b'C' => error.code = text,
                b'M' => error.message = text,
                b'H' => error.hint = Some(text),
                b'P' => error.position = text.parse().ok(),
                b'W' => error.context = Some(text),
                b't' => error.table = Some(text),
                b'c' => error.column = Some(text),
                b'n' => error.constraint = Some(text),
                _ => {}
            }
        }
        Ok(error)
    }

    /// Whether the server ends all its connections, or this one, because a person or a limit said
    /// so. The statement that ran was taken back then.
    pub(crate) fn is_shutdown(&self) -> bool {
        matches!(
            self.code.as_str(),
            "57P01" | "57P02" | "57P03" | "57P04" | "57P05" | "25P03" | "25P04"
        )
    }
}
