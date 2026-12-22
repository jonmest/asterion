//! `Options` and `Group` of `std/kafka`: how to reach the servers, and which messages to read.

use std::env;
use std::time::Duration;

use asterion_runtime_objects::objects;
use asterion_runtime_values::text;
use rdkafka::ClientConfig;

use crate::messages;
use crate::problems::Problem;

/// What stands before the servers if the connections are not encrypted, as in the settings of
/// Kafka itself.
const NOT_ENCRYPTED: &str = "plaintext://";

/// The shortest limit, which leaves time for one attempt.
const SHORTEST: Duration = Duration::from_secs(2);

/// How long one attempt to connect may take at most, one request, and finding a topic.
const CONNECT: Duration = Duration::from_secs(10);
const REQUEST: Duration = Duration::from_secs(30);
const FIND_TOPIC: Duration = Duration::from_secs(5);

/// How many bytes of messages may wait for a member, in units of 1024 bytes, and up to how many
/// messages of a partition are asked for before the program wants them.
const WAITING_KBYTES: &str = "16384";
const WAITING_MESSAGES: &str = "1000";

/// How long the servers wait for a word of a member before they give its partitions to others, and
/// how many words it says in that time. A program that crashed says none. The answer to a word is
/// also how a member hears that the group shares out its partitions again, which cannot end before
/// every member has heard of it.
const SILENCE: Duration = Duration::from_secs(45);
const WORDS: u32 = 45;

/// The user and the password of a program: the variants of `Login`, in the order of its
/// declaration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Login {
    Nobody,
    Plain(String, String),
    Scram256(String, String),
    Scram512(String, String),
}

/// The parts of a login that has some, with the name of its kind in Kafka.
struct LoginParts<'login> {
    mechanism: &'static str,
    user: &'login str,
    password: &'login str,
}

impl Login {
    fn parts(&self) -> Option<LoginParts<'_>> {
        let (mechanism, user, password) = match self {
            Login::Nobody => return None,
            Login::Plain(user, password) => ("PLAIN", user, password),
            Login::Scram256(user, password) => ("SCRAM-SHA-256", user, password),
            Login::Scram512(user, password) => ("SCRAM-SHA-512", user, password),
        };
        Some(LoginParts {
            mechanism,
            user,
            password,
        })
    }
}

/// How to reach the servers, and how long to try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Settings {
    /// The servers, with commas between them.
    servers: String,
    pub(crate) is_encrypted: bool,
    login: Login,
    pub(crate) limit: Duration,
}

impl Settings {
    /// The settings of an `Options` of the program.
    pub(crate) fn from_object(options: u64) -> Result<Settings, Problem> {
        let login = objects::field(options, 1);
        let part = |position| text::string(objects::field(login, position));
        let login = match messages::tag(login) {
            0 => Login::Nobody,
            1 => Login::Plain(part(0), part(1)),
            2 => Login::Scram256(part(0), part(1)),
            _ => Login::Scram512(part(0), part(1)),
        };
        Settings::new(
            &text::string(objects::field(options, 0)),
            login,
            Duration::from_millis(objects::field(options, 2)),
        )
    }

    /// The settings for servers. Connections are encrypted unless the servers say otherwise.
    pub(crate) fn new(servers: &str, login: Login, limit: Duration) -> Result<Settings, Problem> {
        let plain = servers.strip_prefix(NOT_ENCRYPTED);
        let list = plain.unwrap_or(servers);
        if list.trim().is_empty() || list.contains("://") {
            let message = "the servers cannot be read; they look like `host:9092,other:9092`, \
                           with `plaintext://` in front if the connections are not encrypted";
            return Err(Problem::NotConnected(message.to_owned()));
        }
        Ok(Settings {
            servers: list.to_owned(),
            is_encrypted: plain.is_none(),
            login,
            limit: limit.max(SHORTEST),
        })
    }

    /// What every client needs to connect.
    fn config(&self) -> ClientConfig {
        let mut config = ClientConfig::new();
        config
            .set("bootstrap.servers", &self.servers)
            .set("client.id", "asterion")
            .set("socket.keepalive.enable", "true")
            .set("enable.metrics.push", "false")
            .set("allow.auto.create.topics", "false");
        let login = self.login.parts();
        let protocol = match (&login, self.is_encrypted) {
            (None, false) => "plaintext",
            (None, true) => "ssl",
            (Some(_), false) => "sasl_plaintext",
            (Some(_), true) => "sasl_ssl",
        };
        config.set("security.protocol", protocol);
        if let Some(LoginParts {
            mechanism,
            user,
            password,
        }) = login
        {
            config
                .set("sasl.mechanism", mechanism)
                .set("sasl.username", user)
                .set("sasl.password", password);
        }
        // `librdkafka` always checks the certificate of the server and its name.
        if self.is_encrypted {
            config.set("ssl.ca.location", root_certificates());
        }
        config
    }

    /// `config` with the time limits of the program.
    fn limited(&self) -> ClientConfig {
        let mut config = self.config();
        let request = REQUEST.min(self.limit / 2);
        let connect = CONNECT.min(request);
        config
            .set("socket.timeout.ms", millis(request))
            .set("socket.connection.setup.timeout.ms", millis(connect));
        config
    }

    /// The client that asks a server once whether it is there.
    pub(crate) fn asker(&self) -> ClientConfig {
        self.limited()
    }

    /// The client that sends messages. All replicas keep a message before it counts as sent, and
    /// one that is sent again after a lost answer is not kept twice.
    pub(crate) fn producer(&self) -> ClientConfig {
        let mut config = self.limited();
        let find_topic = FIND_TOPIC.min(self.limit / 2);
        config
            .set("acks", "all")
            .set("enable.idempotence", "true")
            .set("linger.ms", "0")
            .set("delivery.timeout.ms", millis(self.limit))
            .set("topic.metadata.propagation.max.ms", millis(find_topic))
            // The one of the clients in Java, so that a key has the same partition for all.
            .set("partitioner", "murmur2_random");
        config
    }

    /// The client of a member of a group. It tells the servers nothing on its own about what is done.
    pub(crate) fn member(&self, group: &Group) -> ClientConfig {
        let mut config = self.config();
        config
            .set("group.id", &group.name)
            .set("session.timeout.ms", millis(group.silence))
            .set("heartbeat.interval.ms", millis(group.silence / WORDS))
            // Where the servers know no place, or one whose message they deleted, no message may be
            // left out. A group that wants only the newest ones notes places before (`starts.rs`).
            .set("auto.offset.reset", "earliest")
            .set("enable.auto.commit", "false")
            // When a connection breaks, `librdkafka` needs about half a second to find the server of
            // the group again. A request that it repeats sooner breaks the new connection too.
            .set("retry.backoff.ms", "1000")
            .set("isolation.level", "read_committed")
            // The checksum of every batch, which `librdkafka` leaves out otherwise.
            .set("check.crcs", "true")
            // What is counted shows a kind of damage that nothing else does (`stalls.rs`).
            .set("statistics.interval.ms", "5000")
            // Only the partitions that go to another member stop meanwhile.
            .set("partition.assignment.strategy", "cooperative-sticky")
            .set("queued.min.messages", WAITING_MESSAGES)
            .set("queued.max.messages.kbytes", WAITING_KBYTES);
        config
    }
}

fn millis(time: Duration) -> String {
    time.as_millis().to_string()
}

/// Where the root certificates are: the file that `SSL_CERT_FILE` names or the folder of
/// `SSL_CERT_DIR` if either is set, or else `probe`, with which `librdkafka` looks in the usual
/// places. OpenSSL is built into this program, so it knows none of the system.
fn root_certificates() -> String {
    let named = ["SSL_CERT_FILE", "SSL_CERT_DIR"].into_iter();
    let mut named = named.filter_map(|name| env::var(name).ok());
    let named = named.find(|path| !path.is_empty());
    named.unwrap_or_else(|| "probe".to_owned())
}

/// Which messages a member reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) name: String,
    pub(crate) topics: Vec<String>,
    /// Whether a group that is new starts with the messages that are there already.
    pub(crate) from_oldest: bool,
    /// After what time without a word of it this member counts as gone.
    pub(crate) silence: Duration,
}

impl Group {
    /// The group in a `Group` of the program.
    pub(crate) fn from_object(group: u64) -> Group {
        let topics = messages::elements(objects::field(group, 1));
        Group {
            name: text::string(objects::field(group, 0)),
            topics: topics.into_iter().map(text::string).collect(),
            from_oldest: messages::tag(objects::field(group, 2)) == 0,
            silence: SILENCE,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Group, Login, SHORTEST, SILENCE, Settings};
    use crate::problems::Problem;

    fn settings(servers: &str) -> Result<Settings, Problem> {
        Settings::new(servers, Login::Nobody, Duration::ZERO)
    }

    // [PRG-31]
    #[test]
    fn only_servers_that_say_so_are_not_encrypted() {
        let is_encrypted = |servers| settings(servers).map(|settings| settings.is_encrypted);
        assert_eq!(is_encrypted("a:9092,b:9092"), Ok(true));
        assert_eq!(is_encrypted("plaintext://a:9092"), Ok(false));
        assert_eq!(settings("a:1").map(|made| made.limit), Ok(SHORTEST));
    }

    // [PRG-31]
    #[test]
    fn servers_that_cannot_be_read_are_a_failure() {
        for servers in ["", " ", "plaintext://", "http://a:9092"] {
            assert!(
                matches!(settings(servers), Err(Problem::NotConnected(_))),
                "{servers}"
            );
        }
    }

    // [PRG-31]
    #[test]
    fn every_kind_of_login_gives_settings_that_the_client_takes() -> Result<(), Problem> {
        let (user, password) = ("ada".to_owned(), "secret".to_owned());
        let group = Group {
            name: "billing".to_owned(),
            topics: Vec::new(),
            from_oldest: true,
            silence: SILENCE,
        };
        for login in [
            Login::Nobody,
            Login::Plain(user.clone(), password.clone()),
            Login::Scram256(user.clone(), password.clone()),
            Login::Scram512(user, password),
        ] {
            for servers in ["a:9092", "plaintext://a:9092"] {
                let made = Settings::new(servers, login.clone(), Duration::from_secs(30))?;
                for config in [made.asker(), made.producer(), made.member(&group)] {
                    let checked = config.create_native_config();
                    assert!(checked.is_ok(), "{servers} {login:?}");
                }
            }
        }
        Ok(())
    }
}
