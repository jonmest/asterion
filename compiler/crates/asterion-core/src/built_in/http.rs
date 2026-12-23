//! The functions of the web server and the client for what goes between them and the program.

/// A function of `std/http` for a request or an answer that is read in parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpOperation {
    /// The waiting request whose function runs in this task, if there is one (PRG-19).
    Asked,
    /// The same, which is then answered in parts and no longer has an answer to wait for (PRG-19).
    Answering,
    /// The bytes that a reader of an answer in parts gave back with [`Self::Keep`], which it
    /// reads before the rest of the body. It takes them, so a second call gives none (PRG-24).
    Kept,
    /// Gives back bytes that a reader of an answer in parts read and does not use yet, as what came
    /// after an event of a stream of `std/net/remote` (PRG-24).
    Keep,
    /// Writes why a request or a connection failed to the standard error (PRG-17, PRG-18).
    WriteFailure,
}

impl HttpOperation {
    /// All of them.
    pub(super) const ALL: [Self; 5] = [
        Self::Asked,
        Self::Answering,
        Self::Kept,
        Self::Keep,
        Self::WriteFailure,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Asked => "http_asked",
            Self::Answering => "http_answering",
            Self::Kept => "http_kept",
            Self::Keep => "http_keep",
            Self::WriteFailure => "http_write_failure",
        }
    }
}
