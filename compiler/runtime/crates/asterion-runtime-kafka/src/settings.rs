//! What `KafkaClient.open` and `KafkaMembership` of `std/net/kafka` say: how to reach the servers, and which messages to read.

use std::time::Duration;
use std::{env, fs};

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
pub(crate) const LOOK_FOR_PARTITIONS: Duration = Duration::from_secs(30);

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
    /// A certificate with those that signed it, and its key, in the format PEM.
    Certificate(String, String),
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
            Login::Nobody | Login::Certificate(..) => return None,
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
    /// The file with the roots to trust instead of those of the system, and its text in the format PEM.
    roots: Option<(String, String)>,
    pub(crate) limit: Duration,
}

impl Settings {
    /// The settings that a program gives: a text, a `Login`, an `Option[String]`, and microseconds.
    pub(crate) fn from_objects(
        servers: u64,
        login: u64,
        roots: u64,
        within: u64,
    ) -> Result<Settings, Problem> {
        let name = || text::string(objects::field(login, 0));
        // The second part is a `Secret`.
        let secret = || text::string(objects::field(objects::field(login, 1), 0));
        let login = match messages::tag(login) {
            0 => Login::Nobody,
            1 => Login::Plain(name(), secret()),
            2 => Login::Scram256(name(), secret()),
            3 => Login::Scram512(name(), secret()),
            _ => Login::Certificate(name(), secret()),
        };
        let made = Settings::new(&text::string(servers), login, Duration::from_micros(within))?;
        let roots = messages::some_text(roots).map(|path| match fs::read_to_string(&path) {
            Ok(text) => Ok((path, text)),
            Err(error) => {
                let message = format!("the file `{path}` with the roots cannot be read: {error}");
                Err(Problem::NotConnected(message))
            }
        });
        Ok(Settings {
            roots: roots.transpose()?,
            ..made
        })
    }

    /// The settings for servers. Connections are encrypted unless the servers say otherwise.
    pub(crate) fn new(servers: &str, login: Login, limit: Duration) -> Result<Settings, Problem> {
        let plain = servers.strip_prefix(NOT_ENCRYPTED);
        let list = plain.unwrap_or(servers);
        let is_empty = list.split(',').all(|server| server.trim().is_empty());
        if is_empty || list.contains("://") {
            let message = "the servers cannot be read; they look like `host:9092,other:9092`, \
                           with `plaintext://` in front if the connections are not encrypted";
            return Err(Problem::NotConnected(message.to_owned()));
        }
        // The client would look for a server with this name, and say it with the password.
        if list.contains('@') {
            let message = "the servers cannot have a name and a password in front, as a URL has; \
                           `login` of `kafka.connect` takes them";
            return Err(Problem::NotConnected(message.to_owned()));
        }
        // Nobody would ask for it, and the program would be let in as nobody or not at all.
        if plain.is_some() && matches!(login, Login::Certificate(..)) {
            let message = "a certificate is only shown on an encrypted connection: leave out \
                           `plaintext://`, or take another `login`";
            return Err(Problem::NotConnected(message.to_owned()));
        }
        Ok(Settings {
            servers: list.to_owned(),
            is_encrypted: plain.is_none(),
            login,
            roots: None,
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
        if let (Some((_, roots)), true) = (&self.roots, self.is_encrypted) {
            config.set("ssl.ca.pem", roots);
        } else if self.is_encrypted {
            let roots = root_certificates();
            config.set("ssl.ca.location", roots.as_deref().unwrap_or("probe"));
        }
        if let Login::Certificate(chain, key) = &self.login {
            config
                .set("ssl.certificate.pem", chain)
                .set("ssl.key.pem", key);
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

    /// The client of someone who reads a topic with so many partitions, but is in no group.
    pub(crate) fn reader(&self, partitions: usize) -> ClientConfig {
        let mut config = self.reading(partitions);
        config
            .set("enable.partition.eof", "true")
            // `librdkafka` reads nothing without one. The servers never hear of it, because a reader
            // asks for its partitions itself and notes nothing.
            .set("group.id", name::of_program());
        config
    }

    /// The client of a member of a group whose topics have so many partitions. It tells the servers
    /// nothing on its own about what is done.
    pub(crate) fn member(&self, group: &Group, partitions: usize) -> ClientConfig {
        let mut config = self.reading(partitions);
        config
            .set("group.id", &group.name)
            .set("session.timeout.ms", millis(group.silence))
            .set("heartbeat.interval.ms", millis(group.silence / WORDS))
            // Only the partitions that go to another member stop meanwhile.
            .set("partition.assignment.strategy", "cooperative-sticky");
        config
    }

    /// What everybody needs who reads.
    fn reading(&self, partitions: usize) -> ClientConfig {
        let mut config = self.config();
        let share = Share::of(partitions);
        config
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
        let own = self.roots.as_ref().map(|(path, _)| path.clone());
        self.is_encrypted
            .then(|| match own.or_else(root_certificates) {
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

/// Where a group begins that the servers do not know, and someone without a group, in the order of the
/// variants of `Start`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    Oldest,
    Newest,
    /// With the first message of each partition that has this time, in milliseconds since the start of
    /// 1970, or a later one.
    Since(i64),
}

impl Start {
    /// From a `Time`, which counts microseconds. Kafka has milliseconds, and no message before the time
    /// may come, so a part of one counts as a whole.
    const fn since(micros: i64) -> Start {
        let part = if micros.rem_euclid(1000) == 0 { 0 } else { 1 };
        Start::Since(micros.div_euclid(1000) + part)
    }

    pub(crate) fn from_object(start: u64) -> Start {
        match messages::tag(start) {
            0 => Start::Oldest,
            1 => Start::Newest,
            _ => Start::since(objects::field(start, 0).cast_signed()),
        }
    }
}

/// Which messages a member reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Group {
    pub(crate) name: String,
    pub(crate) topics: Vec<String>,
    pub(crate) start: Start,
    /// How long the program may work on a message, after which it is cancelled.
    pub(crate) within: Duration,
    /// Another topic that has to be there.
    pub(crate) set_aside: Option<String>,
    /// After what time without a word of it this member counts as gone.
    pub(crate) silence: Duration,
}

impl Group {
    /// The group in a `Membership` of the program.
    pub(crate) fn from_object(group: u64) -> Group {
        let topics = messages::elements(objects::field(group, 1));
        Group {
            name: text::string(objects::field(group, 0)),
            topics: topics.into_iter().map(text::string).collect(),
            start: Start::from_object(objects::field(group, 2)),
            within: Duration::from_micros(objects::field(group, 3)),
            set_aside: messages::some_text(objects::field(group, 4)),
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

    // [PRG-227]
    #[test]
    fn a_time_in_microseconds_becomes_the_first_millisecond_that_is_not_before_it() {
        let times = [1_798_000_000_000_000, 1, -1, 1000, 0];
        let starts = times.map(Start::since);
        let expected = [1_798_000_000_000, 1, 0, 1, 0].map(Start::Since);
        assert_eq!(starts, expected);
    }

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
        for servers in [
            "",
            " ",
            ",",
            "plaintext:// , ",
            "plaintext://",
            "http://a:9092",
        ] {
            assert!(
                matches!(settings(servers), Err(Problem::NotConnected(_))),
                "{servers}"
            );
        }
    }

    // [PRG-31]
    #[test]
    fn a_password_in_the_servers_is_a_failure_that_does_not_show_it() {
        for servers in ["ada:secret@a:9092", "plaintext://ada:secret@a:9092,b:9092"] {
            let Err(Problem::NotConnected(message)) = settings(servers) else {
                panic!("{servers}");
            };
            assert!(message.contains("`login`") && !message.contains("secret"));
        }
    }

    // [PRG-31]
    #[test]
    fn a_certificate_needs_an_encrypted_connection() {
        let made = |servers| {
            let login = Login::Certificate("chain".to_owned(), "key".to_owned());
            Settings::new(servers, login, Duration::ZERO)
        };
        assert!(made("a:9092").is_ok());
        let Err(Problem::NotConnected(message)) = made("plaintext://a:9092") else {
            panic!("it connects without showing the certificate");
        };
        assert!(message.contains("`plaintext://`"));
    }

    // [PRG-31]
    #[test]
    fn every_kind_of_login_gives_settings_that_the_client_takes() -> Result<(), Problem> {
        let (user, password) = ("ada".to_owned(), "secret".to_owned());
        let group = Group {
            name: "billing".to_owned(),
            topics: Vec::new(),
            start: Start::Oldest,
            within: Duration::from_secs(60),
            set_aside: None,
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
