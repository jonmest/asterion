//! The functions of a call of gRPC, which only the native target has (decision 0054).

/// A function of `std/grpc` for a call that is open (PRG-75).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrpcOperation {
    /// Waits for the next message, or the end.
    Receive,
    /// Sends a message once the one before went out, and says whether the other side takes more.
    Send,
    /// Sends the first headers of an answer.
    Start,
    /// Ends an answer with its status.
    End,
    /// Ends the messages of a request.
    Done,
    /// The first headers of an answer.
    Head,
    /// Waits until the call is over, and says whether the client left.
    Left,
    /// Ends the use of the call.
    Stop,
    /// Adds headers to the end of an answer.
    Trail,
}

impl GrpcOperation {
    /// All of them.
    pub(super) const ALL: [Self; 9] = [
        Self::Receive,
        Self::Send,
        Self::Start,
        Self::End,
        Self::Done,
        Self::Head,
        Self::Left,
        Self::Stop,
        Self::Trail,
    ];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Receive => "grpc_receive",
            Self::Send => "grpc_send",
            Self::Start => "grpc_start",
            Self::End => "grpc_end",
            Self::Done => "grpc_done",
            Self::Head => "grpc_head",
            Self::Left => "grpc_left",
            Self::Stop => "grpc_stop",
            Self::Trail => "grpc_trail",
        }
    }
}
