//! Why a server cannot be reached, in words that say what to do about it (PRG-133). `librdkafka` only
//! has a text for it, with its own names for settings that no program here has.

use std::fmt;

use crate::notices::End;

/// Whether it helps to go on trying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hope {
    /// The server can come. One that hangs up can want to be spoken to in another way, but what stands
    /// in front of a server does the same while the server is still starting.
    Some,
    /// It refuses the program, or the program refuses it.
    None,
}

/// Why a server cannot be reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reason {
    pub(crate) server: String,
    pub(crate) hope: Hope,
    pub(crate) text: String,
}

/// A reason that `librdkafka` gives in its own words.
struct Known {
    /// What its text has in it: one of these.
    parts: &'static [&'static str],
    hope: Hope,
    /// What a person reads instead.
    text: &'static str,
}

const fn known(parts: &'static [&'static str], hope: Hope, text: &'static str) -> Known {
    Known { parts, hope, text }
}

/// The first one that fits counts.
const KNOWN: [Known; 13] = [
    known(
        &["certificate has expired"],
        Hope::None,
        "its certificate has expired: it needs a new one",
    ),
    known(
        &["certificate is not yet valid"],
        Hope::None,
        "its certificate is not valid yet: is the clock of this machine right?",
    ),
    known(
        &["hostname mismatch", "IP address mismatch"],
        Hope::None,
        "its certificate is for another name: use a name in the certificate as the address, or \
         give the server a certificate with this name",
    ),
    known(
        &[
            "local issuer certificate",
            "self-signed",
            "verify the first certificate",
        ],
        Hope::None,
        "its certificate is not signed by anybody that this machine trusts: set `SSL_CERT_FILE` to \
         a file with the root certificate",
    ),
    known(
        &[
            "alert bad certificate",
            "certificate required",
            "client SSL authentication",
        ],
        Hope::None,
        "it asks for a certificate of this program, which has none",
    ),
    known(
        &["to a PLAINTEXT broker listener"],
        Hope::Some,
        "it closes the connection when TLS begins. It is not ready yet, or it does not speak TLS: \
         write `plaintext://` before the servers to connect without TLS",
    ),
    known(
        &["wrong version number", "packet length too long"],
        Hope::None,
        "it does not speak TLS: write `plaintext://` before the servers to connect without TLS",
    ),
    known(
        &["mechanism handshake failed"],
        Hope::None,
        "it does not support this kind of login",
    ),
    known(
        &["SASL authentication error", "Authentication failed"],
        Hope::None,
        "it refuses the login: the user or the password is wrong",
    ),
    known(
        &["Failed to resolve"],
        Hope::Some,
        "there is no server with this name",
    ),
    known(
        &["Connection refused"],
        Hope::Some,
        "nothing is listening there, so the connection was refused",
    ),
    known(
        &["No route to host", "Network is unreachable"],
        Hope::Some,
        "this machine has no route to it",
    ),
    known(&["timed out"], Hope::Some, "it does not answer"),
];

/// Why a server hangs up at the first question, and why right after it.
const NO_TLS: &str = "it closes the connection at once. It is not ready yet, or it needs TLS: then \
                      leave out `plaintext://`";
const NO_LOGIN: &str = "it closes the connection at once. It is not ready yet, or it needs a login";

/// Before the reason why a certificate cannot be used, which comes last (`patches/`).
const UNVERIFIED: &str = "certificate verify failed";

/// What it can be if nobody says it.
const NO_REASON: &str = "it has expired, is for another name, or is not signed by anybody that \
                         this machine trusts (then set `SSL_CERT_FILE` to a file with the root \
                         certificate)";

/// Before the kinds of login that a server takes.
const KINDS: &str = "broker's supported mechanisms:";

impl Reason {
    /// The reason that a text of `librdkafka` gives, about a connection to a server that ended.
    pub(crate) fn of(server: &str, text: &str, end: End) -> Reason {
        let known = KNOWN
            .iter()
            .find(|known| known.parts.iter().any(|part| text.contains(part)));
        let (hope, shown) = match known {
            None if end == End::AtTheFirstQuestion => (Hope::Some, NO_TLS.to_owned()),
            None if end == End::AtOnce => (Hope::Some, NO_LOGIN.to_owned()),
            Some(known) => (known.hope, known.text.to_owned()),
            None if text.contains(UNVERIFIED) => {
                let reason = text.rsplit(": ").next().unwrap_or(text);
                // Without one, the last part is that it could not be verified.
                let reason = if reason.contains(UNVERIFIED) {
                    NO_REASON
                } else {
                    reason
                };
                (
                    Hope::None,
                    format!("its certificate cannot be used: {reason}"),
                )
            }
            None => (Hope::Some, text.to_owned()),
        };
        let shown = match text.split_once(KINDS).map(|(_, kinds)| kinds.trim()) {
            None => shown,
            Some("") => "it does not use logins: leave out `login`".to_owned(),
            Some(kinds) => format!("{shown}, but {kinds}"),
        };
        Reason {
            server: server.to_owned(),
            hope,
            text: shown,
        }
    }
}

impl fmt::Display for Reason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}: {}", self.server, self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::{Hope, Reason};
    use crate::notices::End;

    // [PRG-133]
    #[test]
    fn a_certificate_that_is_refused_without_a_reason_has_the_three_that_there_are() {
        let text = "error:0A000086:SSL routines::certificate verify failed";
        let Reason { hope, text, .. } = Reason::of("a:9092", text, End::Other);
        assert_eq!(hope, Hope::None);
        assert!(
            text.contains("expired") && text.contains("`SSL_CERT_FILE`"),
            "{text}"
        );
    }

    // [PRG-133]
    #[test]
    fn each_reason_leads_to_its_own_repair() {
        let failed =
            "SSL handshake failed: error:0A000086:SSL routines::certificate verify failed: ";
        let of = |text: &str| {
            let reason = Reason::of("a:9092", text, End::Other);
            (reason.hope, reason.text)
        };
        let certificate = |reason: &str| of(&format!("{failed}{reason}"));
        assert!(
            certificate("certificate has expired")
                .1
                .contains("has expired")
        );
        assert!(certificate("hostname mismatch").1.contains("another name"));
        assert!(
            certificate("self-signed certificate in certificate chain")
                .1
                .contains("trust")
        );
        assert_eq!(
            certificate("CA signature digest algorithm too weak").0,
            Hope::None
        );
        assert!(
            certificate("CA signature digest algorithm too weak")
                .1
                .contains("too weak")
        );

        let (hope, text) = of("SASL authentication error: Authentication failed: Invalid username");
        assert_eq!(hope, Hope::None);
        assert!(text.contains("password"), "{text}");
        let (_, text) = of(
            "SASL PLAIN mechanism handshake failed: Broker: Unsupported SASL mechanism: \
             broker's supported mechanisms: SCRAM-SHA-512",
        );
        assert_eq!(
            text,
            "it does not support this kind of login, but SCRAM-SHA-512"
        );
        assert_eq!(
            of("Connect to ipv4#127.0.0.1:1 failed: Connection refused").0,
            Hope::Some
        );
        let (_, text) =
            of("SASL PLAIN mechanism handshake failed: broker's supported mechanisms: ");
        assert_eq!(text, "it does not use logins: leave out `login`");
        let hangs_up = "Disconnected: connection closed by peer: receive 0 after POLLIN";
        let at_first = Reason::of("a:1", hangs_up, End::AtTheFirstQuestion);
        assert!(at_first.text.contains("`plaintext://`"), "{at_first}");
        let at_once = Reason::of("a:1", hangs_up, End::AtOnce);
        assert_eq!(at_once.hope, Hope::Some);
        assert!(at_once.text.contains("login"), "{at_once}");
        let new = "Something new";
        assert_eq!(of(new), (Hope::Some, new.to_owned()));
    }
}
