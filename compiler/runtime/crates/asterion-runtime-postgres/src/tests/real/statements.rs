//! Statements while others change the tables, and through a pooler.

use std::sync::Arc;

use asterion_runtime_database::{Database, Isolation, Value};

use super::database::{ask, open, pooler, run, statement, text, wait, with, with_schema};
use crate::pool::Pool;

// [PRG-125]
#[test]
fn a_table_that_changes_between_two_statements_is_no_failure() {
    with_schema("changing", |schema| {
        schema.run("create table notes (id int4, body text)");
        schema.run("insert into notes values (1, 'a')");
        let one = || schema.run("select * from notes").remove(0);
        assert_eq!(one(), [Value::Whole(1), text("a")]);
        schema.run("alter table notes add column at inet default '10.0.0.1'");
        assert_eq!(one(), [Value::Whole(1), text("a"), Value::Unread]);
        assert_eq!(one(), [Value::Whole(1), text("a"), text("10.0.0.1")]);
        schema.run("alter table notes drop column at");
        assert_eq!(one(), [Value::Whole(1), text("a")]);
        // The type of a value changes too, and the next value only fits the new one.
        let add = |number| {
            wait(run(
                &schema.pool,
                "insert into notes (id) values (?)",
                vec![number],
            ))
        };
        add(Value::Whole(2)).unwrap();
        schema.run("alter table notes alter column id type int8");
        add(Value::Whole(5_000_000_000)).unwrap();
        // The same in a transaction, where a failure would end it.
        wait(async {
            let transaction = Arc::clone(&schema.pool).begin(Isolation::Standard).await?;
            let run = |text: &str| Arc::clone(&transaction).run(statement(text, vec![]));
            run("select * from notes").await?;
            run("alter table notes add column again int").await?;
            assert_eq!(run("select * from notes").await?.columns.len(), 3);
            Arc::clone(&transaction).commit().await
        })
        .unwrap();
    });
}

// [PRG-125]
#[test]
fn a_type_that_was_made_anew_is_found() {
    with_schema("anew", |schema| {
        for name in ["good", "better", "best"] {
            schema.run("drop table if exists days");
            schema.run("drop type if exists mood");
            schema.run(&format!("create type mood as enum ('{name}')"));
            schema.run("create table days (mood mood, moods mood[])");
            let values = vec![text(name), Value::Items(vec![text(name), Value::Null])];
            wait(run(
                &schema.pool,
                "insert into days values (?, ?)",
                values.clone(),
            ))
            .unwrap();
            assert_eq!(schema.run("select * from days"), [values]);
        }
    });
}

// [PRG-125]
#[test]
fn programs_that_share_connections_get_their_own_answers() {
    let Some(address) = pooler() else {
        return;
    };
    let programs: Vec<_> = (0..4).map(|_| open(&address, 4, 10_000)).collect();
    wait(async {
        let mut tasks = Vec::new();
        for (number, program) in programs.iter().enumerate() {
            tasks.extend((0..4).map(|_| tokio::spawn(asks(Arc::clone(program), number))));
        }
        for task in tasks {
            task.await.unwrap();
        }
    });
}

/// Asks for the own name many times.
async fn asks(program: Arc<Pool>, number: usize) {
    let own = Value::Text(format!("program {number}").into());
    let ask = format!("select 'program {number}' from pg_sleep(0.001) where ? = 'a'");
    for _ in 0..200 {
        let answer = run(&program, &ask, vec![text("a")]).await.unwrap();
        assert_eq!(answer.rows, [[own.clone()]]);
    }
}

// [PRG-125], [PRG-127]
#[test]
fn a_pooler_can_do_all_that_a_server_can() {
    let Some(address) = pooler() else {
        return;
    };
    let pool = open(&with(&address, "options=-csearch_path%3Dpooled"), 3, 10_000);
    let run_all = |all: &[&str]| {
        for text in all {
            ask(&pool, text).unwrap_or_else(|problem| panic!("{text}: {problem:?}"));
        }
    };
    run_all(&[
        "drop schema if exists pooled cascade",
        "create schema pooled",
        "create table a (id int primary key, place inet)",
        "insert into a values (1, '10.0.0.1')",
        "select * from a",
        "alter table a add column more int",
        "select * from a",
        "drop schema pooled cascade",
    ]);
}
