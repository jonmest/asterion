//! What an address says: where the database is, who asks, and how the connection is encrypted.

use std::path::PathBuf;
use std::time::Duration;

use asterion_runtime_database::Problem;

use super::parameters::Parameter;
use super::{parameters, url, words};

/// The port of Postgres.
pub(super) const PORT: u16 = 5432;

/// A database and how to reach it.
#[derive(Clone)]
pub(crate) struct Target {
    /// The servers, in the order in which they are tried.
    pub(crate) places: Vec<Place>,
    pub(crate) order: Order,
    pub(crate) user: String,
    pub(crate) password: Option<String>,
    pub(crate) name: String,
    pub(crate) encryption: Encryption,
    pub(crate) start: Start,
    pub(crate) versions: Versions,
    pub(crate) binding: Binding,
    pub(crate) application: Option<String>,
    pub(crate) options: Option<String>,
    pub(crate) wanted: Wanted,
    /// How long one server has to answer.
    pub(crate) within: Option<Duration>,
    pub(crate) keep_alive: KeepAlive,
}

/// A server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) host: Host,
    pub(crate) port: u16,
}

/// Where a server is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Host {
    /// A name or a number of the network, and the number to connect to if it is another one.
    Net {
        name: String,
        number: Option<String>,
    },
    /// The folder of a socket of this machine.
    Folder(PathBuf),
}

/// In which order the servers are tried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Order {
    Given,
    Random,
}

/// How encryption begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    /// The server is asked for it first.
    Asked,
    /// At once.
    Direct,
}

/// Which versions of TLS will do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Versions {
    Usual,
    /// Only 1.3.
    Newest,
}

/// How a connection is encrypted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Encryption {
    Off,
    /// The certificate of the server and its name are checked.
    Checked {
        roots: Roots,
        identity: Option<Identity>,
    },
    /// Whose certificate it is does not matter. The password is never sent then.
    Unchecked {
        identity: Option<Identity>,
    },
}

/// Who can sign the certificate of the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Roots {
    System,
    File(PathBuf),
}

/// The files with the certificate of this program and its key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Identity {
    pub(crate) certificate: PathBuf,
    pub(crate) key: PathBuf,
}

/// Whether the login is bound to the encrypted connection, so that nobody can stand in the middle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Binding {
    Off,
    IfOffered,
    Always,
}

/// Which of several servers will do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Wanted {
    Any,
    ReadWrite,
    ReadOnly,
    Primary,
    Standby,
    /// A standby if there is one.
    PreferStandby,
}

/// When a connection without an answer is given up by the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct KeepAlive {
    pub(crate) is_on: bool,
    /// How long nothing comes before the first question whether the server is there.
    pub(crate) idle: Duration,
    /// The time between two questions.
    pub(crate) interval: Duration,
    /// How many questions stay without an answer.
    pub(crate) count: u32,
    /// How long bytes can be on their way.
    pub(crate) unanswered: Duration,
}

impl Default for KeepAlive {
    fn default() -> KeepAlive {
        KeepAlive {
            is_on: true,
            idle: Duration::from_secs(15),
            interval: Duration::from_secs(5),
            count: 3,
            unanswered: Duration::from_secs(15),
        }
    }
}

/// How an address looks.
pub(super) const SHAPE: &str = "it looks like `postgres://user:password@host:5432/name`";

impl Target {
    /// Reads an address. No problem repeats anything that could be a part of a password.
    pub(crate) fn read(address: &str) -> Result<Target, Problem> {
        // Files with an address end with a new line.
        let address = address.trim();
        if address.starts_with(['"', '\'']) {
            return Err(wrong("the address stands in quotes: leave them out"));
        }
        let parameters: Vec<Parameter> = match address.split_once("://") {
            Some(("postgres" | "postgresql", rest)) => url::read(rest)?,
            Some((scheme, _)) if is_name(scheme) => {
                return Err(wrong(&format!(
                    "the address begins with `{scheme}://`, and has to begin with `postgres://`"
                )));
            }
            _ if address.contains('=') => words::read(address)?,
            _ => return Err(wrong(&format!("the address cannot be read; {SHAPE}"))),
        };
        parameters::target(&parameters)
    }

    /// What a person has to know about the address, if there is something.
    pub(crate) fn warning(&self) -> Option<String> {
        matches!(self.encryption, Encryption::Unchecked { .. }).then(|| {
            format!(
                "nobody checks who answers as `{}`, because its address says `sslmode=no-verify`",
                self.shown()
            )
        })
    }

    /// The first host, its port, and the name of the database, as in `localhost:5432/shop`.
    pub(crate) fn shown(&self) -> String {
        let place = self.places.first().map(Place::shown);
        format!("{}/{}", place.unwrap_or_default(), self.name)
    }
}

impl Place {
    /// The host and the port, for people.
    pub(crate) fn shown(&self) -> String {
        match &self.host {
            Host::Net { name, .. } if name.contains(':') => format!("[{name}]:{}", self.port),
            Host::Net { name, .. } => format!("{name}:{}", self.port),
            Host::Folder(folder) => format!("{}:{}", folder.display(), self.port),
        }
    }
}

/// Whether text is the name of a scheme or a parameter, and not a part of something else.
pub(super) fn is_name(text: &str) -> bool {
    let is_part =
        |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'+' | b':');
    !text.is_empty() && text.len() <= 40 && text.bytes().all(is_part)
}

/// The problem of an address. Trying again does not help.
pub(super) fn wrong(message: &str) -> Problem {
    Problem::BadValue(message.to_owned())
}

#[cfg(test)]
mod tests {
    use asterion_runtime_database::Problem;

    use super::{Binding, Encryption, Host, Place, Roots, Target, Wanted};

    fn read(address: &str) -> Target {
        Target::read(address).unwrap_or_else(|problem| panic!("{address}: {problem:?}"))
    }

    fn problem(address: &str) -> String {
        match Target::read(address).err() {
            Some(Problem::BadValue(message)) => message,
            other => panic!("{address}: {other:?}"),
        }
    }

    // [PRG-28]
    #[test]
    fn only_an_address_that_says_so_has_no_encryption() {
        let checked = Encryption::Checked {
            roots: Roots::System,
            identity: None,
        };
        for end in [
            "",
            "?sslmode=prefer",
            "?sslmode=allow",
            "?sslmode=require",
            "?ssl=true",
        ] {
            assert_eq!(
                read(&format!("postgres://a:b@c/d{end}")).encryption,
                checked
            );
        }
        for end in ["verify-ca", "verify-full"] {
            let target = read(&format!(
                "postgres://a:b@c/d?sslmode={end}&sslrootcert=system"
            ));
            assert_eq!(target.encryption, checked);
        }
        let off = read("postgres://a:b@c/d?sslmode=disable").encryption;
        assert_eq!(off, Encryption::Off);
        let unchecked = read("postgres://a:b@c/d?sslmode=no-verify").encryption;
        assert_eq!(unchecked, Encryption::Unchecked { identity: None });
        let warns = |end: &str| read(&format!("postgres://a:b@c/d{end}")).warning();
        assert!(warns("?sslmode=no-verify").is_some_and(|text| text.contains("`c:5432/d`")));
        assert_eq!(warns(""), None);
    }

    // [PRG-57]
    #[test]
    fn the_name_of_a_database_has_no_password() {
        assert_eq!(read("postgres://a:secret@c:6000/d").shown(), "c:6000/d");
        assert_eq!(read("postgres://a:secret@c").shown(), "c:5432/a");
        assert_eq!(read("postgres://a@[::1]:6000/d").shown(), "[::1]:6000/d");
        let socket = read("postgres://a@%2Fvar%2Frun:1/d").shown();
        assert_eq!(socket, "/var/run:1/d");
    }

    // [PRG-128]
    #[test]
    fn addresses_of_hosts_are_read() {
        let neon = "postgresql://ada:p%40w@ep-cool-1.eu.aws.neon.tech/shop?sslmode=require\
                    &channel_binding=require&options=endpoint%3Dep-cool-1";
        let target = read(neon);
        assert_eq!(target.password.as_deref(), Some("p@w"));
        assert_eq!(target.binding, Binding::Always);
        assert_eq!(target.options.as_deref(), Some("endpoint=ep-cool-1"));
        for end in [
            "pgbouncer=true",
            "supa=base-pooler.x",
            "workaround=supabase-pooler.vercel",
            "uselibpqcompat=true",
            "connect_timeout=10&",
            "sslnegotiation=direct",
            "target_session_attrs=any&load_balance_hosts=random",
            "gssencmode=disable",
        ] {
            read(&format!(
                "postgres://postgres.ref:pw@aws-0.pooler.supabase.com:6543/postgres?{end}"
            ));
        }
        let words = read(
            "host=127.0.0.1 port=6000 user=a password='it\\'s p w' dbname = d sslmode=disable",
        );
        assert_eq!(words.password.as_deref(), Some("it's p w"));
        assert_eq!(words.shown(), "127.0.0.1:6000/d");
        assert!(read("  postgres://a:b@c/d\n").password.is_some());
        // What looks special but is not.
        let password = read("postgres://a:p#w?x&y=z@c/d").password;
        assert_eq!(password.as_deref(), Some("p#w?x&y=z"));
    }

    // [PRG-128]
    #[test]
    fn several_hosts_are_tried_in_their_order() {
        let target = read("postgres://a:b@one,two:6000,[::1]/d?target_session_attrs=read-write");
        let shown: Vec<String> = target.places.iter().map(Place::shown).collect();
        assert_eq!(shown, ["one:5432", "two:6000", "[::1]:5432"]);
        assert_eq!(target.wanted, Wanted::ReadWrite);
        let words = read("host=a,b hostaddr=10.0.0.1,10.0.0.2 port=1 user=u");
        let numbers: Vec<&Host> = words.places.iter().map(|place| &place.host).collect();
        let host = |name: &str, number: &str| Host::Net {
            name: name.into(),
            number: Some(number.into()),
        };
        assert_eq!(numbers, [&host("a", "10.0.0.1"), &host("b", "10.0.0.2")]);
    }

    // [PRG-128]
    #[test]
    fn a_problem_names_the_parameter_and_never_its_value() {
        let of = |end: &str| problem(&format!("postgres://a:secret@c/d?{end}"));
        assert_eq!(
            of("connection_limit=77"),
            "the address has `connection_limit`, which is not known here: write `connections: 5` in \
             the program, after the address"
        );
        assert!(of("search_path=shop").contains("options=-c%20search_path%3Dshop"));
        assert!(of("statement_timeout=77").contains("`within: "));
        assert_eq!(
            of("odd=77"),
            "the address has `odd`, which is not known here"
        );
        assert!(of("sslmode=77").starts_with("`sslmode` in the address is not one of "));
        assert!(of("ssl=false").contains("`sslmode=disable`"));
        assert!(of("port=77777").starts_with("`port` in the address"));
        assert!(of("connect_timeout=x").starts_with("`connect_timeout` in the address"));
        assert!(of("sslcert=/a").contains("`sslkey`"));
        assert!(of("passfile=/a").contains("`passfile`"));
        assert!(!of("odd=77").contains("77"));
    }

    // [PRG-128]
    #[test]
    fn an_address_that_is_none_says_how_one_looks() {
        assert!(problem("jdbc:postgresql://c/d").contains("`jdbc:postgresql://`"));
        assert!(problem("\"postgres://a:b@c/d\"").contains("quotes"));
        assert!(problem("postgres://a:b@/d").contains("has no host"));
        assert!(problem("").contains("it looks like"));
    }

    // [PRG-128]
    #[test]
    fn a_password_that_is_not_escaped_is_told_and_not_shown() {
        for address in [
            "postgres://ada:one@two@c/d",
            "postgres://ada:one/two@c/d",
            "postgres://ada:77/two@c/d",
            "postgres://ada:one/two?three=four@c/d",
            "postgres://ada:77/t?one=two@c/d",
            "postgres://ada:one%zz@c/d",
        ] {
            let message = problem(address);
            assert!(
                message.contains("a password writes"),
                "{address}: {message}"
            );
            let is_shown = ["one", "two", "three", "four", "77"]
                .iter()
                .any(|part| message.contains(part));
            assert!(!is_shown, "{address}: {message}");
        }
        let message = problem("host=h password=foo bar=baz user=u");
        assert!(
            !message.contains("bar") && !message.contains("baz") && !message.contains("foo"),
            "{message}"
        );
        assert!(message.contains("stands in quotes"), "{message}");
    }
}
