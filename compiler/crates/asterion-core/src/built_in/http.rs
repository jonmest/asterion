//! The functions of the web server and the client for what goes between them and the program.

/// A function of `std/net/http` for a request or an answer that is read in parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpOperation {
    /// The waiting request whose function runs in this task, if there is one (PRG-19).
    Asked,
    /// The same, which is then answered in parts and no longer has an answer to wait for (PRG-19).
    Answering,
    /// The first panic of a request that nobody took yet (PRG-100).
    Panic,
    /// A function for what servers and clients have to say to the log (PRG-299).
    Notices(NoticeOperation),
}

/// A function of `std/observe/inner/notices`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeOperation {
    /// Makes a place for notices.
    Begin,
    /// Puts one there.
    Say,
    /// Waits for the next one.
    Next,
    /// The next one, if there is one now.
    NextNow,
    /// Says that no more will come.
    End,
    /// Forgets the place.
    Forget,
}

impl HttpOperation {
    /// All of them.
    pub(super) const ALL: [Self; 9] = [
        Self::Asked,
        Self::Answering,
        Self::Panic,
        Self::Notices(NoticeOperation::Begin),
        Self::Notices(NoticeOperation::Say),
        Self::Notices(NoticeOperation::Next),
        Self::Notices(NoticeOperation::NextNow),
        Self::Notices(NoticeOperation::End),
        Self::Notices(NoticeOperation::Forget),
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Asked => "http_asked",
            Self::Answering => "http_answering",
            Self::Panic => "http_panic",
            Self::Notices(NoticeOperation::Begin) => "notices_begin",
            Self::Notices(NoticeOperation::Say) => "notices_say",
            Self::Notices(NoticeOperation::Next) => "notices_next",
            Self::Notices(NoticeOperation::NextNow) => "notices_next_now",
            Self::Notices(NoticeOperation::End) => "notices_end",
            Self::Notices(NoticeOperation::Forget) => "notices_forget",
        }
    }
}
