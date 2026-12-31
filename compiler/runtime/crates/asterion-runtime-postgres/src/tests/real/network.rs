//! A network that breaks, and a server that ends connections.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_database::{Database, Isolation, Problem, Value};
use tokio::time;

use super::database::{ask, number, open, run, seconds, statement, wait, with, with_schema};
use crate::tests::proxy::Proxy;

fn is_unknown(problem: &Problem) -> bool {
    matches!(problem, Problem::ConnectionLost(_))
}

// [PRG-126]
#[test]
fn what_was_kept_without_an_answer_is_not_told_as_stopped() {
    with_schema("mute", |schema| {
        schema.run("create table late (id int)");
        let proxy = Proxy::new(schema.place());
        let pool = open(&schema.through(&proxy.address.to_string()), 1, 500);
        let add = "insert into late values (1)";
        ask(&pool, add).unwrap();
        // The server does what it is told, and its answer does not arrive.
        proxy.mute();
        let problem = ask(&pool, add).unwrap_err();
        assert!(is_unknown(&problem), "{problem:?}");
        proxy.unmute();
        assert_eq!(number(&pool, "select count(*) from late"), 2);
        let problem = wait(async {
            let transaction = Arc::clone(&pool).begin(Isolation::Standard).await?;
            Arc::clone(&transaction).run(statement(add, vec![])).await?;
            proxy.mute();
            transaction.commit().await
        });
        assert!(is_unknown(&problem.unwrap_err()));
        proxy.unmute();
        assert_eq!(number(&pool, "select count(*) from late"), 3);
        // Without a commit, it is known that nothing was kept.
        let problem = wait(async {
            let transaction = Arc::clone(&pool).begin(Isolation::Standard).await?;
            proxy.mute();
            transaction.run(statement(add, vec![])).await
        });
        assert_eq!(problem, Err(Problem::late(Duration::from_millis(500))));
        proxy.unmute();
        assert_eq!(number(&pool, "select count(*) from late"), 3);
    });
}

// [PRG-125], [PRG-126]
#[test]
fn a_connection_that_ends_at_any_byte_never_gives_a_wrong_answer() {
    with_schema("cuts", |schema| {
        schema.run("create table done (id int primary key)");
        let proxy = Proxy::new(schema.place());
        let address = schema.through(&proxy.address.to_string());
        let (mut good, mut unknown) = (0, 0);
        // The login is the same each time but for a few bytes.
        drop(open(&address, 1, 5000));
        let login = proxy.passed();
        let during = (0..login).step_by(150);
        for bytes in during.chain((login - 20..login + 300).step_by(5)) {
            proxy.cut_after(None);
            let pool = open(&address, 1, 5000);
            proxy.cut();
            thread::sleep(Duration::from_millis(10));
            // The first statement needs a new connection, which breaks during the login or later.
            proxy.cut_after(Some(bytes));
            let id = i64::try_from(bytes).unwrap();
            let add = "insert into done values (?) returning id";
            let work = run(&pool, add, vec![Value::Whole(id)]);
            let within = Duration::from_millis(700);
            let Ok(done) = wait(async { time::timeout(within, work).await }) else {
                // The login never ends, so it is tried again.
                continue;
            };
            let is_kept = schema.number(&format!("select count(*) from done where id = {id}")) == 1;
            match done {
                Ok(answer) => {
                    assert_eq!(answer.rows, [[Value::Whole(id)]]);
                    assert!(is_kept);
                    good += 1;
                }
                Err(Problem::NotConnected(_)) => assert!(!is_kept, "{bytes}"),
                Err(problem) => {
                    assert!(is_unknown(&problem), "{problem:?}");
                    unknown += 1;
                }
            }
        }
        assert!(good > 10 && unknown > 0, "{good} good, {unknown} unknown");
    });
}

// [PRG-127]
#[test]
fn a_server_notices_by_itself_when_the_program_is_gone() {
    with_schema("watched", |schema| {
        let pool = open(&schema.address, 1, 5000);
        let watched = "select current_setting('tcp_keepalives_idle')::int8 * 1000000 \
                       + current_setting('tcp_keepalives_interval')::int8 * 100000 \
                       + current_setting('tcp_keepalives_count')::int8 * 10000 \
                       + current_setting('tcp_user_timeout')::int8 / 1000";
        let expected = 15 * 1_000_000 + 5 * 100_000 + 3 * 10_000 + 60;
        assert_eq!(number(&pool, watched), expected);
        // It looks at the connection while it works on a statement, too.
        let looks = "select extract(epoch from current_setting('client_connection_check_interval')\
                     ::interval)::int8";
        assert_eq!(number(&pool, looks), 10);
        let other = "options=-c%20client_connection_check_interval=3s";
        assert_eq!(
            number(&open(&with(&schema.address, other), 1, 5000), looks),
            3
        );
        // Also after everything was taken off the connection.
        assert_eq!(
            number(&pool, "select length(set_config('a.b', 'c', false))"),
            1
        );
        assert_eq!(number(&pool, watched), expected);
        // What somebody set stays.
        let own = with(&schema.address, "options=-c%20tcp_keepalives_idle=7");
        let own = open(&own, 1, 5000);
        assert_eq!(
            number(&own, "select current_setting('tcp_keepalives_idle')::int8"),
            7
        );
    });
}

// [PRG-126], [PRG-127]
#[test]
fn a_connection_that_the_server_ends_says_why_and_the_next_one_works() {
    with_schema("killed", |schema| {
        let end = schema.fails("select pg_terminate_backend(pg_backend_pid())");
        let message = "the server closed the connection: terminating connection due to \
                       administrator command; nothing was kept";
        assert_eq!(end, Problem::NotConnected(message.into()));
        assert_eq!(schema.number("select 1"), 1);
        let idle = wait(async {
            let transaction = Arc::clone(&schema.pool).begin(Isolation::Standard).await?;
            let run = |text: &str| Arc::clone(&transaction).run(statement(text, vec![]));
            run("set local idle_in_transaction_session_timeout = 100").await?;
            time::sleep(Duration::from_millis(400)).await;
            run("select 1").await
        });
        let Err(Problem::NotConnected(message)) = idle else {
            panic!("{idle:?}");
        };
        assert!(message.contains("idle-in-transaction timeout"), "{message}");
        // All idle connections are ended while nobody looks, as when the server starts again.
        let named = with(&schema.address, "application_name=asterion_killed");
        let pool = open(&named, 4, 5000);
        let sleep = || run(&pool, "select pg_sleep(0.1)", vec![]);
        wait(async {
            let all = [sleep(), sleep(), sleep(), sleep()].map(tokio::spawn);
            for one in all {
                one.await.unwrap().unwrap();
            }
        });
        assert_eq!(pool.usage().unwrap().connections, 4);
        let end = "select count(pg_terminate_backend(pid)) from pg_stat_activity \
                   where application_name = 'asterion_killed'";
        assert_eq!(schema.number(end), 4);
        thread::sleep(Duration::from_millis(200));
        for _ in 0..4 {
            assert_eq!(number(&pool, "select 1"), 1);
        }
    });
}

// [PRG-126], [PRG-127]
#[test]
fn a_statement_that_is_stopped_leaves_nothing_running() {
    with_schema("stopped", |schema| {
        schema.run("create table kept (id int)");
        let pool = schema.other(2, 300);
        let start = Instant::now();
        let late = ask(&pool, "insert into kept select 1 from pg_sleep(30)").unwrap_err();
        assert_eq!(late, Problem::late(Duration::from_millis(300)));
        // A limit of the server is told in its own words.
        let own = wait(async {
            let transaction = Arc::clone(&pool).begin(Isolation::Standard).await?;
            let run = |text: &str| Arc::clone(&transaction).run(statement(text, vec![]));
            run("set local statement_timeout = 50").await?;
            run("select pg_sleep(30)").await
        });
        let message = "canceling statement due to statement timeout";
        assert_eq!(own, Err(Problem::TimedOut(message.into())));
        // A task that does not wait any more.
        let gone = wait(async {
            let sleep = run(
                &schema.pool,
                "insert into kept select 2 from pg_sleep(31)",
                vec![],
            );
            time::timeout(Duration::from_millis(100), sleep).await
        });
        assert!(gone.is_err());
        assert!(start.elapsed() < seconds(5));
        thread::sleep(Duration::from_millis(500));
        let running = "select count(*) from pg_stat_activity where state = 'active' \
                       and query like 'insert into kept select % from pg_sleep%'";
        assert_eq!(schema.number(running), 0);
        assert_eq!(schema.number("select count(*) from kept"), 0);
    });
}

// [PRG-126]
#[test]
fn a_transaction_goes_on_after_a_part_of_it_that_was_stopped() {
    with_schema("parts", |schema| {
        schema.run("create table kept (id int)");
        let pool = schema.other(1, 300);
        wait(async {
            let outer = Arc::clone(&pool).begin(Isolation::Standard).await?;
            let add = |id: i64| statement("insert into kept values (?)", vec![Value::Whole(id)]);
            Arc::clone(&outer).run(add(1)).await?;
            let inner = Arc::clone(&outer).begin(Isolation::Standard).await?;
            Arc::clone(&inner).run(add(2)).await?;
            let sleep = Arc::clone(&inner).run(statement("select pg_sleep(9)", vec![]));
            assert_eq!(sleep.await, Err(Problem::late(Duration::from_millis(300))));
            drop(inner);
            Arc::clone(&outer).run(add(3)).await?;
            outer.commit().await
        })
        .unwrap();
        let kept = [[Value::Whole(1)], [Value::Whole(3)]];
        assert_eq!(schema.run("select id from kept order by id"), kept);
    });
}

// [PRG-125]
#[test]
fn a_large_value_goes_there_and_back() {
    with_schema("heavy", |schema| {
        let count = 8 * 1024 * 1024;
        let heavy = Value::Text("å".repeat(count).into());
        let values = vec![heavy.clone(), heavy.clone()];
        let ask = run(&schema.pool, "select ?::text, length(?)", values);
        let rows = wait(ask).unwrap().rows;
        assert!(rows[0][0] == heavy);
        assert_eq!(rows[0][1], Value::Whole(i64::try_from(count).unwrap()));
    });
}
