# 0087 - One Module for Databases

**Date:** 2026-12-23

## Context
Asking a database was spread over `std/database`, `std/database/types`, `std/postgres`, and `std/sqlite` (decisions 0034 and 0052). Programs that people would write with them went wrong in ways that nobody saw:
- `where id in (${ids})` found nothing in SQLite and said nothing, because an array is one value there.
- An `i32` could not read `count(*)`, nor an `i64` what `sum(quantity)` gives in Postgres.
- All rows of an answer were in memory, so an export of a large table ended the program, and there was no other way.
- A batch of 10,000 rows was a statement with 50,000 values, or 10,000 statements.
- The migrations of a program were in one transaction, so `create index concurrently` could not be one of them, an older version could not be started again, and an `alter table` that waited made everybody else wait behind it.
- Nothing said which statement was slow, or that all connections were in use by whom.
- Two transactions at the same time could not be tested, because a database in memory has one connection.

## Choice
- **One module** has everything that is the same for all databases, and is read as one page. `std/database/postgres` and `std/database/sqlite` only connect, and `std/database/driver` is for those who answer a database themselves. Settings are parameters with default values.
- **`Database.query` reads what the type at its left side asks for:** a record by names, a tuple by place, or one value. So there are five functions instead of nine: the ones for one column and one value are gone. An opaque type or an enum of the program says `deriving (FromRow)` to be read alone, because two implementations that could both apply to it are not possible (`[TYP-22]`).
- **An array cannot stand in a query.** `Query.list(ids)` is for `in (..)` and works in both databases, `Query.array(ids)` is one value for `= any(..)`. A list without items is `null`, which finds nothing. After `not in`, it would find nothing as well, and that is a failure: everything was meant.
- **A `Query` is a tree** of the texts and the values in the program, and the runtime library writes it once, when it is sent. So a query of 100,000 pieces takes as long as its text, and one that a loop puts around itself does not run out of stack.
- **A whole number is read from every type of number that holds it,** and never rounded. The alternative was a cast in the query, and people wrote `i64` everywhere instead.
- **What no type of the program can hold is a text,** also `infinity` in a column of times. `Unread` stays for one case: somebody changed the type of a column while a statement ran.
- **`interval` is a `Duration`, if it has no months.** It comes as text in one form, whatever the server is set to, so `String` reads all of them.
- **The failure says what became of the change**, in SQLite as well: no free connection was `TimedOut` there and is `NotConnected` now, and another program in the way is `Conflict`. `NotConnected` and `Conflict` are the two after which `async.retry` tries again. What it does stands in a module that a program gets only with `std/async`.
- **A stream of SQLite keeps its thread.** A statement of SQLite cannot leave the connection that it was made on, so the thread that began it stays with the connection while the stream is open, and does the other work of the transaction between two parts.
- **`Database.migrate` is work of the runtime library** and not of the module, because it needs a second connection, limits that programs cannot set, and in Postgres a transaction around statements that are not in it. Both databases have the same rules for what may have changed (`asterion-runtime-database/src/migrations.rs`).
- **`postgres.in_test` copies a template.** Making a database and applying 7 migrations takes about 0.5 s, and a test with a copy of it about 0.2 s on a busy machine. Taking a transaction back at the end of a test is faster, but such a test cannot have two transactions at the same time, and the program under test has some of its own.
- **`in_test` gives `Async` and `Clock` of the system.** In a simulation, two transactions that want one row stand still for ever, because the clock only goes on when all tasks sleep. So there is a function of the compiler that gives a test these effects, which only the library can call.
- **`logged`, `measured`, and `traced`** are handlers of `Database` around another one, in `std/database/observed`, as those of HTTP are in a module of their own. In `std/database`, they made `asterion check` of every program with a database read `std/log`, `std/metrics`, and `std/trace` as well, which took 0.4 s more. They need nothing of the runtime library but the time that each answer waited for a connection. That time is apart, because a slow statement and a pool that is too small need different repairs. Their clauses use no variable that changes and no closure from outside: a handler with one of them deals with one operation after the other (`[EFF-33]`), so five statements of 0.3 s that ran at the same time took 1.5 s. What they remember of open transactions is behind an effect of its own. No simulation shows this, because its tasks never run at the same time, so a test with a server does.

## What it costs
- `asterion check` of a small program with a database takes 0.79 s instead of 0.75 s, and with `std/database/observed` 1.16 s.
- One statement takes as long as before, in both databases. A row of a large answer takes 1.8 us instead of 5.6 us, and one of `insert_all` 7 us in Postgres and 3 us in SQLite, where statements with 200 rows each took 54 us and 44 us.
- `asterion-start` is 0.25 MB larger, of 11.2 MB.

## What we did not choose
- **`Query` with the type of its rows**, `Query[Order]`. The type would stand where the query is made instead of where it is read, and pieces have none.
- **A `copy` of its own**, in and out. `insert_all` and `query_stream` are as fast, and work in SQLite.
- **`transaction(tries: 5)`.** `async.retry` around the transaction says the same for all stores.
- **Checking SQL against the tables** while a program is built. The build would need a server. `in_test` runs the SQL, and finds more.

## Reconsider if
- A trait can apply to all types that have another one, except those that say something else. Then `FromRow` would not have to be derived for an opaque type.
