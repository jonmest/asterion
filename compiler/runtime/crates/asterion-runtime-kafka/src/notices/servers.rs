//! Which servers a client cannot reach, and since when, by what `librdkafka` says of its connections.
//!
//! A connection that ends is nothing to speak of: servers close those that nobody uses. A server is
//! away when a new connection to it fails, or when it does not answer, until a connection to it is up.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use asterion_runtime_io::notices::{Notice, Notices};
use rdkafka::statistics::Broker;

use super::words;
use crate::problems::Reason;

/// How long a server is away before somebody hears of it.
const AWAY: Duration = Duration::from_secs(10);

/// How long after its last failure a server is forgotten: nobody needs it any more, or it was taken away
/// for good. As long as it is needed, `librdkafka` says at least twice in this time that it is away.
const FORGOTTEN: Duration = Duration::from_secs(90);

/// How long a server is away before it counts as a problem.
const PROBLEM: Duration = Duration::from_secs(30);

/// The state of a connection that can be used, as `librdkafka` calls it.
const UP: &str = "UP";

/// The servers that a client cannot reach now.
pub(crate) struct Servers {
    /// The addresses that the program has, with commas between them.
    given: String,
    /// By their addresses.
    away: BTreeMap<String, Away>,
}

struct Away {
    since: Instant,
    /// When a connection to it failed last.
    last: Instant,
    reason: Reason,
    is_said: bool,
}

/// What `librdkafka` says about a connection.
#[derive(Debug, PartialEq, Eq)]
struct Broken<'text> {
    server: &'text str,
    reason: &'text str,
    end: End,
}

/// When a connection ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// Before the first question had an answer: a server without TLS asks for nothing else.
    AtTheFirstQuestion,
    /// Right after it could be used.
    AtOnce,
    Other,
}

/// How long a connection lasts at least that a server does not end because of what it is asked.
const AT_ONCE: Duration = Duration::from_secs(2);

impl Servers {
    /// No server is away. `given` has the addresses of the program, with commas between them.
    pub(crate) fn new(given: &str) -> Servers {
        Servers {
            given: given.to_owned(),
            away: BTreeMap::new(),
        }
    }

    /// Takes a line about a connection that ended or could not be made. The answer is why, if the
    /// server is away.
    pub(crate) fn failed(&mut self, line: &str, now: Instant) -> Option<Reason> {
        let Broken {
            server,
            reason,
            end,
        } = Broken::read(line)?;
        let mut reason = Reason::of(server, reason, end);
        if !self.given.split(',').any(|given| given.trim() == server) {
            reason.text.push_str(
                "; this address came from the other servers (`advertised.listeners` in their \
                 settings)",
            );
        }
        let away = self.away.entry(server.to_owned()).or_insert(Away {
            since: now,
            last: now,
            reason: reason.clone(),
            is_said: false,
        });
        away.last = now;
        away.reason = reason.clone();
        Some(reason)
    }

    /// Looks at the connections that a client has now, and says which servers are away and which are
    /// back.
    pub(crate) fn look<'counted>(
        &mut self,
        brokers: impl Iterator<Item = &'counted Broker>,
        notices: &Notices,
        now: Instant,
    ) {
        let up = brokers.filter(|one| one.state == UP);
        let up: Vec<&str> = up.map(|one| one.nodename.as_str()).collect();
        self.away.retain(|server, away| {
            let is_up = up.contains(&server.as_str());
            let time = now.saturating_duration_since(away.since);
            if is_up && away.is_said {
                let message = "kafka: a server answers again";
                let notice = Notice::info(&format!("back {server}"), message);
                let notice = notice.with("server", server.as_str());
                notices.say(notice.with("seconds", time.as_secs()));
            }
            !is_up && now.saturating_duration_since(away.last) < FORGOTTEN
        });
        for (server, away) in &mut self.away {
            let time = now.saturating_duration_since(away.since);
            if time >= AWAY {
                away.is_said = true;
                let notice =
                    Notice::warning(&format!("away {server}"), "kafka: a server does not answer")
                        .with("server", server.as_str())
                        .with("seconds", time.as_secs())
                        .with("reason", away.reason.text.as_str())
                        .with("next", "it is tried again until it answers");
                notices.say(notice);
            }
        }
    }

    /// Why the server that is away for the longest time cannot be reached, if one is.
    pub(crate) fn reason(&self) -> Option<&Reason> {
        let first = self.away.values().min_by_key(|away| away.since);
        first.map(|away| &away.reason)
    }

    /// What is wrong now, in words.
    pub(crate) fn problems(&self, now: Instant) -> Vec<String> {
        let lasting = self.away.iter().filter_map(|(server, away)| {
            let time = now.saturating_duration_since(away.since);
            let text = &away.reason.text;
            let shown = || {
                format!(
                    "the server {server} has not answered for {}: {text}",
                    words::seconds(time)
                )
            };
            (time >= PROBLEM).then(shown)
        });
        lasting.collect()
    }
}

impl Broken<'_> {
    /// Reads a line such as `[thrd:ssl://a:9093/1]: ssl://a:9093/1: Connect to ipv4#10.0.0.1:9093
    /// failed: Connection refused (after 0ms in state CONNECT)`. `None` if it says nothing about a
    /// server that is away.
    fn read(line: &str) -> Option<Broken<'_>> {
        let line = match line.strip_prefix("[thrd:") {
            Some(rest) => rest.split_once("]: ")?.1,
            None => line,
        };
        let (mut server, mut reason) = line.split_once(": ")?;
        // The connection to the server of the group names that server after itself.
        if server.starts_with("GroupCoordinator") {
            (server, reason) = reason.split_once(": ")?;
        }
        let server = server
            .split_once("://")
            .map_or(server, |(_, server)| server);
        let server = server.split_once('/').map_or(server, |(server, _)| server);
        if !server.contains(':') {
            return None;
        }
        let (reason, state) = reason.rsplit_once(" (after ")?;
        let hangs_up = reason.contains("Disconnected");
        let (time, state) = state.split_once("ms in state ")?;
        let is_up = state.starts_with(UP);
        let is_short = || {
            time.parse()
                .is_ok_and(|time| Duration::from_millis(time) < AT_ONCE)
        };
        let end = if hangs_up && state.starts_with("APIVERSION_QUERY") {
            End::AtTheFirstQuestion
        } else if hangs_up && is_up && is_short() {
            End::AtOnce
        } else {
            End::Other
        };
        let is_away = !is_up || end != End::Other || reason.contains("timed out");
        is_away.then_some(Broken {
            server,
            reason,
            end,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use rdkafka::statistics::Broker;

    use super::{AWAY, Broken, End, FORGOTTEN, Notices, PROBLEM, Servers, UP};

    const REFUSED: &str = "[thrd:a:9092/bootstrap]: a:9092/1: Connect to ipv4#10.0.0.1:9092 \
                           failed: Connection refused (after 0ms in state CONNECT)";

    // [PRG-130]
    #[test]
    fn a_line_names_a_server_that_is_away() {
        let broken = |server, reason, end| {
            Some(Broken {
                server,
                reason,
                end,
            })
        };
        let failed = "Connect to ipv4#10.0.0.1:9092 failed: Connection refused";
        assert_eq!(Broken::read(REFUSED), broken("a:9092", failed, End::Other));
        let resolve = "GroupCoordinator: ssl://b:1: Failed to resolve (after 1ms in state CONNECT)";
        let expected = broken("b:1", "Failed to resolve", End::Other);
        assert_eq!(Broken::read(resolve), expected);
        let late = "a:9092/1: 1 request(s) timed out: disconnect (after 9999ms in state UP)";
        let expected = broken("a:9092", "1 request(s) timed out: disconnect", End::Other);
        assert_eq!(Broken::read(late), expected);
        assert_eq!(Broken::read("something else"), None);
    }

    // [PRG-133]
    #[test]
    fn a_server_that_hangs_up_at_once_wants_to_be_spoken_to_in_another_way() {
        let end = |state: &str| {
            let line = format!("a:9092/1: Disconnected: connection closed by peer (after {state})");
            Broken::read(&line).map(|broken| broken.end)
        };
        assert_eq!(
            end("0ms in state APIVERSION_QUERY"),
            Some(End::AtTheFirstQuestion)
        );
        assert_eq!(end("3ms in state UP"), Some(End::AtOnce));
        // It closed a connection that nobody used.
        assert_eq!(end("600000ms in state UP"), None);
        assert_eq!(
            end("600000ms in state UP, 3 identical error(s) suppressed"),
            None
        );
    }

    // [PRG-130]
    #[test]
    fn a_server_that_is_away_is_said_after_a_while_and_when_it_is_back() {
        let start = Instant::now();
        let notices = Notices::default();
        let mut servers = Servers::new("a:9092");
        let mut broker = Broker {
            nodename: "a:9092".to_owned(),
            ..Broker::default()
        };
        assert!(servers.failed(REFUSED, start).is_some());
        servers.look([&broker].into_iter(), &notices, start + AWAY / 2);
        assert_eq!(notices.next_now(), None);
        servers.look([&broker].into_iter(), &notices, start + AWAY);
        assert_eq!(servers.problems(start + AWAY).len(), 0);
        assert_eq!(servers.problems(start + PROBLEM).len(), 1);
        broker.state = UP.to_owned();
        let later = start + AWAY + Duration::from_secs(5);
        servers.look([&broker].into_iter(), &notices, later);
        assert!(servers.reason().is_none());
        let said = || notices.next_now().map(|notice| notice.to_string());
        assert_eq!(
            [said(), said(), said()],
            [
                Some(
                    "kafka: a server does not answer server=a:9092 seconds=10 reason=nothing is \
                     listening there, so the connection was refused next=it is tried again until \
                     it answers"
                        .to_owned()
                ),
                Some("kafka: a server answers again server=a:9092 seconds=15".to_owned()),
                None,
            ]
        );
    }

    // [PRG-130]
    #[test]
    fn a_server_that_nobody_asks_for_any_more_is_forgotten() {
        let start = Instant::now();
        let notices = Notices::default();
        let mut servers = Servers::new("b:9092,c:9092");
        let reason = servers.failed(REFUSED, start);
        let text = reason.map(|reason| reason.text).unwrap_or_default();
        assert!(
            text.contains("this address came from the other servers"),
            "{text}"
        );
        // It can be missing in what is counted while all servers are away.
        servers.look([].into_iter(), &notices, start + FORGOTTEN / 2);
        assert!(servers.reason().is_some());
        servers.look([].into_iter(), &notices, start + FORGOTTEN);
        assert!(servers.reason().is_none());
    }
}
