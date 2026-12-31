//! What a server says when it refuses a client because of its certificate (PRG-18). The client hears it
//! only as an alert, and whoever runs the server would otherwise see nothing.

use std::io;

use asterion_runtime_io::notices::{Notice, Notices};
use rustls::CertificateError as Wrong;
use tokio::net::TcpStream;

/// Why a client was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reason {
    Missing,
    Expired,
    NotYet,
    Unknown,
    Purpose,
    Other,
}

impl Reason {
    /// The reason in the error of a handshake, or `None` if it is about something else than the certificate
    /// of the client: whoever looks for open ports would fill the output.
    fn of(error: &io::Error) -> Option<Self> {
        let error: &rustls::Error = error.get_ref()?.downcast_ref()?;
        if matches!(error, rustls::Error::NoCertificatesPresented) {
            return Some(Self::Missing);
        }
        let rustls::Error::InvalidCertificate(error) = error else {
            return None;
        };
        // An authority that was made again has the same name and another key.
        let is_unknown = matches!(error, Wrong::UnknownIssuer | Wrong::BadSignature);
        let is_early = matches!(error, Wrong::NotValidYet | Wrong::NotValidYetContext { .. });
        let has_purpose = !matches!(
            error,
            Wrong::InvalidPurpose | Wrong::InvalidPurposeContext { .. }
        );
        Some(
            if matches!(error, Wrong::Expired | Wrong::ExpiredContext { .. }) {
                Self::Expired
            } else if is_early {
                Self::NotYet
            } else if is_unknown {
                Self::Unknown
            } else if has_purpose {
                Self::Other
            } else {
                Self::Purpose
            },
        )
    }

    fn text(self) -> &'static str {
        match self {
            Self::Missing => "it sent none",
            Self::Expired => "it has expired",
            Self::NotYet => "it is not yet valid",
            Self::Unknown => "it is not signed by a certificate in `clients`",
            Self::Purpose => "it is not a certificate for clients",
            Self::Other => "it is of a kind that is not supported",
        }
    }
}

/// Says that a handshake on `stream` failed with `error`, each reason at most once in a minute.
pub(crate) fn note(notices: &Notices, error: &io::Error, stream: &TcpStream) {
    let Some(reason) = Reason::of(error) else {
        return;
    };
    // A client that is gone has no address any more.
    let (Ok(server), Ok(client)) = (stream.local_addr(), stream.peer_addr()) else {
        return;
    };
    let reason = reason.text();
    let message = "a client was refused because of its certificate";
    let notice = Notice::warning(reason, message).with("address", server.to_string());
    let notice = notice.with("client", client.ip().to_canonical().to_string());
    notices.say(notice.with("reason", reason));
}

#[cfg(test)]
mod tests {
    use std::io;

    use rustls::{CertificateError, Error};

    use super::Reason;

    fn of(error: Error) -> Option<Reason> {
        Reason::of(&io::Error::new(io::ErrorKind::InvalidData, error))
    }

    // [PRG-18]
    #[test]
    fn only_the_certificate_of_the_client_is_a_reason() {
        let invalid = |error| of(Error::InvalidCertificate(error));
        assert_eq!(of(Error::NoCertificatesPresented), Some(Reason::Missing));
        assert_eq!(invalid(CertificateError::Expired), Some(Reason::Expired));
        assert_eq!(invalid(CertificateError::NotValidYet), Some(Reason::NotYet));
        assert_eq!(
            invalid(CertificateError::UnknownIssuer),
            Some(Reason::Unknown)
        );
        assert_eq!(
            invalid(CertificateError::InvalidPurpose),
            Some(Reason::Purpose)
        );
        assert_eq!(invalid(CertificateError::BadEncoding), Some(Reason::Other));
        assert_eq!(of(Error::DecryptError), None);
        assert_eq!(Reason::of(&io::ErrorKind::UnexpectedEof.into()), None);
    }
}
