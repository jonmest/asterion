//! Notifications.

use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_database::Problem;
use tokio::time;

use super::database::{address, open, pooler, run, seconds, text, wait};
use crate::listening::Listening;
use crate::tests::proxy::Proxy;

/// The next notification, which has to come soon.
fn next(listening: &Listening) -> Option<String> {
    wait(async { time::timeout(seconds(5), listening.next()).await }).expect("nothing came")
}

// [PRG-129]
#[test]
fn a_program_hears_what_others_send_also_after_its_connection_was_lost() {
    let Some(address) = address() else {
        return;
    };
    let pool = open(&address, 1, 5000);
    let send = |words: &str| {
        let values = vec![text("Jobs \"1\""), text(words)];
        wait(run(&pool, "select pg_notify(?, ?)", values)).unwrap();
    };
    let place = address
        .split_once('@')
        .unwrap()
        .1
        .split('/')
        .next()
        .unwrap();
    let proxy = Proxy::new(place.to_owned());
    let through = address.replace(place, &proxy.address.to_string());
    let listening = wait(Listening::open(&through, "Jobs \"1\"", seconds(5))).unwrap();
    // At first, the program looks for itself.
    assert_eq!(next(&listening), None);
    send("a");
    send("");
    assert_eq!(next(&listening), Some("a".into()));
    assert_eq!(next(&listening), Some(String::new()));
    let start = Instant::now();
    proxy.cut();
    // What is sent now is lost, and the program is told to look for itself.
    send("b");
    assert_eq!(next(&listening), None);
    assert!(start.elapsed() < seconds(2));
    send("c");
    assert_eq!(next(&listening), Some("c".into()));
    // A program that does not take them is told so, and the server does not have to keep them.
    for _ in 0..1100 {
        send("many");
    }
    thread::sleep(Duration::from_millis(300));
    assert_eq!(next(&listening), None);
    assert!(next(&listening).is_some());
}

// [PRG-129]
#[test]
fn nothing_arrives_through_a_pooler_which_is_told() {
    let Some(address) = pooler() else {
        return;
    };
    let problem = wait(Listening::open(&address, "jobs", seconds(5))).err();
    let Some(Problem::Rejected { message, .. }) = problem else {
        panic!("{problem:?}");
    };
    assert!(
        message.ends_with("use the address of the database itself"),
        "{message}"
    );
}
