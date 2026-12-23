//! The functions of a server that call what answers one request.

/// Calls the function of the program that answers, so that a panic ends only that answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallHandler {
    /// The function for a request of a web server. A panic gives the answer 500 (PRG-18).
    Http,
    /// The function for a call of gRPC. A panic gives the status `INTERNAL` (PRG-237).
    Grpc,
}

impl CallHandler {
    /// All of them.
    pub(super) const ALL: [Self; 2] = [Self::Http, Self::Grpc];

    /// Its name in code.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Http => "http_call_handler",
            Self::Grpc => "grpc_call_handler",
        }
    }
}
