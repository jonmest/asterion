# 0112 — Names After `with`, and `parallel`

**Date:** 2026-12-30

**Status:** Decided. It is in `docs/1-language.md`, `[EFF-47]`, and `[EFF-55]`, and in the names of the library, of the packages, and of the examples. It changes one word of [0074](0074-what-the-library-stands-on.md).

## Context
`main` of a service is a list of lines with `with`. Each one says where an effect of the program comes from:

```ml
with log.to_standard_error
with kafka.connect(config.kafka)?
with postgres.connect(config.database_url.reveal())?
with logs_in_postgres.keep
```

Whoever reads the third line cannot see that everything below it has a `Database`. The name says what the function does at the start, which nobody asks, and not what the code below gets from it. The fourth line does not say anything.

## Choice
**The name after `with` is a thing, and says what the code below gets.**

```ml
with log.to_standard_error
with kafka.client(config.kafka)?
with postgres.database(config.database_url.reveal())?
with logs.in_postgres
```

1. **The effect is in the line.** Either the module has its name, as `log`, `redis`, `storage`, and `files` do, or the function has: `postgres.database` gives a `Database`.
2. **The rest says where it comes from,** with the same word everywhere:

   | Word | What it means | Examples |
   |---|---|---|
   | `client` | A client of servers that the module is named after | `kafka.client`, `redis.client`, `oauth.client`, `dynamodb.client` |
   | `in_..` | Where everything is kept | `storage.in_s3`, `storage.in_folder`, `sessions.in_redis`, `logs.in_postgres` |
   | `in_memory` | The same, and gone at the end of the block | `files.in_memory`, `env.in_memory`, `sqlite.in_memory` |
   | `in_test` | A real server that only a test uses | `postgres.in_test`, `redis.in_test` |
   | `answered` | A function answers in place of the world | `http.answered`, `tcp.answered`, `processes.answered` |
   | `collected` | What was done comes back as a value | `log.collected`, `trace.collected`, `console.collected`, `kafka.collected` |
   | `ignored` | Nothing happens | `log.ignored`, `trace.ignored` |
   | `seeded`, `simulated` | The same in every run | `random.seeded`, `async.simulated` |
   | `logged`, `measured`, `traced` | The effect stays, and somebody watches | `redis.logged`, `storage.measured`, `statements.traced` |

3. **The editor shows the rest.** A name cannot say that `pretend.oauth` handles `Http` as well. At the end of each line with `with`, the language server gives a hint, as `handles Http, OAuth`. It comes from the type of the function, so it is there for functions of a program too, and says nothing for one that handles nothing (`[PKG-24]`).
4. **A function that handles no effect keeps its name.** `async.timeout`, `async.scope`, and `lock.run` do something with the block. `tcp.connect` and `socket.connect` give it a connection, which has a name before `=`: `with connection = tcp.connect(address)?`.

## The names
| Before | Effect | Now |
|---|---|---|
| `postgres.connect` | `Database` | `postgres.database` |
| `sqlite.connect` | `Database` | `sqlite.database` |
| `kafka.connect` | `Kafka` | `kafka.client` |
| `redis.connect` | `Redis` | `redis.client` |
| `oauth.connect` | `OAuth` | `oauth.client` |
| `pretend.in_memory` of `std/web/oauth/pretend` | `OAuth`, `Http` | `pretend.oauth` |
| `aws.connect` | `AwsKeys` | `aws.machine_keys` |
| `storage.connect_s3` | `Storage` | `storage.in_s3` |
| `async.simulate` | `Async`, `Clock` | `async.simulated` |
| `dynamodb.connect` of the package `dynamodb` | `Dynamo` | `dynamodb.client` |

In the examples:

| Example | Before | Effect | Now |
|---|---|---|---|
| `app_registry` | `logs_in_postgres.keep` | `Logs` | `logs.in_postgres` |
| `cart` | `shop.open`, `shop.open_slowly` | `Http` | `shop.http_answered`, `shop.http_answered_slowly` |
| `exchange` | `clearing_room.memory`, `clearing_room.memory_with_failures` | `Clearing` | `clearing_room.in_memory`, `clearing_room.in_memory_with_failures` |
| | `clearing_files.persistent` | `Clearing` | `clearing_files.in_folder` |
| | `journal.memory`, which kept nothing | `EngineJournal` | `journal.ignored` |
| | `journal.file_journal` | `EngineJournal` | `journal.in_folder` |
| | `engine.serving` | `Exchange` | `engine.exchange` |
| `guest_book` | `in_memory` | `Guests` | `guests_in_memory` |
| `notes_api` | `storage.memory_notes`, `storage.file_notes` | `Store` | `storage.in_memory`, `storage.in_folder` |
| | `routes.counting_requests` | `Requests` | `routes.requests` |
| | `routes.publishing` | `Changes` | `routes.changes` |
| | `routes.serving` | `Notes` | `routes.notes` |
| `orders` | `taking.in_memory` | `Book` | `taking.book_in_memory` |
| | `taking.taking_orders` | `Orders` | `taking.orders` |
| `parcels` | `carrier.in_memory` | `Book` | `carrier.book_in_memory` |
| | `carrier.carrying` | `Parcels` | `carrier.parcels` |
| `projects_board` | `store.keeping_sessions` | `SessionStore` | `store.session_store` |
| | `serving` | `Board` | `board` |
| `stock` | `shelf.shelf` | `Stock` | `shelf.stock` |
| `url_shortener` | `in_memory` | `Links` | `links_in_memory` |
| `web_server` | `counting` | `Counter` | `counter` |

## Names that were looked at and stay
- **`sqlite.in_memory` and `postgres.in_test`.** The function does not say `Database`, but `in_memory` and `in_test` mean the same in every module, and SQLite and Postgres are nothing but databases. `sqlite.database_in_memory` would be long for the line that most tests begin with.
- **`aws.keys(credentials)`** gives keys that the program has already, and `aws.machine_keys` those that this machine has. Both say that it is about keys.
- **`time.clock_at`, `http.without_server`, `observed.traces_sent`, `log.to_standard_error`.** The effect is in the line, and none of them is an action.
- **`Stock.at(address)` and what `asterion proto` writes, such as `stock.stock_at(target)`.** They have the name of the effect in front.

## How many at the same time
`at_once: 8` was a parameter of `async.map` and of `Lock.new`, and it did not say which of two things it means. `async.map(items, at_once: 8, ..)` can also be read as eight items in one step. So there are two words now:

- **`parallel` is for what starts work:** it runs so many of them side by side. `async.map(items, parallel: 8, change: f)`, `async.each`, `kafka.consume`, `streams.consume` of Redis, and `write`, `put_file`, and `get_file` of `std/cloud/storage`, which send and get the parts of an object.
- **`at_most` is for what only holds back:** `Lock.new(at_most: 5)` starts nothing. Others run, and it lets five of them through.

The number of connections of `postgres.database(url, connections: 20)`, and `readers` of SQLite, keep their names, because they say what there are so many of.

## What we did not choose
- **A form in the language that says it,** such as `with postgres.connect(url) as Database`. Every line would say again what the type of the function says and the editor shows, and a function that handles three effects would need three names there.
- **The name of the effect in every function,** as in `log.log_to_standard_error`. The module says it already.
- **One word for all of them,** such as `handler`. `with postgres.handler(url)?` says what everybody knows after `with`.
- **One word for a lock and for tasks.** `at_most` everywhere would be right, but does not say that `async.map` runs anything side by side, which is why somebody calls it.
- **`connect` as a second name.** There is one name for each thing. Whoever writes `postgres.connect` is told that it is called `database` here.

## Costs
- **A function cannot have the name of a module that its file imports.** In `carrier.ast` of `parcels`, the import of the module `parcels` has another name for that reason, and `cart` has `http_answered`, because its file needs `http`. A file that imports only types from a module still gets the name of that module.
- A name that is a thing does not say that something can fail or takes time. The `?` at the end of the line does.
