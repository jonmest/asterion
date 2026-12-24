//! Logins that a real server asks for.

use asterion_runtime_database::{Problem, Value};

use super::database::{address, ask, open, pooler};
use crate::address::Target;
use crate::tests::actor;
use crate::tests::secrets::file;

/// The address of the server with only these words at its end.
fn encrypted(words: &str) -> Option<String> {
    let address = address()?;
    let start = address.split('?').next()?.replace("127.0.0.1", "localhost");
    Some(format!(
        "{start}?sslrootcert={}{words}",
        file("authority.pem")
    ))
}

const HOW: &str = "select version, client_dn from pg_stat_ssl where pid = pg_backend_pid()";

// [PRG-128]
#[test]
fn the_login_is_bound_to_the_encrypted_connection() {
    for words in [
        "",
        "&sslmode=verify-full&channel_binding=require",
        "&sslmode=require&sslnegotiation=direct",
        "&ssl_min_protocol_version=TLSv1.3",
    ] {
        let Some(address) = encrypted(words) else {
            return;
        };
        // Servers before 17 do not begin with encryption.
        if words.contains("direct") && version(&address) < 17 {
            continue;
        }
        let pool = open(&address, 1, 5000);
        assert_eq!(
            ask(&pool, HOW).unwrap()[0][0],
            Value::Text("TLSv1.3".into())
        );
    }
    let unchecked = address().unwrap().split('?').next().unwrap().to_owned();
    for words in [
        "sslmode=no-verify",
        "sslmode=no-verify&channel_binding=require",
    ] {
        let pool = open(&format!("{unchecked}?{words}"), 1, 5000);
        assert_eq!(
            ask(&pool, HOW).unwrap()[0][0],
            Value::Text("TLSv1.3".into())
        );
    }
}

fn version(address: &str) -> i64 {
    let address = address.split('&').next().unwrap();
    let pool = open(address, 1, 5000);
    let version = "select current_setting('server_version_num')::int / 10000";
    super::database::number(&pool, version)
}

// [PRG-128]
#[test]
fn the_program_shows_its_certificate() {
    let certificate = format!(
        "&sslcert={}&sslkey={}",
        file("client.pem"),
        file("client.key")
    );
    let Some(address) = encrypted(&certificate) else {
        return;
    };
    let pool = open(&address, 1, 5000);
    assert_eq!(
        ask(&pool, HOW).unwrap()[0][1],
        Value::Text("/CN=certuser".into())
    );
}

/// Why no connection can be made. What the server refuses is known at once, also on a busy machine, and
/// the time only ends what is tried again.
fn problem(address: &str, most_millis: u64) -> Problem {
    let target = Target::read(address).unwrap();
    actor::pool(actor::settings(target, 1, most_millis, 5000))
        .err()
        .unwrap()
}

// [PRG-128]
#[test]
fn a_login_that_fails_says_why() {
    let Some(address) = address() else {
        return;
    };
    for (from, to, code) in [
        (":pw@", ":wrong@", "28P01"),
        ("/postgres?", "/no_such_database?", "3D000"),
    ] {
        let Problem::Rejected {
            code: found,
            message,
        } = problem(&address.replacen(from, to, 1), 5000)
        else {
            panic!("another problem");
        };
        assert_eq!(found, code);
        assert!(!message.contains("wrong"), "{message}");
    }
    let place = address
        .split_once('@')
        .unwrap()
        .1
        .split('/')
        .next()
        .unwrap();
    // The first host is not there, and the second one is only wanted if it writes.
    let two = address.replace(place, &format!("127.0.0.1:1,{place}"));
    let two = super::database::with(&two, "target_session_attrs=read-write");
    let pool = open(&two, 1, 5000);
    assert!(ask(&pool, "do $$ begin create temp table a (b int); end $$").is_ok());
    let standby = two.replace("read-write", "standby");
    let Problem::NotConnected(message) = problem(&standby, 2000) else {
        panic!("another problem");
    };
    assert!(
        message.contains("not a standby") && message.contains("refused"),
        "{message}"
    );
}

// [PRG-128]
#[test]
fn the_server_shows_the_name_of_the_program() {
    let Some(address) = address() else {
        return;
    };
    let name = "select current_setting('application_name')";
    let own = ask(&open(&address, 1, 5000), name).unwrap();
    assert!(own[0][0] != Value::Text(String::new()));
    let named = super::database::with(&address, "application_name=shop");
    let found = ask(&open(&named, 1, 5000), name).unwrap();
    assert_eq!(found, [[Value::Text("shop".into())]]);
    if let Some(pooler) = pooler() {
        let refused = super::database::with(&pooler, "options=-cstatement_timeout%3D5");
        let message = problem(&refused, 5000).message().to_owned();
        assert!(message.contains("statement_timeout"), "{message}");
    }
}
