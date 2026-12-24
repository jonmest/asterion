//! The functions of the web server and the client for what goes between them and the program.

/// A function of `std/net/http` for a request or an answer that is read in parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpOperation {
    /// The waiting request whose function runs in this task, if there is one (PRG-19).
    Asked,
    /// The same, which is then answered in parts and no longer has an answer to wait for (PRG-19).
    Answering,
    /// Writes why a request or a connection failed to the standard error (PRG-17, PRG-18).
    WriteFailure,
}

impl HttpOperation {
    /// All of them.
    pub(super) const ALL: [Self; 3] = [Self::Asked, Self::Answering, Self::WriteFailure];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Asked => "http_asked",
            Self::Answering => "http_answering",
            Self::WriteFailure => "http_write_failure",
        }
    }
}
