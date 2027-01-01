//! A statement and its answer.
//!
//! The first time that a text comes, the server is asked for the types of its values and columns,
//! and the statement goes on after the answer, all in one transaction of the server. After that,
//! everything goes in one packet, and the server says with the answer what is in it. So a table
//! that was changed meanwhile is no failure.

use std::sync::Arc;

use asterion_runtime_database::{Answer, Problem, Value};

use super::kinds;
use super::link::{After, Connection, Form, Work};
use super::memory::{Known, Memory, Route};
use super::reading::Reading;
use crate::problems::{Stage, Trouble};
use crate::sql::{self, Manners};
use crate::value::encode;
use crate::wire::{Given, Incoming, MOST_VALUES, Status, Unwritable};

/// Lets the server ask an idle program after 15 seconds whether it is there, three times, and give up what it sent
/// after a minute without an answer. A time that is shorter already stays, and 0 stands for none. The view
/// `pg_settings` would be the longer half of a login. While it works on a statement or waits for a lock, it only
/// looks at the connection if it is asked to, each ten seconds. The setting is there from version 14 on, has its unit
/// in its text, and only a server on Linux surely takes it.
const WATCHED: &str = "select pg_catalog.set_config(name, most::text, false) \
    from (values ('tcp_keepalives_idle', 15), ('tcp_keepalives_interval', 5), \
    ('tcp_keepalives_count', 3), ('tcp_user_timeout', 60000), \
    ('client_connection_check_interval', 10000)) wanted (name, most) \
    where case when name like 'client%' \
    then pg_catalog.current_setting(name, true) = '0' and pg_catalog.version() like '%linux%' \
    else coalesce(nullif(pg_catalog.current_setting(name, true), '0')::int8, 9999999) > most end";

/// A statement whose whole answer is read.
pub(crate) struct Ask<'work> {
    pub(crate) text: &'work str,
    pub(crate) values: &'work [Value],
    pub(crate) memory: &'work Memory,
}

/// Commands without values, whose answer does not matter.
pub(crate) struct Command<'work> {
    pub(crate) text: &'work str,
    pub(crate) memory: &'work Memory,
}

/// How the rows of a statement come.
#[derive(Debug, Clone, Copy)]
pub(super) struct Portal<'work> {
    /// The name under which the rows wait, or empty.
    pub(super) name: &'work str,
    /// How many rows come at first, or 0 for all.
    pub(super) rows: i32,
}

impl Work for Ask<'_> {
    type Output = Answer;

    async fn run(&mut self, connection: &mut Connection) -> Result<Answer, Trouble> {
        connection.settle(self.memory).await?;
        let mut reading = Reading::default();
        let known = self.memory.statement(self.text);
        if let Some(known) = known.filter(|known| known.route == Route::AtOnce && known.manners != Manners::Temporary)
            // What does not fit is asked again, because the table can be another one now.
            && let Ok(given) = encode::given(self.values, &known.places)
        {
            leaves(connection, known.manners);
            begin(connection, self.text, &given)?;
            connection.stage = Stage::Running;
            connection.send().await?;
            reading.read(connection, self.memory, None).await?;
            self.check(connection, &mut reading, &known).await?;
        } else {
            let portal = Portal { name: "", rows: 0 };
            reading = self.steps(connection, portal).await?;
            reading.read(connection, self.memory, None).await?;
        }
        Ok(reading.answer())
    }

    fn text(&self) -> &str {
        self.text
    }

    fn values(&self) -> &[Value] {
        self.values
    }
}

impl Ask<'_> {
    /// Learns from an answer that is not what was known.
    async fn check(
        &self,
        connection: &mut Connection,
        reading: &mut Reading,
        known: &Arc<Known>,
    ) -> Result<(), Trouble> {
        if !reading.is_described() {
            let numbers: Vec<u32> = reading.fields.iter().map(|field| field.kind).collect();
            kinds::learn(connection, self.memory, &numbers).await?;
            reading.describe(self.memory);
            reading.catch_up(connection)?;
        }
        if !reading.is_binary() || !self.memory.matches(&reading.needs, &known.places) {
            self.memory.forget(self.text);
        }
        Ok(())
    }

    /// Asks for the types, and then sends the values. The answer comes next.
    pub(super) async fn steps(
        &self,
        connection: &mut Connection,
        portal: Portal<'_>,
    ) -> Result<Reading, Trouble> {
        sql::check_names(self.text).map_err(Trouble::Unsent)?;
        let manners = sql::manners(self.text).map_err(Trouble::Unsent)?;
        if connection.status == Status::Idle
            && let Some(problem) = manners.alone()
        {
            return Err(Trouble::Unsent(problem));
        }
        check_count(self.values)?;
        let mut reading = self.described(connection).await?;
        let places = self.memory.types(&reading.needs).unwrap_or_default();
        let given = match encode::given(self.values, &places) {
            Ok(given) => given,
            Err(problem) => return Err(give_up(connection, self.memory, problem).await?),
        };
        let route = if reading.is_binary() {
            Route::AtOnce
        } else {
            Route::InSteps
        };
        let forms: Vec<i16> = reading.texts.iter().map(|&text| i16::from(!text)).collect();
        leaves(connection, manners);
        let mut statement = connection.statement();
        let parsed = if reading.reparse {
            statement.parse(self.text)
        } else {
            Ok(())
        };
        let written = parsed
            .and_then(|()| statement.bind(portal.name, &given, &forms))
            .and_then(|()| statement.execute(portal.name, portal.rows));
        if let Err(Unwritable) = written {
            connection.out().clear();
            return Err(give_up(connection, self.memory, unwritable()).await?);
        }
        done(connection, portal.name);
        connection.stage = Stage::Running;
        connection.send().await?;
        let known = Known {
            places,
            route,
            manners,
        };
        self.memory.remember(self.text, known);
        reading.tag = None;
        Ok(reading)
    }

    /// The types of the values and columns, all of which are known then.
    pub(super) async fn described(&self, connection: &mut Connection) -> Result<Reading, Trouble> {
        // A type that is not known is asked for, and then the statement goes on without being
        // described again: the server already said what its columns are.
        loop {
            let mut statement = connection.statement();
            let written = statement
                .parse(self.text)
                .and_then(|()| statement.describe());
            if let Err(Unwritable) = written {
                connection.out().clear();
                return Err(Trouble::Unsent(unwritable()));
            }
            connection.statement().flush();
            connection.send().await?;
            let mut reading = self.described_reading(connection).await?;
            let mut numbers = reading.needs.clone();
            numbers.extend(reading.fields.iter().map(|field| field.kind));
            if self.describe_with(&mut reading, &numbers) {
                return Ok(reading);
            }
            finish(connection, self.memory).await?;
            kinds::learn(connection, self.memory, &numbers).await?;
            if self.describe_with(&mut reading, &numbers) {
                // `kinds::learn` used the statement without a name, so the next step parses this
                // one again, and the connection waits for it already.
                reading.reparse = true;
                return Ok(reading);
            }
        }
    }

    /// Reads what the server says about the columns of a statement.
    async fn described_reading(&self, connection: &mut Connection) -> Result<Reading, Trouble> {
        let mut reading = Reading::default();
        loop {
            match connection.next().await? {
                Incoming::Places(numbers) => reading.needs = numbers,
                Incoming::Columns(fields) => {
                    reading.fields = fields;
                    break;
                }
                Incoming::NoColumns => break,
                Incoming::Failed(error) => {
                    finish(connection, self.memory).await?;
                    return Err(Trouble::Refused(error));
                }
                Incoming::Nothing
                | Incoming::Asks(_)
                | Incoming::Key { .. }
                | Incoming::Setting { .. }
                | Incoming::Row(_)
                | Incoming::Paused
                | Incoming::Completed(_)
                | Incoming::Notified(_)
                | Incoming::Ready(_)
                | Incoming::WantsRows => return Err(connection.foreign()),
            }
        }
        Ok(reading)
    }

    /// Fills in the columns and their forms when all their types are known.
    fn describe_with(&self, reading: &mut Reading, numbers: &[u32]) -> bool {
        let Some(types) = self.memory.types(numbers) else {
            return false;
        };
        let columns = types.iter().skip(reading.needs.len());
        reading.texts = columns.map(|ty| !ty.is_read()).collect();
        reading.describe(self.memory);
        true
    }
}

/// Writes a statement with all its steps. All columns come in their binary form.
pub(super) fn begin(
    connection: &mut Connection,
    text: &str,
    given: &[Given<'_>],
) -> Result<(), Trouble> {
    let mut statement = connection.statement();
    let written = statement
        .parse(text)
        .and_then(|()| statement.describe())
        .and_then(|()| statement.bind("", given, &[1]))
        .and_then(|()| statement.execute("", 0));
    if let Err(Unwritable) = written {
        connection.out().clear();
        return Err(Trouble::Unsent(unwritable()));
    }
    done(connection, "");
    Ok(())
}

/// Ends the steps of a statement that runs. In a transaction, the server keeps what a statement
/// without a name has seen until the next one, and with it all rows that others have deleted or
/// changed since, and `create index concurrently` waits for it. So it is told to forget it.
fn done(connection: &mut Connection, portal: &str) {
    let is_inside = connection.status != Status::Idle;
    let mut statement = connection.statement();
    if is_inside && portal.is_empty() {
        // An empty name can always be written.
        statement.close(portal).ok();
    }
    statement.sync();
}

/// Ends the steps of a statement that does not go on, and waits until the server is ready.
pub(super) async fn finish(connection: &mut Connection, memory: &Memory) -> Result<(), Trouble> {
    connection.statement().sync();
    connection.send().await?;
    Reading::ignored().read(connection, memory, None).await?;
    Ok(())
}

/// The trouble of a statement that ended because of a problem of its values.
async fn give_up(
    connection: &mut Connection,
    memory: &Memory,
    problem: Problem,
) -> Result<Trouble, Trouble> {
    finish(connection, memory).await?;
    Ok(Trouble::Unsent(problem))
}

/// Notes that a statement can leave something on the connection.
fn leaves(connection: &mut Connection, manners: Manners) {
    if manners != Manners::Clean {
        connection.after.used();
    }
}

fn check_count(values: &[Value]) -> Result<(), Trouble> {
    if values.len() <= MOST_VALUES {
        return Ok(());
    }
    Err(Trouble::Unsent(Problem::BadValue(format!(
        "the statement has {} values, and one statement of Postgres can have {MOST_VALUES}: write \
         `database.insert_all` to add any number of rows, or `Query.array` to send an array as one \
         value",
        values.len()
    ))))
}

fn unwritable() -> Problem {
    Problem::BadValue(
        "the statement has a character with the number 0, or more than 2 GB, which cannot be sent"
            .to_owned(),
    )
}

impl Work for Command<'_> {
    type Output = ();

    async fn run(&mut self, connection: &mut Connection) -> Result<(), Trouble> {
        connection.settle(self.memory).await?;
        if let Err(Unwritable) = connection.statement().command(self.text) {
            return Err(Trouble::Unsent(unwritable()));
        }
        connection.form = Form::Command;
        connection.stage = Stage::Running;
        connection.send().await?;
        Reading::ignored()
            .read(connection, self.memory, None)
            .await?;
        Ok(())
    }

    fn text(&self) -> &str {
        self.text
    }
}

impl Connection {
    /// Asks the server whether it is still there.
    pub(crate) async fn is_there(&mut self) -> bool {
        self.statement().sync();
        if self.send().await.is_err() {
            return false;
        }
        matches!(self.next().await, Ok(Incoming::Ready(Status::Idle)))
    }

    /// Asks the server to notice by itself when this program is gone without a word, as when its machine lost the
    /// network. A server does not, for two hours, and keeps the locks of an open transaction until then. Everybody may
    /// ask for it. A pooler looks after its own connections, so nothing is changed behind one, and a server
    /// that does not know these settings goes on without them.
    pub(crate) async fn be_watched(&mut self) -> Result<(), Trouble> {
        let process = self.key.process;
        let text = format!("{WATCHED} and pg_catalog.pg_backend_pid() = {process}");
        // The text has no character that cannot be written.
        self.statement().command(&text).ok();
        self.send().await?;
        while !matches!(self.next().await?, Incoming::Ready(_)) {}
        Ok(())
    }

    /// Whether this is a connection to the server itself, and not to a pooler, which gives each
    /// transaction another one of the server.
    pub(crate) async fn is_direct(&mut self, memory: &Memory) -> Result<bool, Trouble> {
        let mut process = Ask {
            text: "select pg_catalog.pg_backend_pid()",
            values: &[],
            memory,
        };
        let answer = process.run(self).await?;
        let process = answer.rows.first().and_then(|row| row.first());
        Ok(process == Some(&Value::Whole(self.key.process.into())))
    }

    /// Takes everything off the connection that its last user left there. Behind a pooler, nobody
    /// knows where that is, and the pooler has settings of its own there, so such a connection
    /// cannot be used again.
    pub(crate) async fn clean(&mut self, memory: &Memory) -> bool {
        self.start();
        if self.is_direct(memory).await != Ok(true) {
            return false;
        }
        self.after = After::Fresh;
        self.start();
        let mut discard = Command {
            text: "discard all",
            memory,
        };
        discard.run(self).await.is_ok()
            && self.status == Status::Idle
            && self.be_watched().await.is_ok()
    }
}
