//! `Options` and `Group` of `std/kafka`: how to reach the servers, and which messages to read.

use std::env;
use std::time::Duration;

use asterion_runtime_io::machine::name;
use asterion_runtime_objects::objects;
use asterion_runtime_values::text;
use rdkafka::ClientConfig;
use rdkafka::config::RDKafkaLogLevel;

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

/// How many bytes messages can have that are sent together, as in the clients in Java. A topic refuses a
/// whole batch that is larger than its `max.message.bytes`, so with larger ones, many small messages
/// could be too large for a topic that takes each of them.
pub(crate) const BATCH: usize = 16_384;

/// The size of the largest message that is sent at all. What a topic takes is a setting of its own, and
/// its server says so, but it closes the connection without a word for more than this.
const LARGEST: &str = "100000000";

/// How many bytes of messages wait for a member at most, in all of its partitions together, before it
/// asks for no more. Each partition has a part of it, so that all of them have some, but at least so much
/// that the next batch is there in time.
pub(crate) const READ_AHEAD: usize = 64 << 20;
const MOST_FOR_PARTITION: usize = 1 << 20;
const LEAST_FOR_PARTITION: usize = 32 << 10;

/// What `librdkafka` needs to remember a message that waits, as in our change to it, and how many can
/// wait in a partition: more make reading no faster.
pub(crate) const PER_MESSAGE: usize = 256;
const MOST_MESSAGES: usize = 20_000;

/// How often the client asks which partitions there are, so that new ones are read soon.
const LOOK_FOR_PARTITIONS: Duration = Duration::from_secs(30);

/// How often `librdkafka` counts what it does. The counts show servers that are away, how much is left
/// to read, and a kind of damage that nothing else shows (`stalls.rs`).
pub(crate) const COUNT: Duration = Duration::from_secs(5);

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
    pub(crate) servers: String,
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
            .set("client.id", name::of_program_and_machine())
            .set("socket.keepalive.enable", "true")
            .set("enable.metrics.push", "false")
            .set("allow.auto.create.topics", "false")
            .set("topic.metadata.refresh.interval.ms", millis(LOOK_FOR_PARTITIONS))
            // `librdkafka` waits for up to 10 seconds, so a message for which no more than 30 are left
            // could be late although the server is back.
            .set("reconnect.backoff.max.ms", "1000")
            .set("statistics.interval.ms", millis(COUNT))
            // From here on, the log says why a connection ended.
            .set_log_level(RDKafkaLogLevel::Info);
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
            let roots = root_certificates();
            config.set("ssl.ca.location", roots.as_deref().unwrap_or("probe"));
        }
        config
    }

    /// The client that sends messages, and that asks the servers about topics. All replicas keep a
    /// message before it counts as sent, and one that is sent again after a lost answer is not kept
    /// twice.
    pub(crate) fn producer(&self) -> ClientConfig {
        let mut config = self.config();
        let request = REQUEST.min(self.limit / 2);
        let connect = CONNECT.min(request);
        let find_topic = FIND_TOPIC.min(self.limit / 2);
        config
            .set("socket.timeout.ms", millis(request))
            .set("socket.connection.setup.timeout.ms", millis(connect))
            .set("acks", "all")
            .set("enable.idempotence", "true")
            .set("linger.ms", "0")
            .set("batch.size", BATCH.to_string())
            .set("message.max.bytes", LARGEST)
            .set("compression.type", "lz4")
            .set("delivery.timeout.ms", millis(self.limit))
            .set("topic.metadata.propagation.max.ms", millis(find_topic))
            // The one of the clients in Java, so that a key has the same partition for all.
            .set("partitioner", "murmur2_random")
            // It is also asked where partitions end. The end behind a transaction that is still open
            // is the one that nothing lies beyond (`starts.rs`).
            .set("isolation.level", "read_uncommitted");
        config
    }

    /// The client of a member of a group whose topics have so many partitions. It tells the servers
    /// nothing on its own about what is done.
    pub(crate) fn member(&self, group: &Group, partitions: usize) -> ClientConfig {
        let mut config = self.config();
        let share = Share::of(partitions);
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
            // Only the partitions that go to another member stop meanwhile.
            .set("partition.assignment.strategy", "cooperative-sticky")
            .set("queued.min.messages", share.messages.to_string())
            .set("queued.max.messages.kbytes", (share.bytes >> 10).to_string())
            .set("max.partition.fetch.bytes", share.bytes.to_string())
            // Our change to `librdkafka` keeps a consumer to it (`patches/`).
            .set("queue.buffering.max.kbytes", (READ_AHEAD >> 10).to_string())
            // How long a partition of which enough waits is not looked at.
            .set("fetch.queue.backoff.ms", "10");
        config
    }

    /// Where the root certificates come from that the servers are checked against, for a person.
    /// `None` without TLS.
    pub(crate) fn roots(&self) -> Option<String> {
        self.is_encrypted.then(|| match root_certificates() {
            Some(path) => format!("`{path}`"),
            None => "the usual places of this machine".to_owned(),
        })
    }
}

/// What waits of one partition before the program wants it. `librdkafka` asks for more while less than
/// this waits, and gets as much again at most, or one batch if that is larger.
struct Share {
    bytes: usize,
    messages: usize,
}

impl Share {
    /// The share of a partition when a member has so many of them.
    fn of(partitions: usize) -> Share {
        let most = READ_AHEAD / 2 / partitions.max(1);
        Share {
            bytes: most.clamp(LEAST_FOR_PARTITION, MOST_FOR_PARTITION),
            messages: (most / PER_MESSAGE).clamp(1, MOST_MESSAGES),
        }
    }
}

fn millis(time: Duration) -> String {
    time.as_millis().to_string()
}

/// Where the root certificates are: the file that `SSL_CERT_FILE` names or the folder of
/// `SSL_CERT_DIR` if either is set, or else nothing, and `librdkafka` looks in the usual places
/// (`probe`). OpenSSL is built into this program, so it knows none of the system.
fn root_certificates() -> Option<String> {
    let named = ["SSL_CERT_FILE", "SSL_CERT_DIR"].into_iter();
    let mut named = named.filter_map(|name| env::var(name).ok());
    named.find(|path| !path.is_empty())
}

/// Where a group begins that the servers do not know, in the order of the variants of `Start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    Oldest,
    Newest,
    /// With the first message of each partition that has this time, in milliseconds since the start of
    /// 1970, or a later one.
    Since(i64),
}

/// Which messages a member reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) name: String,
    pub(crate) topics: Vec<String>,
    pub(crate) start: Start,
    /// After what time without a word of it this member counts as gone.
    pub(crate) silence: Duration,
}

impl Group {
    /// The group in a `Group` of the program.
    pub(crate) fn from_object(group: u64) -> Group {
        let topics = messages::elements(objects::field(group, 1));
        let start = objects::field(group, 2);
        Group {
            name: text::string(objects::field(group, 0)),
            topics: topics.into_iter().map(text::string).collect(),
            start: match messages::tag(start) {
                0 => Start::Oldest,
                1 => Start::Newest,
                _ => Start::Since(objects::field(start, 0).cast_signed()),
            },
            silence: SILENCE,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        Group, LEAST_FOR_PARTITION, Login, MOST_FOR_PARTITION, READ_AHEAD, SHORTEST, SILENCE,
        Settings, Share, Start,
    };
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
            start: Start::Oldest,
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
                for config in [
                    made.producer(),
                    made.member(&group, 3),
                    made.member(&group, 9999),
                ] {
                    let checked = config.create_native_config();
                    assert!(checked.is_ok(), "{servers} {login:?}");
                }
            }
        }
        Ok(())
    }

    // [PRG-31]
    #[test]
    fn what_is_read_ahead_has_a_limit_for_all_partitions_together() {
        for partitions in [1, 8, 32, 200, 1000] {
            let share = Share::of(partitions);
            // As much again can be on the way.
            assert!(share.bytes * 2 * partitions <= READ_AHEAD, "{partitions}");
        }
        assert_eq!(Share::of(0).bytes, MOST_FOR_PARTITION);
        // With very many partitions, each still has room for a small batch.
        assert_eq!(Share::of(100_000).bytes, LEAST_FOR_PARTITION);
    }
}
