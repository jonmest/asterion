//! What a pool does with its connections, against a server that a test plays.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_database::{Answer, Database, Isolation, Problem, Statement};
use asterion_runtime_io::reactor;
use tokio::time;

use super::actor::{self, Actor, failure, pool, ready, run};
use crate::login::{self, Unopened};
use crate::pool::{Care, Pool, Settings};

const ASK: &str = "select 7 as id";

/// Answers everything.
fn good() -> Actor {
    Actor::new(|client| {
        loop {
            client.answer()?;
        }
    })
}

fn with_care(server: &Actor, connections: u64, care: Care) -> Arc<Pool> {
    pool(Settings {
        care,
        ..actor::settings(server.target(""), connections, 1000, 1000)
    })
    .unwrap()
}

/// Runs this many statements at the same time.
fn at_once(pool: &Arc<Pool>, count: usize) -> Vec<Result<Answer, Problem>> {
    reactor::tokio().block_on(async {
        let all: Vec<_> = (0..count)
            .map(|_| tokio::spawn(Arc::clone(pool).run(Statement::new(&[ASK], vec![]))))
            .collect();
        let mut done = Vec::new();
        for one in all {
            done.push(one.await.unwrap());
        }
        done
    })
}

fn eventually(what: &str, is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < Duration::from_secs(10), "{what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn open(pool: &Arc<Pool>) -> usize {
    pool.usage().unwrap().connections
}

// [PRG-125]
#[test]
fn a_text_that_is_known_goes_in_one_packet_and_has_no_name() {
    let server = good();
    let pool = server.pool(1, 1000, 1000).unwrap();
    for _ in 0..3 {
        run(&pool, ASK, vec![]).unwrap();
    }
    // The server fails for a statement with a name, and heard no question beside these.
    assert_eq!(server.heard(), ["connection", ASK, ASK, ASK]);
}

// [PRG-127]
#[test]
fn what_a_statement_left_is_gone_before_the_next_one() {
    let server = good();
    let pool = server.pool(1, 1000, 1000).unwrap();
    let create = "create table a (b int)";
    run(&pool, create, vec![]).unwrap();
    run(&pool, ASK, vec![]).unwrap();
    let set = "select set_config('a.b', 'c', false)";
    run(&pool, set, vec![]).unwrap();
    run(&pool, ASK, vec![]).unwrap();
    // It only asks the server itself to do so, and not a pooler.
    let who = "select pg_catalog.pg_backend_pid()";
    let discard = "discard all";
    let expected = [
        "connection",
        create,
        who,
        discard,
        ASK,
        set,
        who,
        discard,
        ASK,
    ];
    assert_eq!(server.heard(), expected);
    let refused = run(&pool, "set search_path = shop", vec![]).unwrap_err();
    assert!(matches!(&refused, Problem::Rejected { code, .. } if code == "0A000"));
    assert_eq!(server.heard().len(), expected.len());
}

// [PRG-127]
#[test]
fn a_server_that_only_reads_now_is_left() {
    let is_old = Arc::new(AtomicBool::new(true));
    let old = Arc::clone(&is_old);
    let server = Actor::new(move |client| {
        // It stands for the address: connections from before the change still lead to the old one.
        let is_old = old.load(Ordering::SeqCst);
        client.answer()?;
        loop {
            let (kinds, text) = client.asked()?;
            if is_old && !old.load(Ordering::SeqCst) {
                client.say(&failure("ERROR", "25006", "cannot execute INSERT"))?;
                client.say(&ready())?;
            } else {
                client.reply(&kinds, &text)?;
            }
        }
    });
    let pool = server.pool(4, 1000, 1000).unwrap();
    assert!(at_once(&pool, 4).iter().all(Result::is_ok));
    is_old.store(false, Ordering::SeqCst);
    let problem = run(&pool, ASK, vec![]).unwrap_err();
    let message = "cannot execute INSERT; nothing was kept";
    assert_eq!(problem, Problem::NotConnected(message.into()));
    // The other connections to it are gone as well.
    for _ in 0..4 {
        run(&pool, ASK, vec![]).unwrap();
    }
}

// [PRG-127]
#[test]
fn a_full_pool_says_who_has_the_connections() {
    let server = Actor::new(|client| {
        client.answer()?;
        client.asked()?;
        thread::sleep(Duration::from_secs(1));
        Ok(())
    });
    let pool = server.pool(1, 200, 800).unwrap();
    run(&pool, ASK, vec![]).unwrap();
    let results = at_once(&pool, 2);
    let full = results.iter().find_map(|result| match result {
        Err(Problem::NotConnected(message)) => Some(message.as_str()),
        _ => None,
    });
    let full = full.unwrap();
    assert!(
        full.starts_with("all 1 connections are in use; the longest for "),
        "{full}"
    );
    assert!(full.ends_with("ms by `select 7 as id`"), "{full}");
}

// [PRG-127]
#[test]
fn a_server_that_starts_or_is_full_is_tried_again() {
    let start = Instant::now();
    let server = Actor::with_login(
        move |client| {
            if start.elapsed() < Duration::from_millis(300) {
                let kinds = [("57P03", "it starts"), ("53300", "too many clients")];
                let (code, text) = kinds[client.number % 2];
                return client.say(&failure("FATAL", code, text));
            }
            client.welcome()
        },
        |client| client.answer().map(drop),
    );
    let pool = server.pool(1, 5000, 1000).unwrap();
    run(&pool, ASK, vec![]).unwrap();
    // One that never starts is told with the words of the server and its name.
    let never = Actor::with_login(
        |client| client.say(&failure("FATAL", "57P03", "it starts")),
        |_| Ok(()),
    );
    let problem = never.pool(1, 300, 1000).err();
    let message = format!("{}: it starts", never.address);
    assert!(matches!(problem, Some(Problem::NotConnected(found)) if found.contains(&message)));
}

// [PRG-127]
#[test]
fn a_connection_that_is_being_opened_is_for_the_next_one_when_the_first_one_leaves() {
    let server = Actor::with_login(
        |client| {
            if client.number > 0 {
                thread::sleep(Duration::from_millis(200));
            }
            client.welcome()
        },
        |client| {
            loop {
                client.answer()?;
            }
        },
    );
    let pool = server.pool(1, 5000, 5000).unwrap();
    // So that the next statement needs a new connection.
    pool.renew();
    reactor::tokio().block_on(async {
        for _ in 0..5 {
            let work = Arc::clone(&pool).run(Statement::new(&[ASK], vec![]));
            let left = time::timeout(Duration::from_millis(20), work).await;
            assert!(left.is_err());
        }
    });
    run(&pool, ASK, vec![]).unwrap();
    assert_eq!(server.count("connection"), 2);
}

// [PRG-126]
#[test]
fn a_server_that_was_not_asked_is_not_said_to_be_silent() {
    let server = good();
    let opened = reactor::tokio().block_on(login::open(&server.target(""), time::Instant::now()));
    let Err(Unopened::Late(message)) = opened else {
        panic!("there was no time");
    };
    assert!(message.ends_with("no time was left to ask it"), "{message}");
    assert_eq!(server.count("connection"), 0);
}

// [PRG-127]
#[test]
fn a_wrong_password_fails_at_once() {
    let server = Actor::with_login(
        |client| client.say(&failure("FATAL", "28P01", "password authentication failed")),
        |_| Ok(()),
    );
    let start = Instant::now();
    let problem = server.pool(1, 5000, 1000).err();
    assert!(matches!(problem, Some(Problem::Rejected { code, .. }) if code == "28P01"));
    assert!(start.elapsed() < Duration::from_secs(1));
    assert_eq!(server.count("connection"), 1);
}

// [PRG-127]
#[test]
fn an_old_connection_goes_only_when_a_new_one_is_open() {
    let is_refusing = Arc::new(AtomicBool::new(true));
    let refusing = Arc::clone(&is_refusing);
    let server = Actor::with_login(
        move |client| {
            if client.number > 0 && refusing.load(Ordering::SeqCst) {
                return client.say(&failure("FATAL", "28P01", "the password was changed"));
            }
            client.welcome()
        },
        |client| {
            loop {
                client.answer()?;
            }
        },
    );
    let care = Care {
        every: Duration::from_millis(20),
        age: Duration::from_millis(100),
        ..Care::default()
    };
    let pool = with_care(&server, 1, care);
    eventually("it is tried", || server.count("connection") > 2);
    run(&pool, ASK, vec![]).unwrap();
    assert_eq!(open(&pool), 1);
    let before = server.count("connection");
    is_refusing.store(false, Ordering::SeqCst);
    eventually("there is a new one", || {
        server.count("connection") > before + 1
    });
    run(&pool, ASK, vec![]).unwrap();
}

// [PRG-127]
#[test]
fn connections_that_nobody_needs_are_closed_but_one() {
    let server = good();
    let care = Care {
        every: Duration::from_millis(20),
        idle: Duration::from_millis(200),
        ..Care::default()
    };
    let pool = with_care(&server, 5, care);
    assert!(at_once(&pool, 50).iter().all(Result::is_ok));
    assert!(open(&pool) > 1);
    eventually("one is left", || open(&pool) == 1);
    thread::sleep(Duration::from_millis(300));
    assert_eq!(open(&pool), 1);
    let connections = server.count("connection");
    run(&pool, ASK, vec![]).unwrap();
    assert_eq!(server.count("connection"), connections);
}

// [PRG-127]
#[test]
fn forgotten_connections_cost_one_question_and_not_one_limit_each() {
    let is_forgotten = Arc::new(AtomicBool::new(false));
    let forgotten = Arc::clone(&is_forgotten);
    let server = Actor::new(move |client| {
        let is_from_before = !forgotten.load(Ordering::SeqCst);
        loop {
            let (kinds, text) = client.asked()?;
            if is_from_before && forgotten.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_secs(20));
            }
            client.reply(&kinds, &text)?;
        }
    });
    let care = Care {
        doubt: Duration::from_millis(100),
        answer: Duration::from_millis(300),
        ..Care::default()
    };
    let pool = with_care(&server, 5, care);
    assert!(at_once(&pool, 50).iter().all(Result::is_ok));
    is_forgotten.store(true, Ordering::SeqCst);
    thread::sleep(Duration::from_millis(200));
    let start = Instant::now();
    for _ in 0..6 {
        run(&pool, ASK, vec![]).unwrap();
    }
    assert!(
        start.elapsed() < Duration::from_millis(900),
        "{:?}",
        start.elapsed()
    );
}

// [PRG-127]
#[test]
fn a_statement_that_is_cancelled_is_stopped_and_its_connection_not_used_again() {
    let server = Actor::new(|client| {
        client.answer()?;
        client.answer()?;
        client.asked()?;
        // Until the client goes.
        client.asked().map(drop)
    });
    let pool = server.pool(1, 1000, 10_000).unwrap();
    reactor::tokio().block_on(async {
        let wait = Duration::from_millis(200);
        let work = async {
            let transaction = Arc::clone(&pool).begin(Isolation::Standard).await?;
            let ask = || Statement::new(&[ASK], vec![]);
            Arc::clone(&transaction).run(ask()).await?;
            transaction.run(ask()).await
        };
        assert!(time::timeout(wait, work).await.is_err());
    });
    run(&pool, ASK, vec![]).unwrap();
    eventually("the server hears it", || server.count("stop") == 1);
    assert_eq!(server.count("connection"), 2);
}
