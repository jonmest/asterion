//! The part of the login in which the client shows that it knows the password.

use std::io;

use asterion_runtime_database::Problem;
use postgres_protocol::authentication;
use postgres_protocol::authentication::sasl::{
    ChannelBinding, SCRAM_SHA_256, SCRAM_SHA_256_PLUS, ScramSha256,
};
use postgres_protocol::message::frontend;
use tokio::task;

use super::opening::Unopened;
use crate::address::{Binding, Encryption, Target};
use crate::connection::Connection;
use crate::wire::{Asks, Incoming};

/// The login of one connection.
pub(super) struct Login<'target> {
    target: &'target Target,
    /// The hash of the certificate of the server.
    end_point: Option<Vec<u8>>,
    scram: Option<ScramSha256>,
    /// The name of the way that SCRAM goes, if it does.
    way: Option<&'static str>,
}

/// Whether the server wants more.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum More {
    Yes,
    No,
}

impl<'target> Login<'target> {
    pub(super) fn new(target: &'target Target, end_point: Option<Vec<u8>>) -> Login<'target> {
        Login {
            target,
            end_point,
            scram: None,
            way: None,
        }
    }

    /// Answers the questions of the server until it wants nothing more.
    pub(super) async fn run(mut self, connection: &mut Connection) -> Result<(), Unopened> {
        loop {
            let message = connection.next().await?;
            if let Incoming::Failed(error) = message {
                return Err(connection.refused(error).into());
            }
            let Incoming::Asks(asks) = message else {
                return Err(connection.foreign().into());
            };
            if self.answer(connection, asks).await? == More::No {
                return Ok(());
            }
            connection.send().await?;
        }
    }

    async fn answer(&mut self, connection: &mut Connection, asks: Asks) -> Result<More, Unopened> {
        let written = match asks {
            Asks::Nothing => return self.check().map(|()| More::No),
            Asks::Scram(ways) => {
                let (made, way) = self.scram(&ways)?;
                let written =
                    frontend::sasl_initial_response(way, made.message(), connection.out());
                self.scram = Some(made);
                self.way = Some(way);
                written
            }
            Asks::ScramNext(data) => {
                let mut step = self.scram.take().ok_or_else(|| connection.foreign())?;
                // This takes a few milliseconds, or many if the server says so.
                let step = task::spawn_blocking(move || step.update(&data).map(|()| step)).await;
                let step = step.map_err(io::Error::other).flatten();
                let step = step.map_err(|error| never(&error.to_string()))?;
                let written = frontend::sasl_response(step.message(), connection.out());
                self.scram = Some(step);
                written
            }
            Asks::ScramLast(data) => {
                let mut step = self.scram.take().ok_or_else(|| connection.foreign())?;
                let proven = step.finish(&data);
                proven.map_err(|error| never(&error.to_string()))?;
                Ok(())
            }
            Asks::Password => {
                let password = self.shown_password()?.as_bytes();
                frontend::password_message(password, connection.out())
            }
            Asks::Md5(salt) => {
                let password = self.shown_password()?.as_bytes();
                let hash = authentication::md5_hash(self.target.user.as_bytes(), password, salt);
                frontend::password_message(hash.as_bytes(), connection.out())
            }
            Asks::Other(way) => {
                return Err(never(&format!(
                    "the server needs a login with {way}, which is not supported yet"
                )));
            }
        };
        written.map_err(|_| {
            let message = "the user or the password has a character with the number 0";
            Unopened::Never(Problem::BadValue(message.to_owned()))
        })?;
        Ok(More::Yes)
    }

    /// Checks a login with which the server is content.
    fn check(&self) -> Result<(), Unopened> {
        if self.target.binding == Binding::Always && self.way != Some(SCRAM_SHA_256_PLUS) {
            return Err(never(NOT_BOUND));
        }
        // Its last step is the proof of the server that it knows the password too. A server in the
        // middle could leave it out.
        if self.scram.is_some() {
            return Err(never("the server did not prove that it knows the password"));
        }
        Ok(())
    }

    fn password(&self) -> Result<&str, Unopened> {
        let password = self.target.password.as_deref();
        password.ok_or_else(|| {
            let message = "the server needs a password, but the address has none; it looks like \
                           `postgres://user:password@host:5432/name`";
            Unopened::Never(Problem::BadValue(message.to_owned()))
        })
    }

    /// The password for a server that gets it as it is, or something that is as good as it.
    fn shown_password(&self) -> Result<&str, Unopened> {
        if self.target.binding == Binding::Always {
            return Err(never(NOT_BOUND));
        }
        if matches!(self.target.encryption, Encryption::Unchecked { .. }) {
            return Err(never(
                "the server asks for the password as plain text, which is not sent with \
                 `sslmode=no-verify`, because it could be a wrong server; write \
                 `sslrootcert=<file>` in the address instead, with the file of its certificate",
            ));
        }
        self.password()
    }

    /// The first step of SCRAM, and its name. It is bound to the certificate if the server offers
    /// that. If it does not, it hears that this client could have, so that it notices somebody in
    /// the middle who has taken the offer out.
    fn scram(&mut self, ways: &[String]) -> Result<(ScramSha256, &'static str), Unopened> {
        let has = |way: &str| ways.iter().any(|offered| offered == way);
        let end_point = match self.target.binding {
            Binding::Off => None,
            Binding::IfOffered | Binding::Always => self.end_point.take(),
        };
        let (binding, way) = match end_point {
            Some(hash) if has(SCRAM_SHA_256_PLUS) => (
                ChannelBinding::tls_server_end_point(hash),
                SCRAM_SHA_256_PLUS,
            ),
            _ if self.target.binding == Binding::Always => return Err(never(NOT_BOUND)),
            Some(_) => (ChannelBinding::unrequested(), SCRAM_SHA_256),
            None => (ChannelBinding::unsupported(), SCRAM_SHA_256),
        };
        if !has(way) {
            return Err(never(
                "the server needs a login that is not supported yet: only SCRAM-SHA-256 is",
            ));
        }
        Ok((ScramSha256::new(self.password()?.as_bytes(), binding), way))
    }
}

/// What `channel_binding=require` could not get.
const NOT_BOUND: &str = "the server does not support channel binding, which \
                         `channel_binding=require` in the address asks for";

/// A login that trying again does not help.
fn never(why: &str) -> Unopened {
    Unopened::Never(Problem::NotConnected(why.to_owned()))
}
