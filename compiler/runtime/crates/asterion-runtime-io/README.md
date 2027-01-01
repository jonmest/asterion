# `asterion-runtime-io`

The effects of the system for the runtime library of the native target (decisions 0029 and 0030):
files, the network, other programs, the reactor that they wait on, and the effects that need no reactor. It uses
`asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-panics`,
`asterion-runtime-tasks`, `argon2`, `libc`, `ring`, `tokio`, and `zeroize`, and with the feature `tls`
`asterion-runtime-mlkem`, `rustls`, `rustls-native-certs`, and `tokio-rustls`.

## What is in it

- **`reactor.rs`.** The threads of Tokio that do input and output, and the one way in which code of
  the runtime library waits for them: `wait` for a future, `wait_unpin` for one that stays in place
  and can be asked on the stack before it is put aside, and `wait_blocking` for work that blocks.
  `wait` asks the future first, and makes nothing if it is done. Otherwise a task of `main` is put aside
  through the park interface of `asterion-runtime-tasks`, so other tasks run; outside of tasks, the thread waits for
  the work itself.
- **`race.rs`.** A future that ends with the first of two, `Stopper`, which ends the work of a
  connection that is closed or a listener that is stopped, and `Cancel`, which cancels the task that
  answers a request or a call when its other side leaves.
- **`results.rs`.** The `Result` values that operations of system effects give back.
- **`addresses.rs`.** Addresses of the network as text, `host:port`, as the JavaScript target reads
  and writes them.
- **`handles.rs`.** What a program opens: files, connections, databases, and so on. The record of the program has a
  number, and an object `Held` that has what is open itself, so there is no table that all threads share. A type says
  with `HasHandle` which `Held` is its own. `find` gives what is open, `close` takes it out, and `take_back` does so when
  the last reference to the `Held` went.
- **`files.rs` and `files/`.** The file system (PRG-13, PRG-53, PRG-110 to PRG-113, decision 0069):
  open files with their positions, buffers, and locks (`opened/`), which read what the system has in memory on the
  thread of the task and wait for a disk on another one, files that take the place of others
  (`replacing.rs`), moving and copying (`moving.rs`, `copying.rs`), what is known about a path
  (`facts.rs`), links, the folders of a user (`places.rs`), paths as text (`names.rs`), and what went
  wrong (`problems.rs`). In `tree/`, a folder is open and what is in it is found from there
  (`folder.rs`), which walks (`walking.rs`) and copies use. A watch compares what is there with its
  last look (`snapshot.rs`) when the system says that something changed (`inotify.rs`).
- **`net.rs` and `net/`.** Network connections and listeners (PRG-17), and what went wrong. One
  lookup of a name is shared by all who wait for it, and addresses without repetitions keep the
  order of the system.
- **`servers.rs` and `servers/`.** What servers of all protocols have in common: the places for their
  connections (`places.rs`, `seats.rs`), their end (`ending.rs`), and what the system hears of both
  (`told.rs`). `notices/` keeps what servers and Kafka have to say (PRG-299): a thread of the runtime
  library or a task says something without waiting, and one task of the program takes it for the log.
  At most 1,000 notices with 4 MB wait, and the same thing is said once a minute at most.
- **`tls.rs` and `tls/`.** The settings of TLS for every connection that a program opens, which the clients of
  HTTP and Postgres use too: the certificate of a server is always checked (decision 0051).
- **`processes.rs` and `processes/`.** Other programs (PRG-60, decision 0047): starting one
  (`start.rs`), its life on a thread of its own and its end (`child.rs`), and its input and outputs
  (`pipes.rs`). `end_processes` stops all of them before the program ends.
  `provider` is the cryptography of every TLS connection, also of servers. `tls/mixed.rs` adds the
  key exchange X25519MLKEM768 to it, with X25519 of `ring` and ML-KEM of `asterion-runtime-mlkem`
  (decision 0067).
- **`machine.rs` and `machine/`.** The effects that need no reactor: the clocks and the zone of
  the machine (`clock.rs`, whose `start` runs before the program does), arguments and environment
  variables (`env.rs`), standard input (`input.rs`), what tasks write (`output.rs`), secure random bytes (`random.rs`), and
  reads into memory that was not zeroed (`filling.rs`), which for a small read go straight into the
  byte array of the program.
- **`machine/crypto.rs` and `machine/crypto/`.** Cryptography (PRG-30, PRG-36 to PRG-41), with the
  functions of `ring` and `argon2`: digests, hiding bytes, signatures, agreeing on a secret, and
  keys of passwords. Copies of secrets are overwritten (`secrets.rs`).

## What callers rely on

- Asterion values never cross into a future: the caller turns its arguments into Rust values
  before, and the result into Asterion values after, on its own thread.
- Whoever makes settings of TLS takes `tls::builder` for a client and `tls::provider` for a server,
  and never the cryptography of `ring` alone.
- `Notices::say` never waits, and nothing here writes to the standard error. What was said before
  `end` reaches whoever calls `next`.
- An open file, a listener, and a connection have numbers that no other one gets while the program
  holds a reference to them, so that one that was closed is always noticed.
- `asterion-runtime-http` uses `reactor`, `race`, `results`, and `addresses` for its servers and
  its client.

## `unsafe`

Calls of the system that Rust does not have: those on an open folder (`files/tree/folder.rs`), watching
(`files/tree/inotify.rs`, `files/tree/watching.rs`), the room on a disk (`files/places.rs`), the
flags of an open file (`files/opened/opening.rs`), and copying files (`files/copying.rs`). Reading standard input (`machine/input.rs`), `getrandom` (`machine/random.rs`), and the calls of the
system that start, signal, and wait for other programs (`processes/start.rs`, `processes/child.rs`).

## Tests

From `compiler/runtime`: `cargo test -p asterion-runtime-io --target x86_64-unknown-linux-musl`.
The programs that use files and the network are tested from `compiler/` with
`cargo nextest run -p asterion-cli conformance::io`.
