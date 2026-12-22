//! `Options` of `std/postgres`: how to reach a database, and how much of it to use.

use std::time::Duration;

use asterion_runtime_database::Problem;
use asterion_runtime_objects::objects;
use asterion_runtime_values::text;
use tokio_postgres::Config;
use tokio_postgres::config::{Host, SslMode};

/// How long a connection without traffic waits before it asks whether the server is still there.
const KEEPALIVE: Duration = Duration::from_secs(30);

/// How to reach a database, and how much of it to use.
#[derive(Debug, Clone)]
pub(crate) struct Settings {
    pub(crate) config: Config,
    pub(crate) connections: usize,
    pub(crate) wait: Duration,
    pub(crate) limit: Duration,
}

impl Settings {
    /// The settings of an `Options` of the program.
    pub(crate) fn from_object(options: u64) -> Result<Settings, Problem> {
        let millis = |field: u32| Duration::from_millis(objects::field(options, field));
        Settings::new(
            &text::string(objects::field(options, 0)),
            objects::field(options, 1),
            millis(2),
            millis(3),
        )
    }

    /// The settings for an address. TLS is off only if the address says so: a server without it
    /// is a failure and never a connection without encryption that nobody asked for.
    pub(crate) fn new(
        url: &str,
        connections: u64,
        wait: Duration,
        limit: Duration,
    ) -> Result<Settings, Problem> {
        // The message of the driver does not repeat the address, which may hold a password.
        let mut config: Config = url
            .parse()
            .map_err(|_| Problem::NotConnected("the address cannot be read".to_owned()))?;
        if config.get_hosts().is_empty() {
            let message = "the address has no host; it looks like \
                           `postgres://user:password@host:5432/name`";
            return Err(Problem::NotConnected(message.to_owned()));
        }
        if config.get_ssl_mode() != SslMode::Disable {
            config.ssl_mode(SslMode::Require);
        }
        config.keepalives_idle(KEEPALIVE);
        Ok(Settings {
            config,
            // No connection at all would let every statement wait until its time is up.
            connections: usize::try_from(connections)
                .unwrap_or(usize::MAX)
                .clamp(1, 10_000),
            wait,
            limit,
        })
    }

    /// The first host, its port, and the name of the database, as in `localhost:5432/shop`.
    pub(crate) fn address(&self) -> String {
        let host = match self.config.get_hosts().first() {
            Some(Host::Tcp(host)) => host.clone(),
            Some(Host::Unix(path)) => path.display().to_string(),
            None => String::new(),
        };
        let port = self.config.get_ports().first().copied().unwrap_or(5432);
        // As the driver does, a database without a name is the one of the user.
        let name = self.config.get_dbname().or(self.config.get_user());
        format!("{host}:{port}/{}", name.unwrap_or_default())
    }

    /// Whether connections are encrypted.
    pub(crate) fn has_tls(&self) -> bool {
        self.config.get_ssl_mode() != SslMode::Disable
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use asterion_runtime_database::Problem;

    use super::Settings;

    fn settings(url: &str) -> Result<Settings, Problem> {
        Settings::new(url, 0, Duration::ZERO, Duration::ZERO)
    }

    // [PRG-28]
    #[test]
    fn only_an_address_that_says_so_has_no_tls() {
        let has_tls = |url: &str| settings(url).map(|settings| settings.has_tls());
        assert_eq!(has_tls("postgres://a:b@c/d"), Ok(true));
        assert_eq!(has_tls("postgres://a:b@c/d?sslmode=prefer"), Ok(true));
        assert_eq!(has_tls("postgres://a:b@c/d?sslmode=disable"), Ok(false));
        assert_eq!(
            settings("postgres://a@c/d").map(|made| made.connections),
            Ok(1)
        );
    }

    // [PRG-57]
    #[test]
    fn the_name_of_a_database_has_no_password() {
        let address = |url: &str| settings(url).map(|settings| settings.address());
        let named = |text: &str| Ok(text.to_owned());
        assert_eq!(address("postgres://a:secret@c:6000/d"), named("c:6000/d"));
        assert_eq!(address("postgres://a:secret@c"), named("c:5432/a"));
    }

    // [PRG-28]
    #[test]
    fn a_wrong_address_does_not_show_its_password() {
        for url in [
            "postgres://a:secret@c/d?wrong=1",
            "postgres://a:secret@c:port/d",
            "secret",
        ] {
            let found = settings(url).err();
            let Some(Problem::NotConnected(message)) = found else {
                panic!("{url}: {found:?}");
            };
            assert!(!message.contains("secret"), "{message}");
        }
    }

    // [PRG-28]
    #[test]
    fn an_address_that_cannot_be_read_does_not_repeat_its_text() {
        let found = settings("host=h password=foo bar=baz").err();
        assert_eq!(
            found,
            Some(Problem::NotConnected(
                "the address cannot be read".to_owned()
            ))
        );
    }
}
