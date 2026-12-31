//! Migrations.

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use asterion_runtime_database::{Database, Isolation, Migration, Problem, Runs, Value};
use tokio::time;

use super::database::{Schema, seconds, statement, text, wait, with_schema};

fn migration(name: &str, sql: &str) -> Migration {
    Migration {
        name: name.to_owned(),
        sql: sql.to_owned(),
        runs: Runs::InTransaction,
    }
}

/// One whose statements run one after the other.
fn one_by_one(name: &str, sql: &str) -> Migration {
    Migration {
        runs: Runs::OneByOne,
        ..migration(name, sql)
    }
}

fn migrate(schema: &Schema, all: &[Migration], within: Duration) -> Result<(), Problem> {
    wait(Arc::clone(&schema.pool).migrate(all.to_vec(), within))
}

fn shops() -> Vec<Migration> {
    vec![
        migration(
            "0001-shops.sql",
            "-- The shops; and their cities.\ncreate table shops (id int primary key, name text);\n\
             insert into shops select g, 'shop ' || g from generate_series(1, 1000) g;\n\
             create function f() returns int language sql as $$ select 1; $$;\n",
        ),
        one_by_one(
            "0002-name.sql",
            "drop index concurrently if exists shops_by_name;\n\
             create index concurrently shops_by_name on shops (name);\n",
        ),
    ]
}

/// The problem of a migration, with its name.
fn wrong(result: Result<(), Problem>) -> String {
    match result {
        Err(Problem::BadMigration { name, problem }) => format!("{name} {problem}"),
        other => panic!("{other:?}"),
    }
}

// [PRG-129]
#[test]
fn programs_that_start_together_share_the_migrations() {
    with_schema("together", |schema| {
        let all = shops();
        thread::scope(|scope| {
            let programs: Vec<_> = (0..4)
                .map(|_| scope.spawn(|| migrate(schema, &all, seconds(60))))
                .collect();
            for program in programs {
                assert_eq!(program.join().unwrap(), Ok(()));
            }
        });
        let applied = schema.run("select position, name from asterion_migrations order by 1");
        let expected = [
            [Value::Whole(1), text("0001-shops.sql")],
            [Value::Whole(2), text("0002-name.sql")],
        ];
        assert_eq!(applied, expected);
        // A version that knows fewer of them starts again. Line ends do not count, the rest does.
        migrate(schema, &all[..1], seconds(60)).unwrap();
        let mut same = all.clone();
        same[0].sql = same[0].sql.replace('\n', "\r\n");
        migrate(schema, &same, seconds(60)).unwrap();
        same[0].sql.push_str("select 1;");
        let changed = wrong(migrate(schema, &same, seconds(60)));
        assert_eq!(changed, "0001-shops.sql was changed after it was applied");
        let other = [migration("0001-other.sql", "select 1"), all[0].clone()];
        let moved = wrong(migrate(schema, &other, seconds(60)));
        assert_eq!(
            moved,
            "0001-shops.sql was applied, but the program now has `0001-other.sql` at its position"
        );
    });
}

// [PRG-129]
#[test]
fn a_migration_that_fails_leaves_nothing_and_keeps_those_before_it() {
    with_schema("fails", |schema| {
        let mut all = vec![
            migration("1", "create table a (b int); insert into a values (1)"),
            migration("2", "create table c (d int);\nselect * from nowhere;"),
        ];
        let problem = wrong(migrate(schema, &all, seconds(60)));
        assert_eq!(
            problem,
            "2 failed at its statement 2: relation \"nowhere\" does not exist at `nowhere` (42P01)"
        );
        assert_eq!(schema.number("select count(*) from a"), 1);
        assert_eq!(schema.number("select count(*) from asterion_migrations"), 1);
        assert!(schema.run("select to_regclass('c')::text") == [[Value::Null]]);
        for (sql, expected) in [
            (
                "create table c (d int); commit;",
                "2 has the statement `commit`: ",
            ),
            ("-- nothing\n", "2 has no statement"),
        ] {
            all[1].sql = sql.to_owned();
            let problem = wrong(migrate(schema, &all, seconds(60)));
            assert!(problem.starts_with(expected), "{problem}");
        }
    });
}

// [PRG-127], [PRG-222]
#[test]
fn what_a_migration_sets_for_its_connection_is_gone_after_it() {
    with_schema("migration_settings", |schema| {
        // As the files of `pg_dump` begin.
        let mut all = vec![migration(
            "1",
            "set statement_timeout = 1234; create temporary table shops (hidden int); \
             select pg_advisory_lock(77), pg_catalog.set_config('search_path', '', false)",
        )];
        migrate(schema, &all, seconds(60)).unwrap();
        // It would not find the table without its `search_path`.
        all.push(migration(
            "2",
            "create table shops (name text); set role pg_monitor",
        ));
        migrate(schema, &all, seconds(60)).unwrap();
        for _ in 0..5 {
            assert_eq!(schema.number("select count(name) from shops"), 0);
            let settings = "select current_setting('statement_timeout'), current_user = session_user, \
                 (select count(*) from pg_locks where locktype = 'advisory' and objid = 77)";
            let expected = [[text("0"), Value::Flag(true), Value::Whole(0)]];
            assert_eq!(schema.run(settings), expected);
        }
    });
}

// [PRG-129]
#[test]
fn an_index_that_was_not_finished_is_a_failure() {
    with_schema("broken", |schema| {
        schema.run("create table shops (name text)");
        schema.run("insert into shops values ('a'), ('a')");
        let unique = |sql: &str| [one_by_one("index", sql)];
        let first = "create unique index concurrently shops_name on shops (name)";
        let problem = wrong(migrate(schema, &unique(first), seconds(60)));
        assert!(
            problem.contains("could not create unique index"),
            "{problem}"
        );
        // The next start says what is in the way, and not only that the name is taken.
        let problem = wrong(migrate(schema, &unique(first), seconds(60)));
        assert!(
            problem.starts_with("index left the index `shops_name` broken"),
            "{problem}"
        );
        // The index is there and broken, and this would say that all is well.
        let again = "create unique index concurrently if not exists shops_name on shops (name)";
        let problem = wrong(migrate(schema, &unique(again), seconds(60)));
        assert!(
            problem.starts_with("index left the index `shops_name` broken"),
            "{problem}"
        );
        assert_eq!(schema.number("select count(*) from asterion_migrations"), 0);
        schema.run("delete from shops where ctid = '(0,1)'");
        let good = format!("drop index concurrently if exists shops_name;\n{first};");
        migrate(schema, &unique(&good), seconds(60)).unwrap();
    });
}

// [PRG-129]
#[test]
fn a_migration_that_waits_for_a_lock_lets_others_through() {
    with_schema("waits", |schema| {
        schema.run("create table orders (id int)");
        thread::scope(|scope| {
            let reader = scope.spawn(|| {
                wait(async {
                    let reads = Arc::clone(&schema.pool).begin(Isolation::Standard).await?;
                    let all = statement("select * from orders", vec![]);
                    Arc::clone(&reads).run(all).await?;
                    time::sleep(seconds(4)).await;
                    reads.commit().await
                })
            });
            thread::sleep(Duration::from_millis(300));
            let change = [migration("1", "alter table orders add column note text")];
            let changer = scope.spawn(move || migrate(schema, &change, seconds(60)));
            thread::sleep(Duration::from_millis(300));
            // This waits behind the change, but not until the reader ends.
            let start = Instant::now();
            schema.run("select count(*) from orders");
            assert!(
                start.elapsed() < Duration::from_millis(2500),
                "{:?}",
                start.elapsed()
            );
            assert_eq!(reader.join().unwrap(), Ok(()));
            assert_eq!(changer.join().unwrap(), Ok(()));
        });
        schema.run("select note from orders");
        // It ends when its time is over.
        let held = wait(Arc::clone(&schema.pool).begin(Isolation::Standard)).unwrap();
        wait(Arc::clone(&held).run(statement("lock table orders", vec![]))).unwrap();
        let change = [
            migration("1", "alter table orders add column note text"),
            migration("2", "alter table orders drop column note"),
        ];
        let ended = || migrate(schema, &change, seconds(3)).unwrap_err();
        // The other tests use the same database, and only one program at a time changes its tables. Their
        // turn can take longer than these seconds, and says nothing about the lock.
        let another = |problem: &Problem| matches!(problem, Problem::Conflict(why) if why.starts_with("another program"));
        let mut problem = ended();
        let start = Instant::now();
        while another(&problem) && start.elapsed() < seconds(60) {
            problem = ended();
        }
        assert!(
            matches!(&problem, Problem::Conflict(why) if why.contains("`2`")),
            "{problem:?}"
        );
    });
}
