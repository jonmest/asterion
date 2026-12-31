//! What the parameters of an address mean. Those of `libpq` have their meaning there, except that a
//! connection is never less safe than the address asks for.

use std::env;
use std::path::PathBuf;
use std::time::Duration;

use asterion_runtime_database::Problem;

use super::target::{
    self, Binding, Encryption, Host, Identity, KeepAlive, Order, PORT, Place, Roots, SHAPE, Start,
    Target, Versions, Wanted, wrong,
};

/// A name and its value.
pub(super) struct Parameter {
    pub(super) name: String,
    value: String,
}

impl Parameter {
    pub(super) fn new(name: &str, value: String) -> Parameter {
        Parameter {
            name: name.to_owned(),
            value,
        }
    }
}

/// The parameters with a meaning.
const KNOWN: [&str; 25] = [
    "application_name",
    "channel_binding",
    "client_encoding",
    "connect_timeout",
    "dbname",
    "fallback_application_name",
    "gssencmode",
    "host",
    "hostaddr",
    "keepalives",
    "keepalives_count",
    "keepalives_idle",
    "keepalives_interval",
    "load_balance_hosts",
    "options",
    "password",
    "port",
    "ssl",
    "sslcert",
    "sslkey",
    "sslmode",
    "sslrootcert",
    "tcp_user_timeout",
    "target_session_attrs",
    "user",
];

/// More of them, with only one value that this client has.
const FIXED: [&str; 4] = [
    "sslcompression",
    "sslnegotiation",
    "sslsni",
    "ssl_min_protocol_version",
];

/// Parameters that hosts add for other clients. Nothing has to be done for them here.
const IGNORED: [&str; 4] = ["pgbouncer", "supa", "uselibpqcompat", "workaround"];

/// Whether a parameter can stand in an address.
pub(super) fn is_known(name: &str) -> bool {
    KNOWN.contains(&name) || FIXED.contains(&name) || IGNORED.contains(&name)
}

/// What to do instead of a parameter that others have.
fn instead(name: &str) -> Option<&'static str> {
    Some(match name {
        "connection_limit" | "max_connections" | "pool_max_conns" | "pool_size" | "max" => {
            "write `connections: 5` in the program, after the address"
        }
        "pool_timeout" | "pool_max_conn_lifetime" => {
            "write `wait: duration\"5s\"` in the program for the time to wait for a connection"
        }
        "statement_timeout" | "socket_timeout" | "command_timeout" => {
            "write `within: duration\"30s\"` in the program for the time of a statement"
        }
        "schema" | "search_path" | "currentSchema" => {
            "write `options=-c%20search_path%3Dshop` for the schema `shop`"
        }
        "prepared_statements" | "prepareThreshold" | "statement_cache_size" => {
            "leave it out, because it has no effect here"
        }
        "sslaccept" => "write `sslmode`",
        "sslpassword" => "a key with a password cannot be read, so store it without one",
        "passfile" | "service" | "servicefile" => "write the password in the address itself",
        _ => return None,
    })
}

/// All parameters of an address.
struct Parameters<'address>(&'address [Parameter]);

/// The database of these parameters.
pub(super) fn target(all: &[Parameter]) -> Result<Target, Problem> {
    let unknown = all.iter().find(|one| !is_known(&one.name));
    if let Some(Parameter { name, .. }) = unknown {
        if !target::is_name(name) {
            return Err(wrong(
                "the address has a parameter whose name cannot be read",
            ));
        }
        let instead = instead(name).map(|text| format!(": {text}"));
        return Err(wrong(&format!(
            "the address has the parameter `{name}`, which is not supported{}",
            instead.unwrap_or_default()
        )));
    }
    let given = Parameters(all);
    given.check_fixed()?;
    let user = given.user()?;
    let target = Target {
        places: given.places()?,
        order: given
            .one_of(
                "load_balance_hosts",
                &[("disable", Order::Given), ("random", Order::Random)],
            )?
            .unwrap_or(Order::Given),
        password: given.text("password").map(str::to_owned),
        name: given.text("dbname").unwrap_or(&user).to_owned(),
        encryption: given.encryption()?,
        start: given
            .one_of(
                "sslnegotiation",
                &[("postgres", Start::Asked), ("direct", Start::Direct)],
            )?
            .unwrap_or(Start::Asked),
        versions: match given.text("ssl_min_protocol_version") {
            Some("TLSv1.3") => Versions::Newest,
            _ => Versions::Usual,
        },
        binding: given.binding()?,
        application: given
            .text("application_name")
            .or(given.text("fallback_application_name"))
            .map(str::to_owned),
        options: given.text("options").map(str::to_owned),
        wanted: given.wanted()?,
        within: given
            .seconds("connect_timeout")?
            .filter(|time| !time.is_zero()),
        keep_alive: given.keep_alive()?,
        user,
    };
    if target.binding == Binding::Always && target.encryption == Encryption::Off {
        let message = "`channel_binding=require` in the address needs a connection that is \
                       encrypted, and `sslmode=disable` turns that off";
        return Err(wrong(message));
    }
    Ok(target)
}

impl<'address> Parameters<'address> {
    /// The last value with this name, if it is not empty.
    fn text(&self, name: &str) -> Option<&'address str> {
        let found = self.0.iter().rev().find(|one| one.name == name);
        found
            .map(|one| one.value.as_str())
            .filter(|value| !value.is_empty())
    }

    /// What the value stands for, which is one of a few.
    fn one_of<T: Copy>(&self, name: &str, values: &[(&str, T)]) -> Result<Option<T>, Problem> {
        let Some(text) = self.text(name) else {
            return Ok(None);
        };
        if let Some((_, value)) = values.iter().find(|(known, _)| *known == text) {
            return Ok(Some(*value));
        }
        let names: Vec<String> = values
            .iter()
            .map(|(known, _)| format!("`{known}`"))
            .collect();
        Err(wrong(&format!(
            "`{name}` in the address is not one of {}",
            names.join(", ")
        )))
    }

    fn user(&self) -> Result<String, Problem> {
        if let Some(user) = self.text("user") {
            return Ok(user.to_owned());
        }
        // As others do, which is what a database on the machine of a developer expects.
        env::var("USER").map_err(|_| wrong(&format!("the address has no user; {SHAPE}")))
    }

    fn number(&self, name: &str) -> Result<Option<u32>, Problem> {
        let number = self.text(name).map(str::parse).transpose();
        number.map_err(|_| wrong(&format!("`{name}` in the address is not a whole number")))
    }

    fn seconds(&self, name: &str) -> Result<Option<Duration>, Problem> {
        let number = self.number(name)?;
        Ok(number.map(|seconds| Duration::from_secs(seconds.into())))
    }

    /// Checks the parameters for which this client has only one way.
    fn check_fixed(&self) -> Result<(), Problem> {
        self.one_of("gssencmode", &[("disable", ()), ("prefer", ())])?;
        let encodings = [
            ("UTF8", ()),
            ("utf8", ()),
            ("UTF-8", ()),
            ("utf-8", ()),
            ("auto", ()),
        ];
        self.one_of("client_encoding", &encodings)?;
        self.one_of("sslcompression", &[("0", ())])?;
        self.one_of("sslsni", &[("1", ())])?;
        let versions = [
            ("TLSv1", ()),
            ("TLSv1.1", ()),
            ("TLSv1.2", ()),
            ("TLSv1.3", ()),
        ];
        self.one_of("ssl_min_protocol_version", &versions)?;
        Ok(())
    }

    fn places(&self) -> Result<Vec<Place>, Problem> {
        let list = |name| {
            self.text(name)
                .map(|text| text.split(',').collect::<Vec<_>>())
        };
        let numbers = list("hostaddr").unwrap_or_default();
        let hosts = match list("host") {
            Some(hosts) => hosts,
            None if !numbers.is_empty() => numbers.clone(),
            None => return Err(wrong(&format!("the address has no host; {SHAPE}"))),
        };
        let ports = list("port").unwrap_or_default();
        let one_each = |length: usize| length <= 1 || length == hosts.len();
        if !one_each(ports.len()) || !(numbers.is_empty() || numbers.len() == hosts.len()) {
            let message = "the address needs as many values for `port` and `hostaddr` as it has \
                           hosts";
            return Err(wrong(message));
        }
        let mut places = Vec::with_capacity(hosts.len());
        for (position, &host) in hosts.iter().enumerate() {
            let port = ports.get(position).or(ports.first()).copied().unwrap_or("");
            let port = if port.is_empty() {
                Ok(PORT)
            } else {
                port.parse()
            };
            let port = port.ok().filter(|port| *port != 0);
            let Some(port) = port else {
                return Err(wrong(
                    "`port` in the address is not a number from 1 to 65535",
                ));
            };
            if host.is_empty() {
                return Err(wrong(&format!("the address has no host; {SHAPE}")));
            }
            let host = if host.starts_with('/') {
                Host::Folder(PathBuf::from(host))
            } else {
                Host::Net {
                    name: host.to_owned(),
                    number: numbers.get(position).map(|&number| number.to_owned()),
                }
            };
            places.push(Place { host, port });
        }
        Ok(places)
    }

    fn encryption(&self) -> Result<Encryption, Problem> {
        let modes = [
            ("disable", Some(false)),
            ("no-verify", None),
            ("allow", Some(true)),
            ("prefer", Some(true)),
            ("require", Some(true)),
            ("verify-ca", Some(true)),
            ("verify-full", Some(true)),
        ];
        // The drivers of Java write `ssl=true`, and `libpq` reads it as well.
        if self.text("ssl").is_some_and(|value| value != "true") {
            return Err(wrong(
                "`ssl` in the address can only be `true`: `sslmode=disable` turns the encryption off",
            ));
        }
        let mode = self.one_of("sslmode", &modes)?.unwrap_or(Some(true));
        let file = |name| self.text(name).map(PathBuf::from);
        let identity = match (file("sslcert"), file("sslkey")) {
            (Some(certificate), Some(key)) => Some(Identity { certificate, key }),
            (None, None) => None,
            (Some(_), None) => {
                return Err(wrong(
                    "the address has `sslcert`, and needs `sslkey` for it",
                ));
            }
            (None, Some(_)) => {
                return Err(wrong(
                    "the address has `sslkey`, and needs `sslcert` for it",
                ));
            }
        };
        Ok(match mode {
            Some(false) => Encryption::Off,
            None => Encryption::Unchecked { identity },
            Some(true) => Encryption::Checked {
                roots: match self.text("sslrootcert") {
                    None | Some("system") => Roots::System,
                    Some(file) => Roots::File(PathBuf::from(file)),
                },
                identity,
            },
        })
    }

    fn binding(&self) -> Result<Binding, Problem> {
        let kinds = [
            ("disable", Binding::Off),
            ("prefer", Binding::IfOffered),
            ("require", Binding::Always),
        ];
        let binding = self.one_of("channel_binding", &kinds)?;
        Ok(binding.unwrap_or(Binding::IfOffered))
    }

    fn wanted(&self) -> Result<Wanted, Problem> {
        let kinds = [
            ("any", Wanted::Any),
            ("read-write", Wanted::ReadWrite),
            ("read-only", Wanted::ReadOnly),
            ("primary", Wanted::Primary),
            ("standby", Wanted::Standby),
            ("prefer-standby", Wanted::PreferStandby),
        ];
        let wanted = self.one_of("target_session_attrs", &kinds)?;
        Ok(wanted.unwrap_or(Wanted::Any))
    }

    fn keep_alive(&self) -> Result<KeepAlive, Problem> {
        let usual = KeepAlive::default();
        // 0 stands for what is usual, as in `libpq`.
        let time = |name, usual| {
            let time = self.seconds(name)?.filter(|time| !time.is_zero());
            Ok::<Duration, Problem>(time.unwrap_or(usual))
        };
        let unanswered = self.number("tcp_user_timeout")?.filter(|time| *time > 0);
        let count = self.number("keepalives_count")?.filter(|count| *count > 0);
        Ok(KeepAlive {
            is_on: self.one_of("keepalives", &[("0", false), ("1", true)])? != Some(false),
            idle: time("keepalives_idle", usual.idle)?,
            interval: time("keepalives_interval", usual.interval)?,
            count: count.unwrap_or(usual.count),
            unanswered: unanswered.map_or(usual.unanswered, |millis| {
                Duration::from_millis(millis.into())
            }),
        })
    }
}
