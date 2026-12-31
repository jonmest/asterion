//! Rows in parts, and many rows for a table.

use std::fs;
use std::sync::Arc;
use std::time::Instant;

use asterion_runtime_database::{Added, Answer, Database, Isolation, Problem, Rows, Value};

use super::database::{Schema, ask, number, statement, text, wait, with_schema};

/// The most memory that this program has had, in KiB.
fn most_memory() -> usize {
    let status = fs::read_to_string("/proc/self/status").unwrap();
    let line = status
        .lines()
        .find(|line| line.starts_with("VmHWM:"))
        .unwrap();
    line.split_whitespace().nth(1).unwrap().parse().unwrap()
}

async fn all(rows: &Arc<dyn Rows>) -> Result<(usize, usize), Problem> {
    let (mut count, mut parts) = (0, 0);
    while let Some(part) = Arc::clone(rows).next().await? {
        count += part.rows.len();
        parts += 1;
    }
    Ok((count, parts))
}

// [PRG-129]
#[test]
fn a_million_rows_come_in_parts_that_take_little_memory() {
    with_schema("stream", |schema| {
        let ask = "select g as id, 'name ' || g as name, g::float8 as price, now() as at \
                   from generate_series(1, 1000000) g";
        let before = most_memory();
        let (count, parts) = wait(async {
            let rows = Arc::clone(&schema.pool)
                .open_rows(statement(ask, vec![]))
                .await?;
            all(&rows).await
        })
        .unwrap();
        assert_eq!(count, 1_000_000);
        assert!((100..1000).contains(&parts), "{parts}");
        // The other tests of this program run at the same time and need some as well.
        assert!(
            most_memory() - before < 200_000,
            "{} KiB",
            most_memory() - before
        );
    });
}

// [PRG-129]
#[test]
fn other_statements_run_between_the_parts_also_when_the_rows_get_large() {
    with_schema("between", |schema| {
        wait(async {
            let transaction = Arc::clone(&schema.pool).begin(Isolation::Standard).await?;
            // The first rows are small, so the server is asked for many, which are then large.
            let ask = "select g, repeat('x', case when g > 100 then 300000 else 1 end) \
                       from generate_series(1, 150) g";
            let rows = Arc::clone(&transaction)
                .open_rows(statement(ask, vec![]))
                .await?;
            let mut found = Vec::new();
            while let Some(part) = Arc::clone(&rows).next().await? {
                let size: usize = part.rows.len();
                assert!(size <= 100, "{size}");
                found.extend(part.rows.into_iter().map(|mut row| row.remove(0)));
                let other = Arc::clone(&transaction)
                    .run(statement("select 1", vec![]))
                    .await?;
                assert_eq!(other.rows, [[Value::Whole(1)]]);
            }
            let expected: Vec<Value> = (1..=150).map(Value::Whole).collect();
            assert_eq!(found, expected);
            transaction.commit().await
        })
        .unwrap();
    });
}

// [PRG-129]
#[test]
fn a_reader_that_leaves_ends_the_statement_and_gives_its_connection_back() {
    with_schema("leaves", |schema| {
        let pool = schema.other(1, 5000);
        let ask_all = "select g from generate_series(1, 10000000) g";
        for _ in 0..3 {
            let rows = wait(Arc::clone(&pool).open_rows(statement(ask_all, vec![]))).unwrap();
            let first = wait(Arc::clone(&rows).next()).unwrap().unwrap();
            assert_eq!(first.rows.len(), 100);
            drop(rows);
            assert_eq!(number(&pool, "select 1"), 1);
        }
        // The same in a transaction, which goes on.
        wait(async {
            let transaction = Arc::clone(&pool).begin(Isolation::Standard).await?;
            let rows = Arc::clone(&transaction)
                .open_rows(statement(ask_all, vec![]))
                .await?;
            Arc::clone(&rows).next().await?;
            drop(rows);
            Arc::clone(&transaction)
                .run(statement("select 1", vec![]))
                .await?;
            let open = "select count(*) from pg_cursors where name like 'asterion%'";
            let open = Arc::clone(&transaction)
                .run(statement(open, vec![]))
                .await?;
            assert_eq!(open.rows, [[Value::Whole(0)]]);
            transaction.commit().await
        })
        .unwrap();
        let none = wait(async {
            let rows = Arc::clone(&pool).open_rows(statement("select 1 as a where false", vec![]));
            let rows = rows.await?;
            let first: Option<Answer> = Arc::clone(&rows).next().await?;
            assert_eq!(first.map(|part| part.columns.len()), Some(1));
            rows.next().await
        });
        assert_eq!(none, Ok(None));
    });
}

// [PRG-125], [PRG-129]
#[test]
fn an_answer_that_is_too_large_is_told_and_its_rows_can_come_in_parts() {
    with_schema("large", |schema| {
        let ask_all = "select repeat('x', 1000000) from generate_series(1, 400)";
        let Problem::TooLarge {
            most_bytes,
            message,
        } = schema.fails(ask_all)
        else {
            panic!("another problem");
        };
        assert_eq!(most_bytes, 256 * 1024 * 1024);
        assert!(message.contains("the statement was stopped"), "{message}");
        let found = wait(async {
            let rows = Arc::clone(&schema.pool)
                .open_rows(statement(ask_all, vec![]))
                .await?;
            all(&rows).await
        });
        assert_eq!(found.unwrap().0, 400);
    });
}

fn sales(count: i64) -> Added {
    let row = |number: i64| {
        vec![
            Value::Whole(number),
            if number % 3 == 0 {
                Value::Null
            } else {
                Value::Text(format!("a\tb\\{number}\n").into())
            },
            Value::Exact(format!("{number}.50").into()),
            Value::Items(vec![Value::Text("x,\"y\"".into()), Value::Null]),
        ]
    };
    Added {
        table: "sales".into(),
        columns: ["id", "name", "price", "tags"].map(str::to_owned).to_vec(),
        rows: (1..=count).map(row).collect(),
    }
}

const SALES: &str = "create table sales (
  id int4 primary key, name text, price numeric(12, 2), tags text[], note text default 'new'
)";

fn add(schema: &Schema, added: Added) -> Result<(), Problem> {
    wait(Arc::clone(&schema.pool).copy_rows(added))
}

// [PRG-129]
#[test]
fn many_rows_are_added_all_or_none() {
    with_schema("copy", |schema| {
        schema.run(SALES);
        let start = Instant::now();
        add(schema, sales(100_000)).unwrap();
        assert!(start.elapsed().as_secs() < 10);
        assert_eq!(
            schema.number("select count(*) from sales where note = 'new'"),
            100_000
        );
        let one = "select name, price, tags from sales where id in (1, 3) order by id";
        let tags = Value::Items(vec![text("x,\"y\""), Value::Null]);
        let expected = [
            [text("a\tb\\1\n"), Value::Exact("1.50".into()), tags.clone()],
            [Value::Null, Value::Exact("3.50".into()), tags],
        ];
        assert_eq!(schema.run(one), expected);
        schema.run("delete from sales where id > 9");
        // One row that breaks a rule, one with a value that does not fit, and none.
        let mut twice = sales(30_000);
        twice.rows[20_000][0] = Value::Whole(12);
        twice.rows.drain(..9);
        let Err(Problem::Violated { name, message, .. }) = add(schema, twice) else {
            panic!("it was added");
        };
        assert_eq!(name, "sales_pkey");
        assert!(message.ends_with(", in row 19992 of 29991"), "{message}");
        let mut wrong = sales(20);
        wrong.rows[11][0] = text("secret");
        let message = "the value for `id` in row 12 is a `String`, but the database has the type \
                       `int4` there";
        assert_eq!(add(schema, wrong), Err(Problem::BadValue(message.into())));
        let mut long = sales(20);
        long.rows.drain(..10);
        long.rows[3][2] = Value::Exact("12345678901234567890".into());
        let Err(Problem::BadInput(message)) = add(schema, long) else {
            panic!("it was added");
        };
        assert!(
            message.contains("in row 4 of 10") && !message.contains("1234567890"),
            "{message}"
        );
        add(schema, sales(0)).unwrap();
        assert_eq!(schema.number("select count(*) from sales"), 9);
    });
}

// [PRG-129]
#[test]
fn tables_that_take_no_copy_get_their_rows_as_well() {
    with_schema("rights", |schema| {
        schema.run(SALES);
        let role = "asterion_rights";
        for text in [
            &format!("drop role if exists {role}"),
            &format!("create role {role} login password 'pw'"),
            &format!("grant usage on schema asterion_rights to {role}"),
            &format!("grant insert on sales to {role}"),
        ] {
            schema.run(text);
        }
        let address = schema.through(&schema.place());
        let address = address.replace("postgres:pw@", &format!("{role}:pw@"));
        let pool = super::database::open(&address, 2, 20_000);
        let add = |added: Added| wait(Arc::clone(&pool).copy_rows(added));
        // This role can add rows and read none.
        add(sales(10)).unwrap();
        // Now the table has rules for its rows, which the pool does not know yet.
        schema.run("alter table sales enable row level security");
        schema.run("create policy cheap on sales for insert with check (price < 60000)");
        let mut more = sales(50_000);
        more.rows.drain(..10);
        add(more).unwrap();
        assert_eq!(schema.number("select count(*) from sales"), 50_000);
        let mut dear = sales(70_000);
        dear.rows.drain(..50_000);
        let problem = add(dear).unwrap_err();
        assert!(
            matches!(&problem, Problem::Rejected { code, .. } if code == "42501"),
            "{problem:?}"
        );
        assert_eq!(schema.number("select count(*) from sales"), 50_000);
        // A view takes rows with `insert` only.
        schema.run("create view shown as select id, name, price, tags from sales");
        let mut through = sales(50_010);
        through.rows.drain(..50_000);
        through.table = "asterion_rights.shown".into();
        wait(Arc::clone(&schema.pool).copy_rows(through)).unwrap();
        assert_eq!(schema.number("select count(*) from sales"), 50_010);
        drop(pool);
        schema.run(&format!("drop owned by {role}"));
        ask(&schema.pool, &format!("drop role {role}")).unwrap();
    });
}

// [PRG-129]
#[test]
fn rows_that_are_added_in_a_transaction_go_with_it() {
    with_schema("inside", |schema| {
        schema.run(SALES);
        wait(async {
            let transaction = Arc::clone(&schema.pool).begin(Isolation::Standard).await?;
            Arc::clone(&transaction).copy_rows(sales(1000)).await?;
            let count = statement("select count(*) from sales", vec![]);
            let count = Arc::clone(&transaction).run(count).await?;
            assert_eq!(count.rows, [[Value::Whole(1000)]]);
            Ok::<(), Problem>(())
        })
        .unwrap();
        assert_eq!(schema.number("select count(*) from sales"), 0);
    });
}

// [PRG-129]
#[test]
fn a_server_that_talks_while_it_gets_rows_does_not_stand_still() {
    with_schema("talks", |schema| {
        schema.run(SALES);
        schema.run(
            "create function talk() returns trigger language plpgsql as $$ begin
               raise warning '%', repeat('x', 5000); return new; end $$",
        );
        schema.run("create trigger t before insert on sales for each row execute function talk()");
        add(schema, sales(20_000)).unwrap();
        assert_eq!(schema.number("select count(*) from sales"), 20_000);
    });
}

// [PRG-215]
#[test]
fn a_name_that_would_be_cut_reaches_no_other_table() {
    with_schema("cut", |schema| {
        let fits = "a".repeat(63);
        schema.run(&format!("create table \"{fits}\" (id int4)"));
        let one_row = |table: String| Added {
            table,
            columns: vec!["id".to_owned()],
            rows: vec![vec![Value::Whole(1)]],
        };
        add(schema, one_row(fits.clone())).unwrap();
        let long = format!("{fits}b");
        let answers = [
            add(schema, one_row(long.clone())),
            ask(&schema.pool, &format!("select * from \"{long}\"")).map(drop),
        ];
        for answer in answers {
            assert!(matches!(answer, Err(Problem::BadValue(_))), "{answer:?}");
        }
        assert_eq!(
            schema.number(&format!("select count(*) from \"{fits}\"")),
            1
        );
    });
}
