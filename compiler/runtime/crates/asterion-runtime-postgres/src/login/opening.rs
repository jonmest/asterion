//! Opens a connection to the first server of an address that will do.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use asterion_runtime_database::Problem;
use asterion_runtime_io::machine::name;
use asterion_runtime_io::names::{self, Unknown};
use bytes::BytesMut;
use postgres_protocol::message::frontend;
use ring::rand::{SecureRandom, SystemRandom};
use rustls::ClientConfig;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UnixStream};
use tokio::time::{self, Instant};

use super::password::Login;
use super::stream::{self, Stream};
use super::tls;
use crate::address::{Host, Order, Place, Start, Target, Wanted};
use crate::connection::{Connection, Key, Way};
use crate::problems::{Gone, Trouble};
use crate::wire::{Incoming, ServerError, Statement};

/// The least time that one of several servers has to answer.
const LEAST: Duration = Duration::from_secs(1);

/// Why no connection was opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unopened {
    /// The server is not there or not ready. It can be soon.
    NotYet(String),
    /// A server did not answer in the time that it had.
    Late(String),
    /// The server has as many connections as it can. One that is given back will do as well.
    Full(String),
    /// Trying again does not help.
    Never(Problem),
}

impl From<Trouble> for Unopened {
    fn from(trouble: Trouble) -> Unopened {
        Unopened::NotYet(match trouble {
            Trouble::Gone(Gone { place, why, words }) => match words {
                Some(words) => return Unopened::refused(&place, *words),
                None => format!("{place}: {why}"),
            },
            Trouble::Refused(error) => error.message,
            Trouble::Unsent(problem) => problem.message().to_owned(),
            Trouble::TooLarge(_) => "the answer of the server is too large".to_owned(),
        })
    }
}

impl Unopened {
    /// The failure of a login.
    fn refused(place: &str, error: ServerError) -> Unopened {
        let message = format!("{place}: {}", error.message);
        // A pooler has one code for everything, also for what is wrong with the address.
        let is_wrong = ["unsupported startup parameter", "no such ", "SASL "]
            .iter()
            .any(|start| error.message.starts_with(start));
        match error.code.as_str() {
            // It starts or stops, or it lost its own connection.
            "57P01" | "57P02" | "57P03" | "08000" | "08001" | "08004" | "08006" | "08P01"
            | "58000"
                if !is_wrong =>
            {
                Unopened::NotYet(message)
            }
            "53300" => Unopened::Full(message),
            _ => Unopened::Never(Problem::Rejected {
                code: error.code,
                message,
            }),
        }
    }
}

/// Opens a connection. Each server of the address has a part of the time until `until`.
pub(crate) async fn open(target: &Target, until: Instant) -> Result<Connection, Unopened> {
    let config = tls::config(target).map_err(Unopened::Never)?;
    let opening = Opening { target, config };
    let mut last = opening.first(target.wanted, until).await;
    if target.wanted == Wanted::PreferStandby && last.is_err() {
        last = opening.first(Wanted::Any, until).await;
    }
    last
}

/// Why none of several servers would do.
#[derive(Default)]
struct Problems {
    texts: Vec<String>,
    kind: Kind,
}

/// What several problems are together: the last one of these that is among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
enum Kind {
    #[default]
    NotYet,
    Late,
    Full,
}

impl Problems {
    /// Adds one, or fails with it if it is the same for all servers.
    fn add(&mut self, unopened: Unopened) -> Result<(), Unopened> {
        let (kind, text) = match unopened {
            Unopened::Never(_) => return Err(unopened),
            Unopened::NotYet(text) => (Kind::NotYet, text),
            Unopened::Late(text) => (Kind::Late, text),
            Unopened::Full(text) => (Kind::Full, text),
        };
        self.kind = self.kind.max(kind);
        if self.texts.last() != Some(&text) {
            self.texts.push(text);
        }
        Ok(())
    }

    fn all(self) -> Unopened {
        let text = self.texts.join("; ");
        match self.kind {
            Kind::NotYet => Unopened::NotYet(text),
            Kind::Late => Unopened::Late(text),
            Kind::Full => Unopened::Full(text),
        }
    }
}

/// The settings of a connection that is being opened.
struct Opening<'target> {
    target: &'target Target,
    config: Option<Arc<ClientConfig>>,
}

impl Opening<'_> {
    /// The first server that will do.
    async fn first(&self, wanted: Wanted, until: Instant) -> Result<Connection, Unopened> {
        let mut problems = Problems::default();
        let places = self.places();
        let mut left = places.len();
        for place in places {
            let ways = match ways(place, share(until, left)).await {
                Ok(ways) => ways,
                Err(unopened) => {
                    problems.add(unopened)?;
                    Vec::new()
                }
            };
            left += ways.len();
            for way in ways {
                let most = self.target.within.unwrap_or(Duration::MAX);
                let within = share(until, left).min(most);
                left = left.saturating_sub(1);
                let shown = way.place.shown();
                if within.is_zero() {
                    // Finding the server, or those before it, took all of the time.
                    problems.add(Unopened::Late(format!(
                        "{shown}: no time was left to ask it"
                    )))?;
                    continue;
                }
                let seconds = within.as_secs_f64();
                let late = || Unopened::Late(format!("{shown}: no answer within {seconds:.1}s"));
                let opened = time::timeout(within, self.one(way, wanted)).await;
                match opened.unwrap_or_else(|_| Err(late())) {
                    Ok(connection) => return Ok(connection),
                    Err(unopened) => problems.add(unopened)?,
                }
            }
            left = left.saturating_sub(1);
        }
        Err(problems.all())
    }

    /// The servers in the order in which they are tried now.
    fn places(&self) -> Vec<&Place> {
        let mut places: Vec<&Place> = self.target.places.iter().collect();
        if self.target.order == Order::Random {
            let random = SystemRandom::new();
            for end in (1..places.len()).rev() {
                let mut bytes = [0; 4];
                if random.fill(&mut bytes).is_ok() {
                    let number = usize::try_from(u32::from_le_bytes(bytes)).unwrap_or(0);
                    places.swap(end, number % (end + 1));
                }
            }
        }
        places
    }

    /// Opens a connection to one server and looks whether it will do.
    async fn one(&self, way: Way, wanted: Wanted) -> Result<Connection, Unopened> {
        let shown = way.place.shown();
        let (stream, end_point) = self.stream(&way).await?;
        let mut connection = Connection::new(stream, way);
        self.greet(&mut connection)?;
        connection.send().await?;
        let login = Login::new(self.target, end_point);
        login.run(&mut connection).await?;
        loop {
            match connection.next().await? {
                Incoming::Key { process, secret } => connection.key = Key { process, secret },
                Incoming::Ready(_) => break,
                Incoming::Failed(error) => return Err(connection.refused(error).into()),
                Incoming::Asks(_)
                | Incoming::Setting { .. }
                | Incoming::Places(_)
                | Incoming::Columns(_)
                | Incoming::NoColumns
                | Incoming::Row(_)
                | Incoming::Paused
                | Incoming::Completed(_)
                | Incoming::Notified(_)
                | Incoming::WantsRows
                | Incoming::Nothing => return Err(connection.foreign().into()),
            }
        }
        if fits(&mut connection, wanted).await? {
            connection.be_watched().await?;
            return Ok(connection);
        }
        connection.close();
        Err(Unopened::NotYet(format!(
            "{shown}: the server is {}",
            other_than(wanted)
        )))
    }

    /// Says who wants which database.
    fn greet(&self, connection: &mut Connection) -> Result<(), Unopened> {
        let target = self.target;
        let application = target.application.clone().unwrap_or_else(name::of_program);
        let mut given = vec![
            ("user", target.user.as_str()),
            ("database", target.name.as_str()),
            ("client_encoding", "UTF8"),
        ];
        if !application.is_empty() {
            given.push(("application_name", application.as_str()));
        }
        if let Some(options) = &target.options {
            given.push(("options", options));
        }
        frontend::startup_message(given, connection.out()).map_err(|_| {
            let message = "the address has a character with the number 0";
            Unopened::Never(Problem::BadValue(message.to_owned()))
        })
    }

    /// The bytes of a connection, encrypted if the address does not say otherwise, and what its
    /// login can be bound to.
    async fn stream(&self, way: &Way) -> Result<(Stream, Option<Vec<u8>>), Unopened> {
        let shown = way.place.shown();
        let not_yet = |error: io::Error| Unopened::NotYet(format!("{shown}: {error}"));
        let (name, number) = match (&way.place.host, way.number) {
            (Host::Folder(folder), _) => {
                let path = folder.join(format!(".s.PGSQL.{}", way.place.port));
                let stream = UnixStream::connect(path).await.map_err(not_yet)?;
                return Ok((Stream::Local(stream), None));
            }
            (Host::Net { .. }, None) => {
                return Err(Unopened::NotYet(format!("{shown}: there is no such host")));
            }
            (Host::Net { name, .. }, Some(number)) => (name, number),
        };
        let mut stream = TcpStream::connect(number).await.map_err(not_yet)?;
        stream::prepare(&stream, self.target.keep_alive).map_err(not_yet)?;
        let Some(config) = &self.config else {
            return Ok((Stream::Plain(stream), None));
        };
        if self.target.start == Start::Asked {
            self.ask_for_encryption(&mut stream, &shown).await?;
        }
        let encrypted = tls::encrypted(stream, name, Arc::clone(config)).await;
        let encrypted = encrypted.map_err(|error| of_handshake(&error, &shown))?;
        let end_point = tls::end_point(&encrypted);
        Ok((Stream::Encrypted(Box::new(encrypted)), end_point))
    }

    /// Asks the server whether it can encrypt the connection.
    async fn ask_for_encryption(
        &self,
        stream: &mut TcpStream,
        shown: &str,
    ) -> Result<(), Unopened> {
        let not_yet = |error: io::Error| Unopened::NotYet(format!("{shown}: {error}"));
        let mut request = BytesMut::new();
        frontend::ssl_request(&mut request);
        stream.write_all(&request).await.map_err(not_yet)?;
        // What comes after this byte is a part of the encryption, or that fails.
        let mut answer = [0];
        stream.read_exact(&mut answer).await.map_err(|error| {
            if error.kind() == io::ErrorKind::UnexpectedEof {
                return Unopened::NotYet(format!("{shown}: the server closed the connection"));
            }
            not_yet(error)
        })?;
        match answer {
            [b'S'] => Ok(()),
            [b'N'] => Err(Unopened::Never(Problem::NotConnected(format!(
                "{shown}: the server does not speak TLS; `?sslmode=disable` at the end of the \
                 address connects without it"
            )))),
            // It says that it cannot take a connection, and why, but nobody knows who says so.
            [b'E'] => Err(Unopened::NotYet(format!(
                "{shown}: the server refused the connection before it was encrypted"
            ))),
            _ => Err(Unopened::NotYet(format!(
                "{shown}: this is not a server of Postgres"
            ))),
        }
    }
}

/// The part of the time that the next of `left` tries has.
fn share(until: Instant, left: usize) -> Duration {
    let all = until.saturating_duration_since(Instant::now());
    let parts = u32::try_from(left.max(1)).unwrap_or(u32::MAX);
    (all / parts).max(LEAST).min(all)
}

/// The machines that a place stands for.
async fn ways(place: &Place, within: Duration) -> Result<Vec<Way>, Unopened> {
    let (name, number) = match &place.host {
        Host::Folder(_) => {
            return Ok(vec![Way {
                place: place.clone(),
                number: None,
            }]);
        }
        Host::Net { name, number } => (name, number.as_ref().unwrap_or(name)),
    };
    let found = time::timeout(within, names::look_up(number, place.port)).await;
    let found = match found {
        Ok(Ok(found)) => found,
        Ok(Err(Unknown::NoSuchName)) => {
            return Err(Unopened::NotYet(format!("there is no host `{name}`")));
        }
        Ok(Err(Unknown::NoAnswer)) => {
            let problem = format!("no name server says where `{name}` is");
            return Err(Unopened::NotYet(problem));
        }
        Err(_) => {
            let problem = format!("the name `{name}` was not found within {within:?}");
            return Err(Unopened::Late(problem));
        }
    };
    let ways = found.into_iter().map(|number| Way {
        place: place.clone(),
        number: Some(number),
    });
    Ok(ways.collect())
}

/// Whether a server is one that the address wants.
async fn fits(connection: &mut Connection, wanted: Wanted) -> Result<bool, Unopened> {
    if wanted == Wanted::Any {
        return Ok(true);
    }
    // Servers before 14 and some poolers do not say it at the login.
    if connection.is_standby.is_none() {
        connection.is_standby = Some(is_true(connection, "select pg_is_in_recovery()").await?);
    }
    if connection.only_reads.is_none() {
        let question = "select current_setting('default_transaction_read_only') = 'on'";
        connection.only_reads = Some(is_true(connection, question).await?);
    }
    let is_standby = connection.is_standby == Some(true);
    let only_reads = is_standby || connection.only_reads == Some(true);
    Ok(match wanted {
        Wanted::Any => true,
        Wanted::ReadWrite => !only_reads,
        Wanted::ReadOnly => only_reads,
        Wanted::Primary => !is_standby,
        Wanted::Standby | Wanted::PreferStandby => is_standby,
    })
}

/// Asks a question whose answer is a `bool`.
async fn is_true(connection: &mut Connection, question: &str) -> Result<bool, Unopened> {
    let mut statement = Statement {
        out: connection.out(),
    };
    if statement.command(question).is_err() {
        return Err(connection.foreign().into());
    }
    connection.send().await?;
    let mut is_true = false;
    loop {
        match connection.next().await? {
            Incoming::Row(row) => is_true = row.buffer().ends_with(b"t"),
            Incoming::Failed(error) => return Err(connection.refused(error).into()),
            Incoming::Ready(_) => return Ok(is_true),
            Incoming::Columns(_) | Incoming::Completed(_) | Incoming::Nothing => {}
            Incoming::Asks(_)
            | Incoming::Key { .. }
            | Incoming::Setting { .. }
            | Incoming::Places(_)
            | Incoming::NoColumns
            | Incoming::Paused
            | Incoming::Notified(_)
            | Incoming::WantsRows => return Err(connection.foreign().into()),
        }
    }
}

/// What a server is that an address does not want.
fn other_than(wanted: Wanted) -> &'static str {
    match wanted {
        Wanted::Any => "not there",
        Wanted::ReadWrite => "one that only reads",
        Wanted::ReadOnly => "one that also writes",
        Wanted::Primary => "a standby",
        Wanted::Standby | Wanted::PreferStandby => "not a standby",
    }
}

/// The problem of a connection that could not be encrypted. A certificate that is not taken is the
/// same the next time.
fn of_handshake(error: &io::Error, shown: &str) -> Unopened {
    let inner = error.get_ref().and_then(|inner| inner.downcast_ref());
    let problem = match inner {
        Some(rustls::Error::General(message)) => format!("{shown}: {message}"),
        Some(error) => format!("{shown}: the connection could not be encrypted: {error}"),
        None if error.kind() == io::ErrorKind::Other => format!("{shown}: {error}"),
        None => return Unopened::NotYet(format!("{shown}: {error}")),
    };
    Unopened::Never(Problem::NotConnected(problem))
}

/// Tells the server to stop what it does for a connection. It does not answer to this.
pub(crate) async fn stop(target: &Target, way: Way, key: Key) -> Result<(), Unopened> {
    let config = tls::config(target).map_err(Unopened::Never)?;
    let opening = Opening { target, config };
    let (mut stream, _) = opening.stream(&way).await?;
    let mut request = BytesMut::new();
    frontend::cancel_request(key.process, key.secret, &mut request);
    let shown = way.place.shown();
    let not_yet = |error: io::Error| Unopened::NotYet(format!("{shown}: {error}"));
    stream.write_all(&request).await.map_err(not_yet)?;
    stream.flush().await.map_err(not_yet)?;
    // The server closes the connection when it has passed this on.
    let mut end = [0];
    stream.read(&mut end).await.map_err(not_yet)?;
    Ok(())
}
