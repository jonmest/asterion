//! What a server says when it refuses a client because of its certificate (PRG-18). The client hears it
//! only as an alert, and whoever runs the server would otherwise see nothing.

use std::io;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use asterion_runtime_io::quiet;
use asterion_runtime_panics::notes::{self, Level};
use rustls::CertificateError as Wrong;
use tokio::net::TcpStream;

/// Says the reasons of one server, each at most once in a minute.
#[derive(Debug, Default)]
pub(crate) struct Refused {
    /// When each of [`Reason::ALL`] was said.
    said: Mutex<[Option<Instant>; Reason::ALL.len()]>,
}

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
    const ALL: [Self; 6] = [
        Self::Missing,
        Self::Expired,
        Self::NotYet,
        Self::Unknown,
        Self::Purpose,
        Self::Other,
    ];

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

    /// What comes after the client.
    fn text(self) -> &'static str {
        match self {
            Self::Missing => "which presented no certificate",
            Self::Expired => "whose certificate has expired",
            Self::NotYet => "whose certificate is not yet valid",
            Self::Unknown => "whose certificate leads to none of those in `clients`",
            Self::Purpose => "whose certificate is not meant for clients",
            Self::Other => "whose certificate is not one that can be accepted",
        }
    }
}

impl Refused {
    /// A handshake on `stream` failed with `error`.
    pub(crate) fn note(&self, error: &io::Error, stream: &TcpStream) {
        let Some(reason) = Reason::of(error) else {
            return;
        };
        // A client that is gone has no address any more.
        let (Ok(server), Ok(client)) = (stream.local_addr(), stream.peer_addr()) else {
            return;
        };
        if self.is_due(reason, Instant::now()) {
            let client = client.ip().to_canonical();
            let line = format!(
                "warning: {server}: refused a client at {client}, {}",
                reason.text()
            );
            notes::say(Level::Warning, &line);
        }
    }

    fn is_due(&self, reason: Reason, now: Instant) -> bool {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        let mut all = Reason::ALL.into_iter().zip(said.iter_mut());
        all.find(|(other, _)| *other == reason)
            .is_some_and(|(_, last)| quiet::is_due(last, now))
    }
}

#[cfg(test)]
mod tests {
    use std::io;
    use std::time::{Duration, Instant};

    use rustls::{CertificateError, Error};

    use super::{Reason, Refused};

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

    // [PRG-18]
    #[test]
    fn each_reason_is_said_once_in_a_minute() {
        let refused = Refused::default();
        let start = Instant::now();
        assert!(refused.is_due(Reason::Missing, start));
        assert!(!refused.is_due(Reason::Missing, start + Duration::from_secs(59)));
        assert!(refused.is_due(Reason::Expired, start + Duration::from_secs(59)));
        assert!(refused.is_due(Reason::Missing, start + Duration::from_secs(60)));
    }
}
