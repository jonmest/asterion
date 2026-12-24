//! Values there and back.

use asterion_runtime_database::Value;

use super::database::{run, text, wait, with_schema};

// [PRG-125]
#[test]
fn a_type_without_one_here_is_read_as_the_server_writes_it() {
    with_schema("types", |schema| {
        for (sql, expected) in [
            ("interval '1 day 02:03:04.5'", "1 day 02:03:04.5"),
            ("inet '10.0.0.1/8'", "10.0.0.1/8"),
            ("int4range(1, 5)", "[1,5)"),
            ("row(1, 'a b')", "(1,\"a b\")"),
            ("array[[1, 2], [3, null]]", "{{1,2},{3,NULL}}"),
            ("array[inet '10.0.0.1']", "{10.0.0.1}"),
            ("money '1.50'", "$1.50"),
            ("bit '101'", "101"),
            ("xml '<a/>'", "<a/>"),
            ("jsonpath '$.a'", "$.\"a\""),
            ("tsvector 'a b'", "'a' 'b'"),
            ("macaddr '08:00:2b:01:02:03'", "08:00:2b:01:02:03"),
            ("point '(1,2)'", "(1,2)"),
            ("timetz '01:02:03+04'", "01:02:03+04"),
        ] {
            // The second time, it goes another way.
            for _ in 0..2 {
                assert_eq!(
                    schema.run(&format!("select {sql} as it")),
                    [[text(expected)]],
                    "{sql}"
                );
            }
        }
        assert_eq!(
            schema.run("select null::inet, null::int4"),
            [[Value::Null, Value::Null]]
        );
        let endless = "select timestamptz 'infinity', date '-infinity', time '24:00'";
        assert_eq!(
            schema.run(endless),
            [[text("infinity"), text("-infinity"), text("24:00:00")]]
        );
        assert_eq!(schema.run("select pg_sleep(0)"), [[text("")]]);
        schema.run("create domain small as int4 check (value < 10)");
        schema.run("create domain smaller as small check (value < 5)");
        assert_eq!(schema.run("select 3::smaller"), [[Value::Whole(3)]]);
        let list = Value::Items(vec![Value::Whole(1), Value::Whole(2)]);
        let there = run(&schema.pool, "select (?::smaller[])", vec![list.clone()]);
        assert_eq!(wait(there).unwrap().rows, [[list]]);
    });
}

// [PRG-125]
#[test]
fn times_go_to_the_server_and_back_with_their_microseconds() {
    with_schema("micros", |schema| {
        schema.run("create table notes (at timestamptz, day date, hour time, shown timestamp)");
        schema.run(
            "insert into notes select t, t::date, t::time, t::timestamp from (
               select timestamptz '2026-12-24 09:30:00.123456+00' + n * interval '1 microsecond' t
               from generate_series(0, 999) n union all select '0044-03-15 12:00:00.000001 BC'
             ) all_of",
        );
        for row in schema.run("select * from notes") {
            let update =
                "update notes set at = at where at = ? and day = ? and hour = ? and shown = ?";
            assert_eq!(wait(run(&schema.pool, update, row)).unwrap().count, 1);
        }
    });
}

// [PRG-28]
#[test]
fn numbers_and_text_come_back_as_they_went() {
    with_schema("values", |schema| {
        let back = |kind: &str, value: Value| {
            let ask = format!("select ?::{kind}");
            for _ in 0..2 {
                let found = wait(run(&schema.pool, &ask, vec![value.clone()]))
                    .unwrap()
                    .rows;
                assert_eq!(found, [[value.clone()]], "{kind}");
            }
        };
        for number in [0, 1, -1, i64::MAX, i64::MIN] {
            back("int8", Value::Whole(number));
        }
        for number in [0.1, -1.5e300, 5e-324, f64::INFINITY] {
            back("float8", Value::Float(number));
        }
        for digits in ["0", "-0.5", "1.00", "NaN", "12345678901234567890.123456789"] {
            back("numeric", Value::Exact(digits.to_owned()));
        }
        for words in ["", "a\tb\\N\n\r\"'", "æøå 🦀", "null"] {
            back("text", text(words));
            back(
                "text[]",
                Value::Items(vec![text(words), Value::Null, text(words)]),
            );
        }
        back("bytea", Value::Bytes((0..=255).collect()));
        back(
            "bytea[]",
            Value::Items(vec![Value::Bytes(vec![0, 92, 255])]),
        );
        back("bool", Value::Flag(true));
        back(
            "uuid",
            Value::Id("00010203-0405-0607-0809-0a0b0c0d0e0f".to_owned()),
        );
        back(
            "json",
            Value::Document("{\"a\": 12345678901234567890}".to_owned()),
        );
        back(
            "jsonb",
            Value::Document("{\"a\": 12345678901234567890}".to_owned()),
        );
    });
}
