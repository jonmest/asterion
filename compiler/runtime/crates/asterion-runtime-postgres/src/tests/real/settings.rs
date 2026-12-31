//! What one user of a connection leaves for the next one, and what failures say.

use std::sync::Arc;

use asterion_runtime_database::{Constraint, Database, Isolation, Problem, Value};

use super::database::{run, statement, text, wait, with_schema};

// [PRG-127]
#[test]
fn a_setting_or_a_lock_is_gone_before_the_next_user() {
    with_schema("settings", |schema| {
        let pool = schema.other(1, 5000);
        let first =
            |ask: &str| wait(run(&pool, ask, vec![])).map(|mut answer| answer.rows.remove(0));
        let pid = first("select pg_backend_pid()").unwrap();
        first("select set_config('app.tenant', 'ada', false)").unwrap();
        let tenant = "select current_setting('app.tenant', true)";
        let after = first(tenant).unwrap().remove(0);
        assert!(after == text("") || after == Value::Null, "{after:?}");
        wait(run(
            &pool,
            "do $$ begin perform pg_advisory_lock(7); end $$",
            vec![],
        ))
        .unwrap();
        let locks = "select count(*) from pg_locks where locktype = 'advisory' and objid = 7";
        assert_eq!(first(locks).unwrap(), [Value::Whole(0)]);
        let refused = wait(run(&pool, "create temp table short (id int)", vec![])).unwrap_err();
        assert!(
            refused
                .message()
                .starts_with("a temporary table or view is gone"),
            "{refused:?}"
        );
        // It was the same connection all the time, and the address still says where names are.
        assert_eq!(first("select pg_backend_pid()").unwrap(), pid);
        assert_eq!(
            first("show search_path").unwrap(),
            [text("asterion_settings")]
        );
        // In a transaction, a setting is one of the transaction.
        let inside = wait(async {
            let transaction = Arc::clone(&pool).begin(Isolation::Standard).await?;
            let set = statement(
                "select set_config('app.tenant', ?, true)",
                vec![text("bob")],
            );
            Arc::clone(&transaction).run(set).await?;
            let found = Arc::clone(&transaction)
                .run(statement(tenant, vec![]))
                .await?;
            transaction.commit().await?;
            Ok::<_, Problem>(found.rows)
        });
        assert_eq!(inside.unwrap(), [[text("bob")]]);
        assert_ne!(first(tenant).unwrap(), [text("bob")]);
    });
}

// [PRG-127]
#[test]
fn a_procedure_that_ends_its_transaction_does_not_end_ours() {
    with_schema("procedures", |schema| {
        schema.run("create table steps (id int)");
        schema.run(
            "create procedure two() language plpgsql as $$ begin
               insert into steps values (1); commit; insert into steps values (2); end $$",
        );
        schema.run("call two()");
        assert_eq!(schema.number("select count(*) from steps"), 2);
    });
}

// [PRG-126]
#[test]
fn a_failure_shows_the_place_the_hint_and_no_value() {
    with_schema("failures", |schema| {
        schema.run("create table users (id int, name text unique, age int check (age > 0))");
        let fails = |ask: &str, values: Vec<Value>| {
            wait(run(&schema.pool, ask, values))
                .unwrap_err()
                .message()
                .to_owned()
        };
        let found = fails("select names\n  from users", vec![]);
        let expected = "column \"names\" does not exist at `names from users`; perhaps you meant to \
                        reference the column \"users.name\"";
        assert_eq!(found, expected);
        assert_eq!(
            fails("nonsense 1", vec![]),
            "syntax error at or near \"nonsense\" at `nonsense 1`"
        );
        for (ask, value) in [
            ("select ?::text::int", text("secret-2")),
            ("select ?::int[]", text("{1,secret-3}")),
            (
                "select 1 / (length(?) - 8), 'secret-4'::int",
                text("secret-4"),
            ),
            ("select ?::text::date", text("secret-5")),
            ("select ?::text::json", text("{secret-6}")),
            (
                "select (?::int8)::int4",
                Value::Whole(4_111_111_111_111_111),
            ),
            ("select ?::text::numeric(3)", text("secret-7")),
        ] {
            let ask_text = ask.replace("'secret-4'", "?::text");
            let values = vec![value; ask_text.matches('?').count()];
            let message = fails(&ask_text, values);
            assert!(
                !message.contains("secret") && !message.contains("4111"),
                "{message}"
            );
        }
        schema.run(
            "create function refuse() returns trigger language plpgsql as $$ begin
               raise exception 'the user % is not wanted', new.name; end $$",
        );
        schema.run("create trigger t before insert on users execute function refuse()");
        schema.run("drop trigger t on users");
        schema
            .run("create trigger t before insert on users for each row execute function refuse()");
        let raised = fails(
            "insert into users (name) values (?)",
            vec![text("secret-8")],
        );
        assert_eq!(raised, "the user ... is not wanted");
    });
}

// [PRG-28], [PRG-126]
#[test]
fn a_transaction_in_the_way_is_a_conflict() {
    with_schema("conflicts", |schema| {
        schema.run("create table stock (item text primary key, available int not null check (available >= 0))");
        schema.run("insert into stock values ('cup', 1)");
        let nowait = wait(async {
            let first = Arc::clone(&schema.pool).begin(Isolation::Standard).await?;
            Arc::clone(&first)
                .run(statement("select * from stock for update", vec![]))
                .await?;
            let second = run(
                &schema.pool,
                "select * from stock for update nowait",
                vec![],
            );
            second.await
        });
        assert!(matches!(nowait, Err(Problem::Conflict(_))), "{nowait:?}");
        let broken = schema.fails("update stock set available = -1");
        let Problem::Violated {
            constraint,
            name,
            table,
            ..
        } = broken
        else {
            panic!("{broken:?}");
        };
        assert_eq!(constraint, Constraint::Check);
        assert_eq!(
            (name.as_str(), table.as_str()),
            ("stock_available_check", "stock")
        );
        let only_reads = wait(async {
            let reads = Arc::clone(&schema.pool).begin(Isolation::ReadOnly).await?;
            reads.run(statement("delete from stock", vec![])).await
        });
        assert!(matches!(&only_reads, Err(Problem::Rejected { code, .. }) if code == "25006"));
    });
}
