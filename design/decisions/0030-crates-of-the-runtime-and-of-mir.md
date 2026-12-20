# 0030 — Crates of the Runtime Library and of MIR

**Date:** 2026-12-20

**Status:** Accepted, 2026-12-20. All its steps are done.

## Context
`0029-the-native-spine.md` made the runtime library one crate, `asterion-runtime` in `compiler/runtime/`, a Cargo workspace of its own, and put MIR, its lowering, the counts, and the check of MIR into one crate, `asterion-mir`. Both grew fast, and both now break the rules of `design/engineering.md`:

- **The runtime library** has 7,417 lines on `main` and about 11,500 once the three open branches are merged (`n-io` adds files, sockets, HTTP on hyper, and the reactor; `n-unwind` changes panics; `native-spine` gives tasks locks of their own). Its folder `src/` has 23 files on `main` and 26 after the merges, against a limit of 12 (`[WS-14]`). `src/tasks.rs` is the main file of a folder and holds about 330 lines of code. After the merges `src/exports.rs` has 621 lines, against a limit of 500. Its parts call each other in circles: objects call the panic of `failure.rs`, which calls `caught.rs`, which calls the tasks, which call the objects. `cargo xtask check` never saw any of it, because it reads only `compiler/crates/`, and `cargo metadata` of the compiler does not include the runtime's own workspace.
- **`asterion-mir`** has 12,600 lines that do three jobs: lowering Core (9,100 lines in `lower/`), adding counts with the ways out of a caught panic (930 lines), and the check of MIR (1,350 lines), on top of the types of MIR and its printing (1,150 lines). Seven files sit just under 500 lines (496, 491, 489, 478, 470, 439, 438), and `native-spine` brings `lower/effects/texts.rs` to 436. `n-io` adds `lower/effects/system.rs`, which makes 13 files in `lower/effects/`; that branch already fails `[WS-14]` and must be fixed when it is merged.

The owner asked: "the runtime and some of the compiler crates seem like they diverge from our standards? The runtime in particular feels very monolithic and far from the small crate rule?"

Everything below was measured on one tree: `main` (`9ff8085`) with `n-unwind` (`3a9b6dd`), `n-io` (`b9e8fd7`), and `native-spine` (`0cc13bc`) merged in that order, plus the file `tasks/cells.rs` that `native-spine` has not committed yet. That merge has conflicts in `runtime/src/fibers.rs`, `runtime/src/tasks/cancel.rs`, `runtime/src/tasks/scheduler.rs`, `asterion-mir/src/lower/statics.rs`, `asterion-cli/tests/it/files/conformance.rs`, and `compiler/ratchet.toml`. Line numbers and function names are those of that tree; the branch `for-loops` holds the same commits of `n-unwind` again on top of `main`, with the same files in the runtime library and in MIR.

## Choice
1. The runtime library becomes a Cargo workspace of eight crates in layers. `compiler/layers.toml` lists them, and `cargo xtask check` checks them like the compiler's crates.
2. `asterion-mir` becomes four crates: the types and printing of MIR, the lowering, the counts, and the check.
3. Neither change alters what a program does or how fast it runs. The build profile of the runtime library stays as it is, and the size of `asterion-start` and a set of programs that measure speed prove it after each step.

The sections below say how, file by file.

## 1. The runtime library as crates in layers

### Where things live
`compiler/runtime/Cargo.toml` stays the manifest of the package `asterion-runtime`, which builds `asterion-start`, and becomes the root of a workspace with `members = ["crates/*"]`. The other seven crates live in `compiler/runtime/crates/<name>/`. The paths that `just runtime`, `just install`, and `docs/2-compiler.md` use stay the same, and so does `compiler/runtime/README.md`. The root manifest keeps, written once for every crate: `[workspace.lints]` (the `unsafe` checks and the permission to print and end the process of `0029`), `[profile.release]` and `[profile.dev]`, and `compiler/runtime/clippy.toml`. It gains `[workspace.package]` (version, edition, `rust-version`) and `[workspace.dependencies]` with the fixed versions of `libc`, `corosensei`, `tokio`, `hyper`, and `http-body-util`, so that each crate names a library without its version, as the compiler does (`[WS-01]`). Every member has `[lints] workspace = true`.

### The crates
The rank is the layer: a crate uses only crates of a lower rank. `asterion-abi` (rank 0) is the crate of the compiler that both sides agree on; every runtime crate may use it.

| Rank | Crate | Purpose |
|---|---|---|
| 1 | `asterion-runtime-objects` | Memory of objects: reading and writing words at addresses, making objects, their counts, and freeing them |
| 2 | `asterion-runtime-values` | What objects hold: text, numbers, arrays, lists, records, and the objects of handlers |
| 2 | `asterion-runtime-fibers` | Stacks of their own: fibers, their memory, and the guard area that turns a full stack into a panic |
| 3 | `asterion-runtime-panics` | Panics and failures: how they end the program, `catch_panic`, and standard output, which a panic must flush |
| 4 | `asterion-runtime-tasks` | Tasks: schedulers, scopes, channels, publishers, locks, turns, waking, and the one way in which work outside the program waits for a task (`park`) |
| 5 | `asterion-runtime-io` | System effects without HTTP: the reactor, files, connections, addresses, the clock, the environment, standard input, and random bytes |
| 6 | `asterion-runtime-http` | HTTP on hyper: servers, the client, bodies in parts, and the request that a task of a web server answers |
| 7 | `asterion-runtime` | The program `asterion-start`: the `extern "C"` functions that `asterion-abi` lists, their table, the loader of the image, the start, and the test runner |

The guess of the question had "exports" and "the start program" as two crates. They stay one: the table that the loader copies is built by a macro from the names of the exports (`table.rs`), nothing else uses the exports, and the loader and the test runner are 320 lines. The guess had "objects and counts" and "values" apart, and they stay apart: values need only objects, and the hot functions of counting have no reason to sit with 2,500 lines of text and numbers.

### Files of each crate
"Origin" says which state brings the file. Paths are those of `compiler/runtime/src/` before, and of `src/` inside the new crate after.

**`asterion-runtime-objects`** (about 450 lines). May use: `asterion-abi`, `libc`.

| Before | After | Origin |
|---|---|---|
| `memory.rs` | `memory.rs` | main |
| `objects.rs` without its two tests | `objects.rs` | main |
| `Pair` from `table.rs` | `pair.rs` | main |
| new | `upward.rs` (see "Cycles and their cuts") | this record |

Public surface: `memory::{pointer, address, read, write, atomic_count, atomic_word, bytes, copy, fill}`; `objects::{allocate, new_array, release, retain, retain_shared, share, make_static, field, field_count, field_offset, count, alive}`; `Pair`; `upward::{Upward, install, panic, panic_from_signal, native_freed}`. Its `unsafe`: every turn of an address into a pointer (`memory.rs`, 7 uses of `unsafe`), `malloc` and `free` (`objects.rs`, 3), and the two calls of `upward.rs` that write to standard error and end the process when nothing is installed.

**`asterion-runtime-values`** (about 2,500 lines). May use: `asterion-abi`, `asterion-runtime-objects`.

| Before | After | Origin |
|---|---|---|
| `text.rs`, `text/{base, case, chars, make, numbers, pad, split, trim}.rs` | same | main, changed by n-unwind |
| `numbers.rs`, `numbers/{conversions, floats, reading, text, words}.rs` | same | main |
| `arrays.rs`, `lists.rs`, `values.rs` | same | main |
| `find_handler` and `PARENT` from `exports.rs` | `handlers.rs`, as `handlers::find` | main |
| `web/bytes.rs` | `bytes.rs` | n-io |
| the two tests of `objects.rs` | the tests of `values.rs` | main |

Public surface: what `text.rs` and `numbers.rs` pass on today; `arrays::{new, element, length, concat, push, slice, take, with, reverse, sort_by, ...}`; `lists::to_array`; `values::{fields, object_array}`; `handlers::find`; `bytes::{array, to_vec}`. Its `unsafe`: one block in `arrays.rs`, which turns the comparing closure of `sort_by` into a function.

**`asterion-runtime-fibers`** (about 800 lines). May use: `asterion-abi`, `asterion-runtime-objects`, `corosensei`, `libc`.

| Before | After | Origin |
|---|---|---|
| `fibers.rs` without `call` | `fibers.rs` | main, changed by n-unwind and n-io |
| `fibers::call` and the types `Call0` to `Call8` | `calls.rs` | main |
| `fiber_stack.rs` | `fiber_stack.rs` | n-io |
| `stack.rs` | `stack.rs` | main |

Public surface: `fibers::{new, start, task, step, wait, drive, put_aside, results_of, free, depth, truncate, current, inherits_catch, is_running, Step, Caught, Results}`; `calls::call`; `fiber_stack::FiberStack`; `stack::{enter_fiber, guard_this_thread, guard_fibers_of_this_thread}`. Its `unsafe`: switching stacks with `corosensei` and calling compiled code (`fibers.rs`, 22 uses of `unsafe`), `mmap` and `mprotect` of stacks (`fiber_stack.rs`, 7), and the signal handler of a full stack (`stack.rs`, 14). `fibers.rs` is 456 lines on the merged tree; moving `call` out leaves about 410.

**`asterion-runtime-panics`** (about 490 lines). May use: `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`, `corosensei`, `libc`.

| Before | After | Origin |
|---|---|---|
| `failure.rs` | `failure.rs`, plus `install`, `run_tests`, `in_tests` | main, changed by n-unwind |
| `caught.rs` | `caught.rs` | main, changed by n-unwind |
| `console.rs` | `console.rs` | main |

Public surface: `failure::{panic, panic_from_signal, raise, raised, raise_at, failed, end, checks_objects, objects_left, report_to, write_all, install, run_tests, in_tests, PANICKED, FAILED, OBJECTS_LEFT}`; `caught::{catch, Ended, active, exists, thrown_away}`; `console::{print, flush, Ending}`. Its `unsafe`: leaving a fiber that panicked and throwing it away (`caught.rs`, 8), and writing to a file descriptor and `_exit` in a signal handler (`failure.rs`, 2).

**`asterion-runtime-tasks`** (about 3,100 lines). May use: `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`, `asterion-runtime-panics`, `tokio`. It has no `unsafe` code and says so with `#![forbid(unsafe_code)]` in `lib.rs`.

`tasks.rs` holds code although it is the main file of `tasks/`, so its code moves into three files by meaning, and three files that are at the limit are cut by meaning too. `lib.rs` then only lists.

| Before | After | Origin |
|---|---|---|
| `tasks.rs`: `Id`, `World`, `Numbered`, `After`, `impl World`, `WORLD`, `with` | `world.rs`: the table under its lock | main, changed by all three |
| `tasks.rs`: `Running`, `Clock`, `Target`, `RUNNING`, `enter`, `leave`, `innermost`, `current`, `current_of`, `lineage`, `in_task`, `target_of`, `closure_target`, `answer`, `cancelled`, `suspend` | `running.rs`: the task that runs on this thread | main |
| `tasks.rs`: `Native`, `native`, `id_of`, `freed`, `shape`, `stop_results`, `option`, `results`; and a new `install` that hands `freed` down (see the cuts) | `natives.rs`: the objects of the runtime library that tasks own | main |
| `tasks/exports.rs` | `exports.rs` | main |
| `tasks/cells.rs` | `cells.rs` | native-spine (not committed yet) |
| `tasks/scheduler.rs`: `Scheduler`, `Finish`, `Place`, `run`, `wait_for_threads`, `run_here`, `check_end`, `root_ended`, `end`, `ready`, `line_up` | `scheduler.rs` (main file) and `scheduler/run.rs` | main; 462 lines merged, 504 in the working copy of `native-spine` |
| `tasks/scheduler.rs`: `tokio`, `spawn`, `queue`, `Next`, the queue of the thread, `hand_on`, `take_next`, `after`, `run_on_thread`, `HANDED_ON`, `stopped`, `step`, `start`, `running` | `scheduler/threads.rs`: the threads of Tokio | native-spine |
| `tasks/scheduler.rs`: `TimerKey`, `Timer`, `set_timer`, `remove_timer`, `now`, `advance`, `fire` | `scheduler/timers.rs` | main |
| `tasks/scopes.rs`: `Scope`, `Timeout`, `Phase`, `Opening`, `open`, `finish_scope` | `scopes.rs` (main file) and `scopes/scope.rs` | main; 494 lines merged |
| `tasks/scopes.rs`: `Task`, `NewTask`, `Code`, `Closure`, `State`, `Reason`, `Cancel`, `Outcome`, `spawn`, `ended`, `finish`, `keep`, `let_go`, `wake_waiter` | `scopes/task.rs` | main |
| `tasks/cancel.rs` | `scopes/cancel.rs` | main |
| `tasks/channels.rs`: `Channel`, `Inner`, `Sender`, `Phase`, `Done`, `Then`, `impl Channel`, `retain`, `make`, `close`, `drop_channel`, `let_go` | `shared.rs` (main file) and `shared/channels.rs` | main; 448 lines in the working copy of `native-spine` |
| `tasks/channels.rs`: `Publisher`, `publisher`, `subscribe`, `publish`, `subscribers`, `drop_publisher`, `let_go_publisher` | `shared/publishers.rs` | main |
| `tasks/locks.rs`, `tasks/turns.rs` | `shared/locks.rs`, `shared/turns.rs` | main |
| `tasks/waking.rs`, `tasks/lines.rs` | `waiting.rs` (main file), `waiting/waking.rs`, `waiting/lines.rs` | main |
| `tasks/outside.rs` | `waiting/outside.rs` | n-io |

`native-spine` is still changing these files; the cuts are named by function so that they apply to whatever it commits. Public surface: the 23 `extern "C"` functions `ast_async_*`, `ast_defer_enter`, `ast_defer_leave`, `ast_turn_*`; `defers_now`, `restore_defers`, `lineage`, `in_task`, `install`; `park`, `Parked`, `Outcome`, `Deliver`, `Abort` (the park interface for work outside the program); `tokio` (the runtime of Tokio that the reactor shares).

**`asterion-runtime-io`** (about 1,500 lines). May use: `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `libc`, `tokio`.

| Before | After | Origin |
|---|---|---|
| `system.rs` without `mod http` | `lib.rs` | n-io |
| `system/{addresses, race, reactor, results}.rs` | same | n-io |
| `system/files.rs`, `system/files/{open, paths, problems}.rs` | `files.rs`, `files/...` | n-io |
| `system/net.rs`, `system/net/{connections, listeners, problems}.rs` | `net.rs`, `net/...` | n-io |
| `clock.rs`, `env.rs`, `input.rs`, `random.rs` | `machine.rs` (main file) and `machine/{clock, env, input, random}.rs`: the effects that need no reactor | main |

Public surface: `reactor::{wait, wait_blocking, Waited}`, `race::{Stopper, ...}`, `results`, `addresses`, the functions of files and connections that `system.rs` passes on today, `machine::{clock::now, env::{args, var}, input::{read_line, read_all}, random::bytes}`. Its `unsafe`: reading standard input (`input.rs`, 1 use of `unsafe`) and `getrandom` (`random.rs`, 1).

**`asterion-runtime-http`** (about 1,600 lines). May use: `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-io`, `http-body-util`, `hyper`, `tokio`.

| Before | After | Origin |
|---|---|---|
| `system/http.rs` | `lib.rs` | n-io |
| `system/http/{client, io, outgoing, problems, shapes, streams, writers}.rs` | same names in `src/` | n-io |
| `system/http/{servers, arrived, answers}.rs`, `web/requests.rs` | `server.rs` (main file) and `server/{servers, arrived, answers, requests}.rs` | n-io |
| `web/kept.rs` | `kept.rs` | n-io |

Public surface: `listen`, `next`, `stop`, `answer`, `answer_parts`, `Bodies`, `send`, `open`, `read`, `close`, `end_body`, `write`, `end`, `reply`, `stop_writer`; `server::requests::{call_handler, asked, answering}`; `kept::{keep, kept}`. Its `unsafe`: the two uses in `io.rs` that let Tokio fill the buffers of hyper.

**`asterion-runtime`** (about 1,000 lines, the binary `asterion-start`). May use: every crate above, `asterion-abi`, `libc`.

| Before | After | Origin |
|---|---|---|
| `main.rs` | `main.rs` | main |
| `exports.rs` (621 lines) | `exports.rs` (main file: `mod` lines and `pub(crate) use` of every export, also those of tasks) and `exports/{objects, fibers, panics, text, numbers, arrays, system, http}.rs` | main, grown by n-io |
| `table.rs` without `Pair` | `table.rs` | main |
| `load.rs`, `start.rs`, `tests.rs` | same | main |

`exports/objects.rs` holds `ast_alloc`, `ast_release`, `ast_retain_shared`, `ast_share`, `ast_make_static`, `ast_handler`, `ast_row_handlers`, `ast_callee_handlers`; `exports/fibers.rs` the `ast_fiber_*` functions and `ast_catch_panic`; `exports/panics.rs` `ast_panic`, `ast_overflow`, `ast_division_by_zero`, `ast_no_element`; `exports/text.rs` the `ast_text_*`, `ast_char_*`, `ast_quote*`, and `ast_is_*_number` functions; `exports/numbers.rs` `ast_integer_text`, the `ast_float_*` functions, `ast_fits`, `ast_read_integer`, `ast_read_float`, `ast_try_convert`, `ast_shift_too_wide`; `exports/arrays.rs` the `ast_array_*` functions; `exports/system.rs` `ast_print*`, `ast_read_*`, `ast_env_*`, `ast_clock_now`, `ast_random_bytes`, `ast_files_*`, `ast_net_*`; `exports/http.rs` the `ast_http_*` functions. Its `unsafe`: mapping the image and calling its entry (`load.rs`, 4 uses of `unsafe`), and `fork` and the pipes of the test runner (`tests.rs`, 5).

### Third-party crates
`asterion-runtime-objects` uses only `libc` (for `malloc` and `free`: `free` needs no size, which the allocator of `std` would need), and `asterion-runtime-values` uses nothing. `corosensei` sits in fibers and panics, Tokio from tasks up, and hyper and `http-body-util` only in `asterion-runtime-http`.

### The graph
```text
asterion-runtime (asterion-start)                         libc
  │ uses every crate below
asterion-runtime-http ─────────────────────────────────── hyper, http-body-util, tokio
  │ io, tasks, panics, fibers, values, objects
asterion-runtime-io ───────────────────────────────────── tokio, libc
  │ tasks, panics, values, objects
asterion-runtime-tasks ────────────────────────────────── tokio
  │ panics, fibers, values, objects
asterion-runtime-panics ───────────────────────────────── corosensei, libc
  │ fibers, values, objects
  ├──────────────────────────────┐
asterion-runtime-values    asterion-runtime-fibers ────── corosensei, libc
  │ objects                      │ objects
  └──────────────┬───────────────┘
asterion-runtime-objects ──────────────────────────────── libc
  │
asterion-abi
```

### Proof that it has no cycle
The table lists, for each crate, the modules that its files import from outside the crate on the merged tree (`grep -rn 'crate::' compiler/runtime/src`, test modules included), after the cuts below. Every name in the last column belongs to a crate of a lower rank, so the graph has no cycle; `cargo` refuses a cycle between crates anyway, and `cargo xtask check` refuses an edge that `layers.toml` does not list.

| Crate (rank) | Imports from other crates | Their ranks |
|---|---|---|
| objects (1) | nothing | |
| values (2) | `memory`, `objects` | 1 |
| fibers (2) | `memory`, `objects`, `Pair`, `upward` | 1 |
| panics (3) | `memory`, `objects`, `Pair`, `text`, `fibers`, `fiber_stack`, `stack` | 1, 2 |
| tasks (4) | `memory`, `objects`, `Pair`, `values`, `text`, `handlers`, `fibers`, `stack`, `failure`, `caught` | 1, 2, 3 |
| io (5) | `memory`, `objects`, `Pair`, `values`, `text`, `bytes`, `failure`, `tasks::{park, Parked, in_task, tokio}` | 1, 2, 3, 4 |
| http (6) | `memory`, `objects`, `Pair`, `values`, `text`, `arrays`, `bytes`, `calls`, `failure`, `tasks::lineage`, `addresses`, `race`, `reactor`, `results` | 1 to 5 |
| runtime (7) | all of the above | 1 to 6 |

### Cycles and their cuts
These are every import on the merged tree that goes against the ranks. Each is cut in the first step of the work, inside the one crate, before anything moves.

1. **Objects call the panic, and the panic uses objects.** `objects::allocate` and `objects::check` (`objects.rs`) call `failure::panic`; `failure::failed` and `failure::objects_left` call `objects::release` and `objects::alive`. **Fibers call the panic as well:** `fibers.rs` calls `failure::panic` in 9 places (in `start`, `task`, `step`, `resume`, `drive`, `put_aside`, `free`, and `call`), and `stack::on_fault` calls `failure::panic_from_signal`; `caught.rs` uses `fibers` and `stack`. *Cut:* an upward call. `asterion-runtime-objects` gets `upward.rs`:
   ```rust
   pub struct Upward { pub panic: fn(&str) -> !, pub panic_from_signal: fn(&'static [u8]) -> !, pub native_freed: fn(u64) }
   pub fn install(upward: Upward)        // once, before anything else runs
   pub fn panic(message: &str) -> !
   pub fn panic_from_signal(message: &'static [u8]) -> !
   pub fn native_freed(object: u64)
   ```
   The functions are kept in a `OnceLock<Upward>`; reading it is one atomic load, which a signal handler may do. If nothing is installed, as in a test of a lower crate, `panic` writes the message to standard error with `libc::write` and ends with `libc::_exit(101)`, and `native_freed` does nothing. `objects.rs`, `fibers.rs`, and `stack.rs` call `upward::panic` and `upward::panic_from_signal` instead of `failure::...`. `start::run` and the start of each test in `tests.rs` call `upward::install(Upward { panic: failure::panic, panic_from_signal: failure::panic_from_signal, native_freed: tasks::freed })` first. What a program does is unchanged: the same function runs at every panic, only through a pointer. A panic is the slow path, so the pointer costs nothing measurable.
2. **Objects tell the tasks that a native object was freed.** `objects::release` calls `tasks::freed` for an object of `Kind::Native`; the tasks use objects everywhere. *Cut:* the same upward call, `upward::native_freed`, which the start installs with `tasks::freed` (above). `natives.rs` of the tasks crate keeps `freed`.
3. **The catch of a panic asks the tasks about deferred code.** `caught::catch` calls `tasks::defers_now` before it starts the fiber and `tasks::restore_defers` on both of its ways out of a panic; `tasks/scheduler.rs`, `tasks/scopes.rs`, and `tasks/waking.rs` call `caught::active` and `caught::exists`. *Cut:* `caught::catch` gives back `pub enum Ended { Panicked(Pair), Other(Pair) }` and no longer knows tasks. `ast_catch_panic` (in `exports/fibers.rs`) does what `catch` did: `let defers = tasks::defers_now();` before the call, and `tasks::restore_defers(defers)` when the result is `Ended::Panicked`. Between the end of the fiber and that call only the text of the message is made, which runs no code of a task, so the order of events is the same.
4. **The tasks find handlers through the exports.** `tasks::target_of` (`tasks.rs`) calls `exports::find_handler`; the exports pass on the functions of the tasks. *Cut:* `find_handler` and its constant `PARENT` move to `handlers.rs` of the values crate, as `handlers::find`; it only reads fields and compares text. `ast_handler` and `target_of` call `handlers::find`. This also removes the one imported function that `[STD-24]` refuses in the runtime library today (`use crate::exports::find_handler` in `tasks.rs`).
5. **The request of a web server asks the test runner whether tests run.** `web/requests.rs` calls `tests::running`, and the test runner is part of the start program, the top crate. *Cut:* the flag `RUNNING` and `running` move into `failure.rs`, as `failure::run_tests()`, which `tests::run` calls where it now sets the flag, and `failure::in_tests()`. It sits beside `failure::report_to`, which the test runner already uses to change where failures go.
6. **Every file uses the `Pair` of the table.** `Pair` (a value and a stop signal, the two registers of a result) is declared in `table.rs`, which is built from the exports, which use everything. *Cut:* `Pair` moves to `pair.rs` of the objects crate, unchanged.
7. **Two tests of objects make text.** The tests `a_shared_object_and_what_it_holds_count_atomically` and `marking_stops_at_objects_that_are_shared_already` in `objects.rs` call `text::new` and `values::fields`. *Cut:* they move into the tests of `values.rs`, and `objects::count` becomes public for them.

`table.rs` uses the exports and the loader uses the table: these stay together in the top crate. `failure.rs` and `caught.rs` use each other: they stay together in the crate of panics.

## 2. Speed and size

**What could get slower.** Compiled code calls the runtime library through the table of function addresses that the loader fills, so it never inlines a function of the runtime library, with or without crates; that does not change. Inside the runtime library, the exports call into other parts (`ast_release` calls `objects::release`, which calls `memory::read`; text calls `objects::allocate`). Across crates, Rust inlines a function that is not generic only if it is marked `#[inline]` or if LTO joins the crates. The release profile of the runtime library already has `lto = "fat"` and `codegen-units = 1`: all crates of `asterion-start` are optimised as one, which is what one crate gets today.

**What must be set.** Nothing new. The profiles stay in the root `compiler/runtime/Cargo.toml`, which is the root of the workspace, because Cargo reads profiles only there (a profile in a member is ignored with a warning):
```toml
[profile.release]
panic = "abort"
codegen-units = 1
lto = "fat"
strip = true
```
No `#[inline]` is added: under fat LTO it changes nothing, and without LTO (the `cargo test` builds) speed does not count. `#[inline(never)]` on the functions that read values of the thread (`innermost` and its neighbours, which must not be inlined across a wait) stays where it is; LTO respects it.

**How to prove it.** Before the first step that moves runtime code, and after each step that moves hot code (objects, values, tasks, exports):
1. *Size.* `just runtime`, then `stat -c %s compiler/target/release/asterion-start`. Keep the first one as `review/split-start-before`. Today it is 930,912 bytes on `for-loops`, 922,720 on `native-spine`, and 1,914,016 on `n-io` (hyper is most of the difference). After the merges and after every step the number must stay within 1 %. A larger change means that code stopped being inlined or was copied; find out why before going on.
2. *Speed.* `review/spine-scratch/bench/ab.sh <asterion> <start-before> <start-after> 7 "light heavy"` runs each program with both start programs in turns, the best of 7, with 1 to 16 threads: messages between tasks (`light`) and arithmetic in tasks (`heavy`). It builds the programs in its own folder, so copy the others next to it once: `review/n-loops-scratch/{for,while,arr_for,list_for,arr_while,list_while}` (loops over arrays and lists: allocation, counts, elements) and `review/unwind/bench/{fib,sum,loop}` (calls, arithmetic, and the checks after calls). Every program must stay within 3 % of `start-before`, or within the spread of three runs of the same start program, whichever is larger.
3. *Build time.* `cargo build --release --target x86_64-unknown-linux-musl` in `compiler/runtime` from nothing, before and after; it is noted, not limited. LTO dominates it in both cases.

## 3. `asterion-mir` as four crates

### The crates
| Crate | Purpose | May use |
|---|---|---|
| `asterion-mir` | The types of MIR, its printed form, and the facts about it that both the counts and the check need | `asterion-abi` |
| `asterion-mir-lower` | Lowering Core to MIR | `asterion-abi`, `asterion-core`, `asterion-span`, `asterion-mir` |
| `asterion-mir-counts` | Adding reference counts, the ways out of a panic inside `catch_panic`, and the mistakes for tests (`make_slip`) | `asterion-abi`, `asterion-mir`; for tests only `asterion-mir-verify` |
| `asterion-mir-verify` | The check of MIR | `asterion-mir` |

`asterion-mir` keeps its name, because `asterion-codegen-native` uses only its types. The panics pass of `n-unwind` is not a crate of its own: it is 220 lines, it runs only as the first part of `add_counts`, and its one query that the check needs (`catches`) moves into `asterion-mir`.

### Files of each crate
**`asterion-mir`** (about 1,250 lines):

| Before | After |
|---|---|
| `tree.rs` lines 1–227: the numbers (`LocalId` and the others), `Program`, `Test`, `Static`, `StaticField`, `Convention`, `Function`, `Local`, `Class`, `Block`, `Statement` | `tree.rs` |
| `tree.rs` lines 228–438: `Value`, `TypeBit`, `Operator`, `BitOperator`, `FloatOperator`, `Comparison`, `Compared` | `values.rs` |
| `print.rs` without `inner_blocks` and `statements_in`; `calculations.rs` | same |
| `print::inner_blocks`, `print::statements_in` | `blocks.rs`: the blocks inside a statement, which printing, the panics pass, and `make_slip` walk |
| `ends.rs` | `ends.rs`, plus `catches` and `calls_catch` from `panics.rs` |
| `counts::taken_over`, `counts::gives_signal`, `counts::is_borrowed` (`counts.rs` lines 399–489) | `ownership.rs`: what each value does with references, which both the counts and the check follow |
| `tests/it/print.rs` | stays |

**`asterion-mir-lower`** (about 9,200 lines): `lower.rs` becomes `lib.rs`, `problem.rs` moves along (only lowering makes a `Problem`), and the files of `lower/` move to `src/`. `crate::lower::` becomes `crate::`, and `crate::tree::` becomes `asterion_mir::`. The folder `src/` would hold 14 files, and the files that sit at the limit are cut by meaning:

| Before (`lower/`) | After (`src/`) |
|---|---|
| `program.rs`, `context.rs`, `statics.rs`, `types.rs`, `problem.rs` | same |
| `expressions.rs`, `arrays.rs`, `function.rs` | `code.rs` (main file) and `code/` |
| `calls.rs`: `call`, `call_member`, `apply`, `result_type`, `hidden_arguments`, `type_argument`, `type_text`, `handlers_or_zero`, `handlers_with`, `check_stop_of` | `code/calls.rs` (about 200 lines) |
| `calls.rs`: `function_value`, `global`, `closure`, `closure_body`, `read_scope`, `free_variables`, `ClosureCode`, `collect_variables` | `code/closures.rs` (about 225) |
| `calls.rs`: `children`, `handled` | `code/children.rs`: the expressions directly inside an expression (about 70) |
| `built_in.rs`, `built_in/{functions, numbers, panics, tasks, web}.rs` | same |
| `effects/show.rs`: `Shown`, `Code`, `show`, `show_value`, `text_in`, `show_bool`, `separate`, `too_large` | `built_in/show.rs` (about 230): showing a value for the message of a failed test is not about effects |
| `effects/show.rs`: `show_named`, `show_array`, `show_list`, `show_link`, `show_variants`, `show_fields`, `typed_fields` | `built_in/show_nested.rs`: values that hold other values (about 210) |
| `control.rs`, `control/{counting, loops, matches, walking}.rs` | same |
| `evidence.rs`, `evidence/{chosen, found, members, parameters}.rs` | same |
| `evidence/objects.rs` lines 1–124: `Builder`, its two impls, `Code`, `Code::new`, `Code::define` | `evidence/builder.rs`: code in a function or outside of one |
| `evidence/objects.rs` lines 125–281: `Given`, `make`, `chosen_texts`, `chosen_bits`, `is_known`, `Arguments`, `Made`, `Entry` | `evidence/objects.rs` |
| `evidence/objects.rs` lines 282–372: `member`, `required_field`, `resolve`, `required_of` | `evidence/required.rs`: the evidence of required traits |
| `evidence/objects.rs` lines 373–496: `static_evidence`, `static_chosen`, `static_bits`, `member_closure`, `many` | `evidence/statics.rs`: evidence that is known before the program runs |
| `effects.rs`, `effects/{deferred, exits, failures, handlers, system}.rs` | same |
| `effects/{clauses, cells, turns}.rs` | `effects/handle.rs` (main file) and `effects/handle/` |
| `effects/later.rs`: `Resumed`, `Captured`, `handle_later`, `resume_later`, `free_of_code`, `code_function`, `read_captured`, `later_handler`, `stub` | `effects/handle/later.rs` (about 330) |
| `effects/later.rs`: `LeaveTarget`, `Left`, `leaving_tokens`, `leaving_token`, `leave_handle`, `leave_through`, `leave_to`, `leaves` | `effects/handle/leaving.rs`: leaving a `handle` with a stop signal (about 140) |
| `effects/keys.rs` | `effects/keys.rs` (main file) and `effects/keys/type_text.rs` |
| `effects/rows.rs` | `effects/keys/rows.rs` |
| `effects/texts.rs`: `Operation`, `Texts`, `new`, `add`, `add_clauses`, `add_clause`, `of_operation`, `passes_to_operation`, `is_chosen`, `evidence_needs`, `of`, `needs`, `passes_on`, `mentions` | `effects/keys/texts.rs` |
| `effects/texts.rs`: `add_rows`, `rows_of`, `needs_row`, `passes_row_on`, `has_row_variable`, `in_arguments`, `has_row`, `rows`, `has_associated` (from `native-spine`) | `effects/keys/row_texts.rs`: the texts of row variables |

That gives 11 files in `src/`, 7 in `effects/`, 5 in `effects/handle/`, 4 in `effects/keys/`, 6 in `code/`, 8 in `evidence/`, and 7 in `built_in/`. The largest file left is `effects/clauses.rs` with 429 lines.

**`asterion-mir-counts`** (about 830 lines): `counts.rs` (about 400 once `ownership.rs` is out), `panics.rs` without `catches`, `slip.rs`, and `lib.rs` (`pub use counts::add_counts; pub use slip::{Slip, make_slip};`). Its tests are those of `asterion-mir/tests/it/` that count and check: `counts.rs`, `stops.rs`, `panics.rs`, `verify.rs`, and the helpers `mir.rs`. They prove that counted MIR passes the check, so they use both crates; the check gets them as a dependency for tests only, so that the check never shares code with what it checks beyond `asterion-mir`.

**`asterion-mir-verify`** (about 1,350 lines): `verify.rs` becomes `lib.rs`; `verify/{check, mistake, state, structure}.rs` move along; `verify/walk.rs` (478 lines) is cut into `walk.rs` (`check`, `Frame`, `Walker`, `block`, `end_way`, `statement`, `define`, `labeled`, `stopped`, `branches`, `loop_statement`, `leave`, `meet`, `report`) and `owners.rs` (`new_value`, `give`, `use_local`, `hand_over`, `dup`, `drop_local`, `may_count`, `use_types`, `end`, `slot`, `left_after`, `is_counted`, `fewer`, `position`: what each local holds).

### The graph and its cycles
```text
asterion-cli ──► asterion-mir-lower, asterion-mir-counts, asterion-mir-verify, asterion-codegen-native
asterion-mir-lower ──► asterion-mir, asterion-core, asterion-span, asterion-abi
asterion-mir-counts ──► asterion-mir, asterion-abi     (tests: asterion-mir-verify)
asterion-mir-verify ──► asterion-mir
asterion-codegen-native ──► asterion-mir, asterion-abi
asterion-mir ──► asterion-abi
```
Cycles between the planned crates today, and their cuts:
1. `counts.rs` calls `panics::catches` and `panics::add_exits`, and `panics.rs` calls `counts::gives_signal`. *Cut:* both files go into `asterion-mir-counts`; `gives_signal` goes to `ownership.rs` and `catches` to `ends.rs`, both in `asterion-mir`.
2. The check uses the counts: `verify/structure.rs` calls `counts::gives_signal`; `verify/walk.rs` calls `counts::taken_over`, `counts::gives_signal`, and `counts::is_borrowed`; `verify/check.rs` calls `panics::catches`. *Cut:* the same moves; the check then uses only `asterion-mir`. The README of `asterion-mir` already asks that the counts and the check follow one rule; with `ownership.rs` the rule is one file that both import.
3. `slip.rs` and `panics.rs` call `print::inner_blocks`. *Cut:* `blocks.rs` in `asterion-mir`.
4. `print.rs` and `calculations.rs` use each other: they stay in one crate.

Lowering uses only `tree.rs` and `problem.rs`, so it has no cycle with the others.

### Entries for `compiler/layers.toml`
```toml
[crates.asterion-mir]
internal = ["asterion-abi"]
external = []

[crates.asterion-mir-lower]
internal = ["asterion-abi", "asterion-core", "asterion-mir", "asterion-span"]
external = []

[crates.asterion-mir-counts]
internal = ["asterion-abi", "asterion-mir"]
external = []
test-only = ["asterion-mir-verify"]

[crates.asterion-mir-verify]
internal = ["asterion-mir"]
external = []
```
`asterion-cli` adds `asterion-mir-counts`, `asterion-mir-lower`, and `asterion-mir-verify` to its `internal`. The key `test-only` is new: an internal crate that only the tests of a crate may use (section 4).

### `asterion-codegen-native` and `asterion-abi`
`asterion-codegen-native` needs no change in its code: it uses only the types of `asterion-mir`, which stay there. Its README says that features are refused "by `asterion-mir::lower`", which becomes `asterion-mir-lower`.

`asterion-abi` needs no change in its code either. Its README and the module comment of `functions.rs` name `compiler/runtime/src/exports.rs`, which becomes `compiler/runtime/src/exports/`. `functions.rs` has 472 lines and grows by one or two for each new function of the runtime library; it crosses 500 within about ten more functions. When it does, the macros `count!` and `declare!` and the enum that they make (lines 367–472) move to `functions/table.rs`, which leaves the list alone in its file with room for about 60 functions. That is not part of this work.

## 4. The checks cover the runtime library

### What `cargo xtask check` must learn
All of it is in `compiler/crates/xtask/src/`:

1. **`files.rs`, `Repository::rust_files`** reads `compiler/runtime` as well as `compiler/crates` (the walk already skips `target`). From then on the runtime library meets, with no change to their code: the folder limit and the rule that a main file only lists (`layout.rs`, `[WS-14]`), the import of functions (`layout.rs`, `[STD-24]`), the length of files (`sizes.rs`, `[STD-21]`), the reasons of `#[expect]` and their count in `ratchet.toml` (`exceptions.rs`, `[GRD-18]`), and the rules that tests name (`coverage.rs`). The length of functions and the number of parameters are checked already, by Clippy with `compiler/runtime/clippy.toml`.
2. **`layers.rs`** checks both workspaces. `metadata` takes the folder of the workspace, and `check` runs for `compiler` and for `compiler/runtime` with the one `compiler/layers.toml`. The check that each crate has `[lints] workspace = true` reads the manifest at the `manifest_path` that `cargo metadata` gives, instead of building the path `compiler/crates/{name}/Cargo.toml`. `asterion-abi` shows up in both workspaces and is checked once.
3. **`layers.rs`, the key `test-only`**: `Layers::parse` reads it for each crate, and `Layers::allows` accepts an edge of tests (`UsedBy::OnlyTests`) to a crate in it. A test in `mod tests` of `layers.rs` shows that the key allows a dependency of tests and not one of the code.
4. **`layers.rs`, READMEs (`[WS-15]`)**: for every own package of both workspaces, a `README.md` next to its manifest, or the problem "`<folder>: add a README.md (WS-15)`". Today no crate lacks one, so this check is new but finds nothing.
5. **`ratchet.rs`**: `third_party` stays the count of the compiler's workspace, and a new number, "third-party packages of the runtime library", counts the other one: 25 on the merged tree (`libc`, `corosensei`, Tokio, hyper, and what they bring).

### What the runtime library breaks today
Measured with the same rules as `layout.rs` and `sizes.rs`.

| Rule | On `main` | After the three merges | Fixed by |
|---|---|---|---|
| `[WS-14]` a folder with more than 12 files | 1: `src/` with 23 | 1: `src/` with 26; and `asterion-mir/src/lower/effects/` with 13, which the check already sees | the crates; for MIR, the move of `show.rs` when `n-io` is merged |
| `[WS-14]` a main file with code | 1: `src/tasks.rs` from line 50 | 1: `src/tasks.rs` from line 55 | `world.rs`, `running.rs`, `natives.rs` |
| `[STD-21]` more than 500 lines | 0 (largest: `tasks/scopes.rs`, 488) | 1: `src/exports.rs`, 621; `tasks/scheduler.rs` has 504 in the working copy of `native-spine` | `exports/`; `scheduler/` |
| `[STD-24]` an imported function | 1: `tasks.rs` imports `find_handler` | 1: the same | cut 4 |
| `[WS-13]` crates not in `layers.toml` | 1: `asterion-runtime` | 1 | the entries of section 1 |
| `[WS-15]` a crate without a README | 0 | 0 | |
| `[GRD-18]` `#[expect]` without a reason | 0 | 0 | |
| `ratchet.toml` numbers that go up | | "suppressed clippy::as_conversions" 1 to 4, "suppressed clippy::cast_possible_truncation" 0 to 3, "suppressed clippy::cast_sign_loss" 0 to 1, from `truncated_signed` and `truncated_unsigned` in `numbers/conversions.rs` and `nearest_single` in `numbers/words.rs`; and the new count of third-party packages, 25 | see below |

So 4 breaks on `main` and 5 after the merges, plus 4 numbers of the ratchet. The breaks are fixed by the work below, not exempted. The three `#[expect]` turn a floating-point number into a whole number or into an `f32`, for which Rust has no conversion without `as` but `to_int_unchecked`, which is `unsafe`: they stay, and the numbers go up in `ratchet.toml`. A person approves that change separately (`[WFL-10]`); this record is its reason.

### The exceptions of the runtime library, written once
`unsafe` code with its three extra lints, printing, and ending the process are allowed in the runtime library only, in `[workspace.lints]` of `compiler/runtime/Cargo.toml`, which every member inherits. No crate repeats or widens them. `ast-grep` scans `compiler/runtime/` already, and its rule `no-direct-io` ignores `runtime/**`, which covers the new folders too.

### Other commands
In `justfile`, the runtime's `cargo clippy` and `cargo test` get `--workspace`, because in a workspace whose root is a package they act on the root package only, and `cargo fmt` (both the check and the formatting) gets `--all`, so that every member is formatted. `just runtime` and `just install` stay as they are: building the root package builds everything it uses. It is a good moment to run `cargo deny --manifest-path runtime/Cargo.toml check bans licenses sources --config deny.toml` in `just lint`, which `0029` says passes but nothing runs; that is a separate commit.

## 5. READMEs
Every new crate gets a `README.md` in the commit that makes it (the check of section 4 refuses it otherwise), with the four parts of `[WS-15]`: what it is for, how its main parts fit together, what callers rely on, and how to run its tests (`cargo test -p <crate> --target x86_64-unknown-linux-musl` from `compiler/runtime`, or `cargo nextest run -p <crate>` from `compiler`).

| README | Must contain, in one line |
|---|---|
| `asterion-runtime-objects` | The layout of an object from `asterion-abi`, the rule of counts (plain, shared, static), `ASTERION_CHECK_OBJECTS`, and the upward calls with what happens when none is installed |
| `asterion-runtime-values` | That text is UTF-8 in one object, that functions which could make text that is too long give back `TOO_LONG` instead of panicking, and that `handlers::find` is the one search of handlers |
| `asterion-runtime-fibers` | Fibers, their stacks and guard areas, which thread notes which fiber, and that `calls::call` is the only way into compiled code |
| `asterion-runtime-panics` | How a panic ends the program or leaves a fiber inside `catch_panic`, what `Ended` means, and that caught panics leak (from `0029`) |
| `asterion-runtime-tasks` | The table under one lock, the lock order of `cells.rs`, simulations against the threads of `main`, marking values shared, and the park interface |
| `asterion-runtime-io` | That Asterion values never cross into a future, how a task waits on the reactor, and the problems that files and connections give back |
| `asterion-runtime-http` | HTTP/1.1 on hyper, not encrypted yet, bodies whole and in parts, and how a request finds the task that answers it |
| `compiler/runtime/README.md` (changed) | The graph of section 1 with one line per crate, how a program starts, where to change what, and the commands; the rest moves to the READMEs of the crates |
| `asterion-mir` (changed) | Only the types, printing, `blocks.rs`, `ends.rs`, and `ownership.rs`, and the steps from Core to machine code, each with the crate that does it |
| `asterion-mir-lower` | Where lowering starts (`program.rs`), the hidden parameters of functions, and `Problem::NotYet` against `Problem::Broken` |
| `asterion-mir-counts` | The rule of counts (moved from the module comment of `counts.rs` only in summary), the ways out of a caught panic, `make_slip`, and that the tests of the counts and of the check live here |
| `asterion-mir-verify` | `Stage`, what each stage proves, that `Mistake` is data, and that its tests are in `asterion-mir-counts` |

## 6. The order of work
**First, before any of this:** `n-unwind`, `n-io`, and `native-spine` are merged into `main`, and nothing else changes `compiler/runtime/` or `asterion-mir` until the last step. `native-spine` commits its working copy of the tasks (`tasks/cells.rs` and the locks of channels) first. The merge of `n-io` must move `lower/effects/show.rs` to `lower/built_in/show.rs`, so that `lower/effects/` has 12 files again and `just check` passes; the same move is part of B2 below, which then has less to do.

Each step is one commit that passes `just check`. "Real change" counts the lines that are not only moved or renamed in `use` lines.

| Step | What | Size | Depends on |
|---|---|---|---|
| A1 | `xtask`: both workspaces in `layers.rs`, the manifest path from `cargo metadata`, the key `test-only`, the README check, and the count of third-party packages of the runtime library in `ratchet.rs`; `asterion-runtime` in `layers.toml` with `internal = ["asterion-abi"]` and its five libraries; the new number in `ratchet.toml` (shown for approval) | 200 | the merges |
| B1 | In `asterion-mir`, still one crate: `ownership.rs`, `blocks.rs`, `catches` into `ends.rs`, `tree.rs` cut into `tree.rs` and `values.rs`, `verify/walk.rs` cut into `walk.rs` and `owners.rs` | 150 real, 500 moved | the merges |
| B2 | In `asterion-mir/src/lower/`: the folders `code/`, `effects/handle/`, `effects/keys/`, and the cuts of `calls.rs`, `evidence/objects.rs`, `effects/later.rs`, `effects/show.rs`, `effects/texts.rs`. If it is larger than 400 lines of real change, two commits: `effects/` first, then `code/` and `evidence/` | 300 real, 3,000 moved | the merges |
| B3 | The crate `asterion-mir-counts` (`counts.rs`, `panics.rs`, `slip.rs`) with its README; the tests `counts.rs`, `stops.rs`, `panics.rs`, `verify.rs`, `mir.rs` move with it and still call `asterion_mir::verify`; `asterion-cli` calls `asterion_mir_counts::{add_counts, make_slip, Slip}` | 150 | B1 |
| B4 | The crate `asterion-mir-verify` with its README; the tests of B3 use it as a dependency for tests; `asterion-cli` calls `asterion_mir_verify::{verify, Stage}` | 120 | A1, B3 |
| B5 | The crate `asterion-mir-lower` with its README; `tests/it/loops.rs` moves with it; `asterion-mir` loses `asterion-core` and `asterion-span`; the README of `asterion-mir` and the line in the README of `asterion-codegen-native` | 200 | B2, B4 |
| C1 | In the one runtime crate: the seven cuts of section 1 (`upward.rs`, `Ended`, `handlers.rs`, `failure::run_tests`, `pair.rs`, the two tests, and `web/bytes.rs` to `bytes.rs`), and `fibers::call` to `calls.rs` | 250 | the merges |
| C2 | The workspace: the root manifest with `[workspace]`, `[workspace.package]`, `[workspace.dependencies]`; the crate `asterion-runtime-objects` with its README and its entry in `layers.toml`; `--workspace` and `--all` in `justfile`; `use asterion_runtime_objects::{memory, objects, Pair, upward}` everywhere | 200 real | A1, C1 |
| C3 | `asterion-runtime-values` | 150 real | C2 |
| C4 | `asterion-runtime-fibers` | 100 real | C2, after C3 |
| C5 | `asterion-runtime-panics` | 100 real | C4 |
| C6a | Inside the root crate: `tasks.rs` cut into `world.rs`, `running.rs`, `natives.rs`; the folders `scheduler/`, `scopes/`, `shared/`, `waiting/`; the cuts of `scheduler.rs`, `scopes.rs`, `channels.rs` | 250 real, 3,000 moved | C5 |
| C6b | `asterion-runtime-tasks` with `#![forbid(unsafe_code)]` | 150 real | C6a |
| C7 | `asterion-runtime-io`, with `machine/` | 150 real | C6b |
| C8 | `asterion-runtime-http`, with `server/` | 150 real | C7 |
| C9 | `exports.rs` cut into `exports/` | 100 real, 620 moved | C8 |
| C10 | `Repository::rust_files` reads `compiler/runtime`; the three ratchet numbers of the `#[expect]` (shown for approval); the texts of `[WS-13]` and `[WS-15]` in `design/engineering.md`; `compiler/runtime/README.md` rewritten | 100 | C9, and B5 for the READMEs |
| D | `docs/2-compiler.md` (the crates of the native target), the table of crates in `0029`, and "Accepted" in this record | 50 | C10, B5 |

**Who can work at the same time.** A1 comes first. Then two workers: one does B1 to B5 (only `compiler/crates/asterion-mir*`, `asterion-cli/src/build/native.rs`, `asterion-cli/Cargo.toml`, `compiler/Cargo.toml`, and `compiler/Cargo.lock`), the other C1 to C9 (only `compiler/runtime/`). B1 and B2 touch different files (B1 the files outside `lower/`, B2 only `lower/`), so a third worker can do B2 while the first does B1. Both chains add sections to `compiler/layers.toml`, which merge without trouble because they are different sections. The C steps must follow each other: each one rewrites the `use` lines of files that the next one moves. C10 and D come last.

**What to run after each step,** besides `just check`, which runs the unit tests of both workspaces, `cargo xtask check`, and the native conformance programs:
- B1 to B5: `cargo nextest run -p asterion-mir -p asterion-mir-lower -p asterion-mir-counts -p asterion-mir-verify -p asterion-codegen-native` (from B3 on, the crates that exist), and `just random-native 1 100`. `ASTERION_DEBUG_MIR=1 asterion build --target native` on one program from `review/n-loops-scratch` prints the same MIR before and after.
- C1: `just native-memory` (valgrind on every file of `tests/native.txt`), `just random-native 1 200`, and alone the programs that catch panics, run out of stack, and share handlers between tasks: `tests/conformance/modules/MOD_30_*.ast`, `expressions/EXP_48_*.ast`, `effects/EFF_32_*.ast`, `effects/EFF_33_*.ast`, `effects/EFF_35_*.ast`, `effects/EFF_36_*.ast`, each with `asterion test --target native`, which marks freed objects (`ASTERION_CHECK_OBJECTS=2`).
- C2, C3, C6b, C9: the size and speed of section 2. In C2, once, also a function of 61 lines in a member crate, to see that `compiler/runtime/clippy.toml` applies to the members, and a wrongly formatted line, to see that `cargo fmt --all --check` finds it; neither is committed.
- C4, C5, C6b: `just native-memory` and the programs of C1.
- C7, C8: `cargo nextest run -p asterion-cli -E 'test(/files::system::/)'` (files, connections, HTTP) and the native web tests in `asterion-cli/tests/it/files/system/web_server/`.
- C10: `cargo xtask check` finds nothing, and `cargo xtask exceptions` lists the three `#[expect]` of the runtime library.

### Tests that move or change
In the compiler:

| Test file | Tests | Moves to | Changes |
|---|---|---|---|
| `asterion-mir/tests/it/counts.rs` | 9 | `asterion-mir-counts/tests/it/` | none in the file; `mir.rs` changes |
| `asterion-mir/tests/it/stops.rs` | 7 | same | `asterion_mir::add_counts`, `verify`, `Stage` from the new crates |
| `asterion-mir/tests/it/panics.rs` | 4 | same | the same |
| `asterion-mir/tests/it/verify.rs` | 10 | same | `Slip`, `make_slip`, `add_counts`, `verify`, `Stage` from the new crates |
| `asterion-mir/tests/it/mir.rs` | helpers | same | `add_counts`, `verify`, `Stage`, `Mistake` from the new crates |
| `asterion-mir/tests/it/loops.rs` | 4 | `asterion-mir-lower/tests/it/` | `asterion_mir::lower` becomes `asterion_mir_lower::lower` |
| `asterion-mir/tests/it/print.rs` | 1 | stays | none |
| `asterion-mir/tests/it/main.rs` | | stays, and a copy for each new crate | lists only what is left |
| the `layers.rs` tests of `xtask` | 3 | stay | one more for `test-only` |

In the runtime library, the 63 tests inside files move with their files. Those that import from another crate after the move change their `use` lines from `crate::...` to the crate that now holds the module:

| File | Tests | Crate | Imports that change |
|---|---|---|---|
| `objects.rs` | 2 | moved into the tests of `values.rs` | `text`, `values` become local; `count`, `release`, `retain`, `share` from `asterion_runtime_objects::objects` |
| `arrays.rs`, `lists.rs`, `values.rs` | 2, 1, 2 (+2) | values | `memory`, `objects` |
| `text/{base, case, chars, make, numbers, pad, split, trim}.rs` | 3, 2, 3, 1, 3, 3, 4, 2 | values | `memory`, `objects` |
| `numbers/conversions.rs`, `numbers/reading.rs` | 1, 2 | values | `objects` |
| `numbers/text.rs`, `numbers/floats.rs` | 5, 1 | values | none |
| `web/bytes.rs` | 1 | values | `objects` |
| `fiber_stack.rs`, `stack.rs` | 2, 2 | fibers | none |
| `caught.rs` | 4 | panics | `memory`, `objects`, `text`, `Pair`; they call `failure::panic` directly and need no upward call installed |
| `env.rs`, `input.rs`, `random.rs` | 2, 2, 1 | io | `memory`, `objects`, `text`, `values` |
| `clock.rs`, `system/{addresses, reactor}.rs`, `system/files/problems.rs`, `system/net/problems.rs` | 1, 1, 1, 1, 1 | io | none |
| `system/files/open.rs` | 1 | io | `crate::system::files` becomes `crate::files` |
| `system/http/client.rs` | 1 | http | `crate::system::http` becomes `crate` |
| `system/http/shapes.rs`, `web/requests.rs`, `web/kept.rs` | 1, 1, 1 | http | `objects`, `values`, and `web::bytes` from the values crate |
| `system/http/{problems, writers}.rs` | 1, 1 | http | none |

No test changes what it checks.

## 7. What stays ugly, and where splitting is the wrong tool
- **Fibers, panics, and tasks are one mechanism in three crates.** A caught panic has to put back how much deferred code a task runs; a scheduler has to know whether a catch is active; a fiber has to panic in a way that a catch can leave. The crates make each of these one visible call instead of a circle, but they do not make the parts independent. The cut of `Ended` moves one line of `caught::catch` into the export, where a reader of `caught.rs` will not see it; its doc comment must say so.
- **Upward calls are state set at the start.** A test of a lower crate that panics without installing them ends the test process with the message instead of being caught. A crate can no longer be read without knowing that `upward.rs` points to a higher one. The other ways (passing the functions down as an argument of every call, or a Rust function declared in the low crate with `extern "Rust"` and defined in the high one) cost more change or more `unsafe`.
- **The tasks crate stays the largest** (about 3,100 lines, more after `native-spine`), and its parts all work on `World` under one lock with fields that the other files read directly. Taking channels or locks into crates of their own would need `World` cut first, which `native-spine` is changing; it is not worth it now.
- **The exports stay a long flat list** of 150 functions, now in 8 files, and the list of `asterion-abi` will cross 500 lines soon (section 3).
- **`console.rs` sits with panics,** because a panic must flush standard output before the process ends. Printing is not a kind of panic.
- **Eight crates may be more than needed.** Fibers with panics, and io with http, could each be one crate without a cycle. They are kept apart because each pair would hold a third-party library that the other half does not need, and because fibers do not need values while panics do.
- **Lowering stays 9,200 lines in one crate.** Its parts share `Lowering` and `Context` closely, and crates would need those types public and split. Folders are the right tool there, and the cuts of section 3 are what was squeezed.
- **`asterion-codegen-native`** has `conversions.rs` (460 lines) and `function.rs` (451) near the limit. They are not cut here.
- **Where the split is not the cure.** The runtime library broke the rules because no check saw it; that is fixed by C10 alone. The crates fix something else: they make the order of the parts a fact that Cargo and `layers.toml` check, which folders inside one crate could not do. Folders alone (one crate with `objects/`, `values/`, `fibers/`, `tasks/`, `system/`, `exports/`) would satisfy `[WS-14]` with less work, but the circles of section 1 would stay invisible.

## What we did not choose
- **Folders in one runtime crate.** Less churn, the same file limits, but no checked layers (above).
- **One crate per folder of `system/`** (files, net, http). Files and connections are 900 lines together and share the reactor, `race.rs`, and `results.rs`.
- **The panics pass of MIR as a crate.** It is small and runs only inside `add_counts`.
- **The tests of counts and check in `asterion-mir-verify`.** Most of them test the counts; the check is how they judge. Having them in both would make each a test dependency of the other.
- **`#[inline]` on the hot functions of the runtime library.** Fat LTO already inlines across crates; the attribute would only matter for builds that do not count.

## Costs
- About 25 commits, most of them moves, with no new behaviour.
- Eight runtime crates and three MIR crates more to keep READMEs and `layers.toml` entries for.
- Four numbers in `ratchet.toml` go up (three suppressed lints and the count of third-party packages of the runtime library), approved separately.
- Function pointers installed at the start (`upward.rs`), which a lower crate calls without seeing them.

## What was done differently
- **The start program grew by 2.1%, more than the 1% the record allowed.** It went from 1,954,976 to 1,995,968 bytes (40,992 bytes more), because generic functions that both a new crate and the start program use are built once in each crate, and fat LTO does not fold them. Speed did not change. In `bench-c9.txt` of `review/split-rt-scratch/`, with `start-before` as A and `start-c9` as B, the best processor times in milliseconds were: alloc 340/340; light 120/110, 460/440, and 1,160/1,040 with 1, 4, and 16 threads; heavy 2,890/2,890, 2,960/2,960, and 4,750/4,650; for 560/560; while 320/320; arr_for 290/290; list_for 310/310; arr_while 270/270; list_while 390/390; fib 260/260; sum 590/580; loop 850/860. In `web-c9.txt`, the three A/B rounds were 115,492.11/116,040.94 requests per second at 34.3/34.2 microseconds of processor time per request, 110,416.73/115,746.39 at 35.6/34.3, and 113,973.43/112,615.25 at 34.7/35.2.
- **`stopping.rs` was split between the tasks crate and the start program.** The tasks crate keeps the request to stop and the stop signal of a stopped `main`; the start program keeps the thread that waits for the signals of the system and ends the process by the signal.
- **`asterion-runtime-http` uses `libc`**, which the record did not list for it: `problems.rs` reads the numbers of the errors of the system to say why a server could not listen.
- **The shared helpers `locals_of` and `locals_read` moved into `blocks.rs` of `asterion-mir`.** The counts and the check both use them there.
- **The ratchet counts three more turned-off lints for conversions of floating-point numbers** in `asterion-runtime-values`: `suppressed clippy::as_conversions` is 4 (was 1), `suppressed clippy::cast_possible_truncation` is 3 (was 0), and `suppressed clippy::cast_sign_loss` is 1 (was 0).

## Sentences that change in other documents
- `design/engineering.md` `[WS-13]`: "`compiler/layers.toml` lists what each crate may use." becomes "`compiler/layers.toml` lists what each crate of the compiler and of the runtime library may use, and which of our crates only its tests may use."
- `design/engineering.md` `[WS-15]`: "Every crate in `compiler/crates/` and `compiler/runtime`" becomes "Every crate in `compiler/crates/`, `compiler/runtime/`, and `compiler/runtime/crates/`".
- `0029-the-native-spine.md`, the table of crates: the row of `asterion-mir` becomes the four crates of section 3, and the row of `asterion-runtime` says that it is the start program on top of the seven crates of section 1; `runtime/src/stack.rs` becomes `asterion-runtime-fibers`, `src/stack.rs`.
- `docs/2-compiler.md`, "The Native Target": "Core becomes MIR, MIR gets its reference counts" names `asterion-mir-lower` and `asterion-mir-counts`, and the paragraph on the runtime names its crates.
- The README of `asterion-abi`: `compiler/runtime/src/exports.rs` becomes `compiler/runtime/src/exports/`.
- `docs/3-words.md` gains, with this record: runtime library, Cargo workspace, manifest, build profile, LTO, layer (of crates), cycle, main file, unit test, macro, function pointer, upward call, `unsafe`, `extern "C"`, stop signal, signal handler, guard area, file descriptor, reactor, and hyper; and MIR is no longer "planned, not built".

## Reconsider if
- Two runtime crates change together in most commits: then they are one crate.
- The size of `asterion-start` or a program of section 2 gets worse by more than the stated margins after a step: then find what stopped inlining before going on.
- A runtime library for another kind of machine (arm64, or another system than Linux) needs other versions of the lowest crates: then those crates are where the difference lives, which the layers make easy to see.
