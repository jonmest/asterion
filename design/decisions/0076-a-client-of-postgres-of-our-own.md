# 0076 - A Client of Postgres of Our Own

**Date:** 2026-12-23

## Context
The client stood on `tokio-postgres` (decision 0034). Against real servers and with bad networks it did this:
- Through a PgBouncer without prepared statements, two programs that asked for their own name got the answers of each other, without a failure: up to 324 of 800. `tokio-postgres` calls its statements `s0`, `s1`, and so on in every program, and both share a connection of the server.
- Through a PgBouncer with prepared statements, one `alter table` broke every `select *` on that table until the pooler was started again.
- An `insert` whose answer was lost was told as `TimedOut`, and was kept.
- After a failover, the pool wrote to the old server for ever.
- `sslmode=verify-full`, `sslrootcert`, `channel_binding=require`, and what Neon and Supabase put into addresses could not be read, and the message did not say what was wrong.

## Choice
- **`postgres-protocol` instead of `tokio-postgres`.** It writes and reads the messages and does SCRAM, and `tokio-postgres` stands on it, so it was in the lock file already. Everything between a message and an answer is ours: the login, statements, rows in parts, `copy`, stopping, and notifications.
- **It is no new package.** `postgres-protocol` `=0.6.13`, `fallible-iterator` `=0.2.0` (its iterators are of this package), and `socket2` `=0.6.7` (`tokio` stands on it) were in `runtime/Cargo.lock` before, and are named in a manifest of ours now. `bytes` and `ring` were in one already. `tokio-postgres`, `postgres-types`, `async-trait`, `phf`, `parking_lot`, `percent-encoding`, `whoami`, and what only they needed are gone.
- **No statement has a name on the server.** So no program can get the answer of another one, a changed table is no failure, and it is the same with and without a pooler. The server plans each statement anew, which costs 0.03 ms for a row by its key and 0.5 ms for five joined tables. In return a plan never goes bad: with a name, one statement went from 0.8 to 120 ms after six other values.
- **One piece of work owns the connection**, and there is no task beside it that reads. A connection whose work was dropped has an owner that tells the server to stop and closes it.
- **The kind of a failure says whether something was kept.** The client knows for each statement how far it came, and waits a second for the word of the server before it says `TimedOut`.
- **Values are sent in the text form of Postgres without a type**, and answers come in its binary form, as before. A type whose binary form the client does not know comes as text.
- **Checking certificates** is that of `rustls`. Around it, 80 lines say who signed one that is not known, take the certificate that the address itself names, as a server makes for itself, and leave the check out for `sslmode=no-verify`.
- **A reader of 60 lines for certificates** finds the kind of signature, for binding the login to the connection, and the name of the signer, for the message. A package for it would be larger than the rest of the login.
- **`sslmode=no-verify` writes a line to the standard error**, because `connect` has no `Log`, and nobody would see otherwise that anybody can answer. (Decision 0110: it has one now, and writes a warning there.)

## What building showed
- **`discard all` cannot go through a pooler.** It takes away settings that the pooler has made and believes to be there: `search_path` was gone for whoever came next. So the client asks the server for the number of its process before it cleans, and closes a connection behind a pooler instead.
- **An open transaction holds back more than a lock.** In the extended protocol, the server keeps what a statement without a name has seen until the next one, so `create index concurrently` waited for ever for the transaction that only had the lock for migrations. The client closes it after each statement in a transaction. This also lets the server throw old rows away while a transaction waits for something else.
- **Who waits for the lock of migrations must not do so in a statement**, for the same reason: `create index concurrently` waits for all transactions from before it. So a program asks for the lock, ends its transaction, and asks again.
- **A pool that finds one dead connection doubts all that were used before it**, and not only after ten seconds. Five forgotten connections cost 5 seconds instead of 15.

## What it costs
- About 5,700 lines of Rust without tests and comments, instead of 1,100: 1,400 for one connection, 900 for the login, 800 for the pool, 600 for addresses, 600 for values, and 700 for notifications, migrations, and failures.
- `asterion-start` is 126,848 bytes larger.
- One row by its key takes 0.13 to 0.16 ms instead of 0.10 to 0.11.

## What we did not choose
- **`tokio-postgres` without names**, with its `query_typed`. It asks for an enum with a named statement, which fails through a pooler. It loses the last words of the server, and it cannot look at the types and go on in the same round of messages.
- **Names made of the text**, as `pgx` does. They end the mixing up, but not the plan that goes bad, nor the `alter table` behind PgBouncer.
- **A package for the pool.** None knows what a statement left behind.

## Reconsider if
- A service needs named statements for its speed. They can be added without a change that programs see.
- `postgres-protocol` is not maintained any more. We use the writing of 14 messages, the reading of 20, and SCRAM.
