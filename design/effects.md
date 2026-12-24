# Effects: What Works and What Is Missing

The rules are in `spec/04-effects.md` and `spec/10-programs.md`. This page lists every part and says how far it is. It changes together with the code.

| Status | Meaning |
|---|---|
| **done** | Works on every target that has it (`[PKG-03]`), and has tests |
| **partial** | Works, but something is missing |
| **planned** | Has a rule in `spec/`, but does not work yet |
| **deferred** | Comes later. The last column says what it waits for. The order of work is in `plan.md` |
| **open** | Only an idea. There is no rule, and it needs a decision first |

## 1. Effects in the Language
| Part | Rules | Status | What is missing, or what it waits for |
|---|---|---|---|
| Declaring effects, also with type parameters | `EFF-01`, `EFF-02` | partial | Type parameters of operations that stand for effects, as in `fn run[E](code: fn() -> Unit does E) -> Unit`. A clause could not call `code`: its effects can be handled inside of the `handle`, where the clause does not run, and no rule says which effects a clause may give such a function |
| Calling operations | `EFF-03` | done | |
| Operations that can fail | `EFF-44` | done | |
| Effects in function types, pure functions | `EFF-04` to `EFF-07` | done | |
| "And whatever else": `does Log, E` | `EFF-08` to `EFF-10` | done | |
| Effects that cannot fail: `E: NoFail` | `EFF-45` | done | |
| A name for several effects: `effect App = Db, Log` | `EFF-37` | done | The name has no type parameters |
| Types with effects as parameters: `Job[Net]` | `EFF-38` | done | An effect cannot have effects as a parameter, because no rule allows it (`EFF-02` gives effects only types) |
| `handle` and which handler is used | `EFF-11`, `EFF-16`, `EFF-30`, `EFF-39` | done | |
| `resume` | `EFF-12`, `EFF-14` | done | |
| Stopping code from a handler | `EFF-13` | done | |
| Saving `resume` for later | `EFF-27`, `EFF-28` | deferred | Tasks (`later/tasks.md`) |
| `Fail`, `?`, `attempt` | `EFF-17` to `EFF-19`, `EFF-40`, `EFF-49` | done | |
| `defer` | `EXP-32` to `EXP-36` | done | |

## 2. Programs
| Part | Rules | Status | What is missing, or what it waits for |
|---|---|---|---|
| `asterion run`, starting at `main` | `PRG-01` | done | |
| What `main` returns | `PRG-02`, `PRG-42` | done | |
| Effects of `main` | `PRG-03` | done | |
| Exit codes after a failure or a panic | `PRG-05` | done | |
| Running `defer` after Ctrl-C | `PRG-05` | done | Native programs only |
| Own handlers for system effects, as in tests | `PRG-07` | done | |

## 3. System Effects
The system handles these effects when a program runs. "Yes" means that the effect is meant to exist there.

| Effect | Purpose | Server-side JS | Browser | Machine code | Status | Waits for |
|---|---|---|---|---|---|---|
| `Console` | Standard input and output | yes | output only | yes | done | |
| `Env` | Arguments and environment variables | yes | no | yes | done | |
| `Clock` | Current time | yes | yes | yes | done | |
| `Random` | Secure random numbers | yes | yes | yes | done | |
| `Files` | Files and folders | no | no | yes | done | |
| `Processes` | Other programs | no | no | yes | done | |
| `Net` | Network connections | yes | HTTP and WebSocket only | yes | deferred | `Async`, because an answer takes time (`decisions/0014-handlers-in-javascript.md`) |
| `Postgres` | Connections to a Postgres database | no | no | yes | done | |
| `Sqlite` | A SQLite database in a file | no | no | yes | done | |
| `KafkaClient` | Connections to servers of Kafka | no | no | yes | done | |
| `Async` | Tasks, channels, and timers | yes | yes | yes | partial | Replies and saved `resume` (`later/tasks.md`) |
| `IO` | Calls to foreign code | yes | yes | yes | partial | C (`later/foreign-code.md`); a foreign function with `Async` waits for its promise (`FFI-12`) |

`PRG-06` lists all of them.

## 4. What Each System Effect Can Do
"Source" says where an operation comes from. Without one, it is only an idea.

| Effect | What it can do | Operation | Source | Status | Waits for |
|---|---|---|---|---|---|
| `Console` | Write a line | `print_line(text)` | `PRG-11` | done | |
| | Write without a line end | `print(text)` | `PRG-11` | done | |
| | Read a line | `read_line()` | `PRG-11` | done | |
| | Read bytes, and the whole input | `read_bytes(count)`, and `input`, `read_all` | `PRG-11` | done | |
| | Write any value with `Display`, with no import: the functions of the prelude | `print_line(value)`, `print(value)` | `PRG-11`, `MOD-20` | done | |
| | Whether the input, the output, or the errors lead to a terminal, how wide it is, and whether it has colors | `terminal(part)` | `PRG-11` | done | |
| | Collect what is written, in a test | `collected` of `std/system/console` | `PRG-11` | done | Both outputs |
| | Ask a person, also for a password | `read_secret()`, and `ask`, `ask_secret` | `PRG-11` | done | |
| | Single keys | | | open | |
| | Write to the standard error, write bytes, and in color where a person sees it | `write_error(text)`, `write_bytes(bytes)`, and `print_error`, `output`, `styled` | `PRG-11` | done | |
| `Inspect` | What every task does, as text | `tasks()` | `PRG-55` | done | Machine code only |
| | A profile of the processor time, and one of the objects that live | `processor(time)`, `memory()` | `PRG-56`, `PRG-57` | done | The same |
| | Memory, tasks, threads, files, connections, and the use of databases | `usage()`, and `measure` of `std/observe/inspect` | `PRG-57` | done | The same |
| `Env` | Arguments of the program | `args()` | `PRG-12` | done | |
| | Options and commands as a record, with help | `run`, `parse` of `std/system/args` | `PRG-52` | done | |
| | Read a variable, or fail | `var(name)` | `PRG-12` | done | the `Result` has a variable that may be missing |
| | All variables | `vars()` | `PRG-12` | done | |
| | Current folder | `Files.folder(Current)` | `PRG-53` | done | |
| | Change variables | | | open | Probably never, because other tasks would see the change |
| `Clock` | Current time | `now()` | `PRG-14` | done | |
| | A moment as text of RFC 3339, and adding lengths of time | functions of `Time` in `std/time` | `PRG-14` | done | |
| | Dates, time zones, and patterns for their text | functions of `Date`, `TimeOfDay`, `LocalDateTime`, `Zone`, and `Pattern` in `std/time` | `PRG-58`, `PRG-137`, `PRG-59` | done | |
| | Measure how long something takes | `elapsed()` | `PRG-135` | done | |
| | Time zone of the machine or of the browser | `zone()` | `PRG-135` | done | |
| `Random` | Random bytes | `bytes(count)` | `PRG-15` | done | |
| | Numbers, text, and one of several values | functions of `std/system/random` | `PRG-15` | done | |
| | The same numbers again, from a start value, in a test | `seeded` of `std/system/random` | `PRG-15` | done | |
| `Files` | Open, read, write, and close a file, also at a place, and wait for the disk | `open_file`, `read_part`, `next_line`, `read_part_at`, `write_part`, `write_part_at`, `go_to`, `place_in`, `resize`, `sync_file`, `file_info`, `close_file`, and `open` with the functions of `File` | `PRG-13` | done | |
| | Whole files, and files of any size with `for` | `replace_file`, `keep_file`, `copy_file`, and `read_text`, `read_bytes`, `write`, `write_text`, `write_bytes`, `append_text`, `copy`, `lines`, `parts` of `std/system/files` | `PRG-13`, `EXP-60` | done | |
| | Who may read a new file: everybody, as with other programs, or only its user | the mode `Private(mode)`, and `private: true` | `PRG-13` | done | |
| | What is known about a file, and links | `info`, `link_info`, `create_link`, `create_hard_link`, `read_link`, `real_path`, `set_permissions`, `set_owner`, `change_dates`, and `exists`, `is_same`, `set_dates` | `PRG-110` | done | |
| | Folders | `entries`, `create_folder`, `move`, `remove`, `remove_all`, `copy_tree`, `start_walk`, `next_entry`, `create_temporary_folder`, `folder`, `space`, and `list`, `walk`, `walk_results`, `find`, `copy_folder`, `folder_size`, `inside`, `temporary_folder`, `temporary_file` | `PRG-53` | done | |
| | Locks | `lock_file`, `lock_file_now`, `unlock_file`, and `locked`, `locked_now` | `PRG-111` | done | |
| | Notice changes to files | `start_watch`, `next_changes`, and `watch` | `PRG-112` | done | |
| | Files without a disk, one that fails, and a look at each use | `in_memory`, `checked`, `only_reading` of `std/system/files` | `PRG-13` | done | |
| | A type for paths | | | open | Paths are text, which `std/system/paths` changes (`PRG-113`) |
| `Net` | Connect and listen (TCP), and a server with a task for each connection | `listen`, `accept`, `connect`, `read`, `write`, `close`, `stop`, and `serve`, `connected`, `read_line`, `write_text` of `std/net` | `PRG-17` | done | Native programs only |
| | Encrypted connections (TLS) | | | open | The same |
| | Single messages (UDP) | | | open | The same |
| | Look up the address of a name | | | open | The same |
| | WebSocket in a page | | | deferred | Values over time (`PRG-24`) do what most pages need. Servers and native programs have `std/http/socket` (`PRG-63`) |
| `HttpServer` | Answer requests | `listen`, `next`, `read`, `answer`, `stop`, and `serve` of `std/http` with the routes of `std/http/route` | `PRG-18`, `PRG-61` | done | Native programs only |
| `HttpsClient` | Send requests that present a certificate | `open`, and `with_certificate` of `std/http` | `PRG-16` | done | Answers are read with `Http` |
| `HttpSetup` | Answer requests with settings: how many connections, TLS, and certificates of clients | `listen`, and `settings`, `serve_with` of `std/http` | `PRG-18` | done | Servers are used with `HttpServer` |
| `Http` | Send a request and read the answer, also in parts | `open`, `read`, `close`, and `send`, `get`, `post`, `opened` of `std/http` | `PRG-16` | done | |
| `HttpParts` | Bodies in parts: a server reads uploads and sends answers in parts, also events over time and web sockets, and the client sends a request body in parts | `read`, `answer`, `send`, `write`, `end`, `reply`, `stop`, and `reading`, `each_part`, `response_stream`, `send_stream`, `write`, `write_text` of `std/http` | `PRG-19`, `PRG-62`, `PRG-63` | done | Native programs only. A browser cannot send a request body in parts |
| `Postgres` | Ask a Postgres database, with transactions, rows in parts, many rows at once, migrations, and what others send with `notify` | `open` and the operations of `Database`, `connect` and `in_test` of `std/database/postgres`, which handle `Database`, and `listen` | `PRG-28`, `PRG-215`, `PRG-224` | done | Machine code only |
| `Sqlite` | Ask a SQLite database in a file or in memory, with transactions, rows in parts, many rows at once, and migrations | `open` and the operations of `Database`, and `connect` and `in_memory` of `std/database/sqlite`, which handle `Database` | `PRG-70` | done | Machine code only |
| `KafkaClient` | Send messages, and read them alone or as a member of a group | The operations of `Kafka` with a connection, `open`, and `close`, and `connect` of `std/net/kafka`, which handles `Kafka` | `PRG-31`, `PRG-130` to `PRG-134`, `PRG-225` to `PRG-234` | done | Machine code only |
| `Processes` | Run a program or several with pipes between them, or start it and talk with it; send it a signal; stop it with all it started | `run_to_end`, `start`, `read_part`, `write_part`, `close_input`, `wait_for_end`, `send_signal`, `stop`, and `run`, `output`, `finish`, `started` | `PRG-60`, `PRG-162`, `PRG-163` | done | |
| `Async` | Tasks that belong to a scope | `scope`, `spawn`, `wait`, `check` | `EFF-21`, `EFF-22`, `EFF-31`, `EFF-35`, `EFF-36` | done | |
| | Tasks in parallel, and handlers that tasks share | none | `EFF-32`, `EFF-33` | partial | Checked on every target. The turn of a clause needs a lock in machine code, which does not exist yet; on JavaScript it holds by itself. `async.simulate` tries only one order |
| | Clauses that go on after `resume` around code that runs tasks | none | `EFF-34` (`later/tasks.md`) | open | The owner decides between a bound such as `NoAsync`, a check at the call, and no rule |
| | Wait | `sleep` | `EFF-41` | done | |
| | Time limits | `timeout` | `EFF-46` | done | |
| | One task at a time | `Lock.new`, `run`, `run_now` | `EFF-47` | done | |
| | Running it in a test | `simulate` | `EFF-24` | done | |
| | Channels | `channel`, `send`, `send_now`, `receive`, `close`, `ask` | `EFF-23`, `EFF-56` | done | Nothing waits on several channels at once |
| | Publishers, which hand each value to every subscriber, and drop one that is full | `publisher`, `subscribe`, `publish`, `subscribers` | `EFF-48` | done | |
| | Replies that cannot be forgotten | `reply` | `EFF-42` | deferred | `once` (`later/once.md`). A question can carry a channel for its answer until then, as `examples/account_actor` does |
| | A panic when every task waits forever, with what each one waits for | none | `EFF-43` | done | |
| | Cancel long calculations | `check` | `EFF-36` | deferred | The same |
| `IO` | Mark calls to C and JavaScript | none (`PRG-08`) | `FFI-01` to `FFI-04` | partial | The same as above |
| | Wait for a promise of JavaScript | none | `FFI-12` | done | Not for a function that comes from JavaScript, and not under `async.simulate` |
| | Functions that JavaScript calls, with the handlers around the call that passed them | | `FFI-27` | partial | Not with `Async`, and not with a type parameter for effects in the row of an `extern` declaration |

## 5. Other Effects of the Standard Library
These are ordinary effects. A handler function connects them to a system effect (`PRG-09`).

| Effect | Purpose | Source | Status | Waits for |
|---|---|---|---|---|
| `Fail` | Failures | `EFF-17` | done | |
| `Caller` | What the service knows about the caller of a call of an API: its headers, and refusing it | `PRG-22` | done | |
| `Log` | Messages about what a program does | `examples/shop_backend` | deferred | A decision on levels and fields |

## 6. Open Questions
1. **Which operations that are "open" above are worth having?** An operation is added when a program needs it.
2. **Can a function be limited to a part of an effect** in its type? For files, `files.only_reading` does it when the program runs ([0069](decisions/0069-files.md)).

`Console` is one effect for reading and writing (`PRG-11`). A handler needs a clause for every operation (`EFF-39`), so a test that handles `Console` itself has five clauses. `console.collected` does it for most tests.

`Files` waits for `Async` only when `main` names both effects (`PRG-13`); otherwise it blocks.
