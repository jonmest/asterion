# 0027 — The Native Target

**Date:** 2026-12-19

**Status:** Accepted. Node is no place for services any more (`0042-javascript-is-for-the-browser.md`). The sentences that change in other documents are listed at the end, and are changed as each part is built.

## Context
Asterion has two targets: JavaScript for the browser, and machine code for services. Node runs services until machine code exists (`0010-javascript-first.md`). The owner wants:

- Services that are one small file to deploy, also in a distroless container.
- A standard library with batteries: PostgreSQL, Kafka, DynamoDB, HTTP, TLS. The work below the library is borrowed from tested Rust libraries (`0020-borrowed-code-under-the-library.md`).
- Fast builds, and nothing to install for a developer except `asterion`: no Rust compiler, no `cargo`.
- A design that can change later without rewriting programs or libraries.

The cost that counts is risk: things that only show in production, and choices that are hard to undo. Agents write the code, so its amount matters less.

## The question
Which route gives machine code that:
1. links tested Rust libraries (Tokio, hyper, rustls, a PostgreSQL driver, rdkafka, the AWS SDK) under the standard library;
2. is one file to deploy;
3. runs every program exactly as JavaScript does (the same conformance tests);
4. is fast enough in speed, memory, and startup for services;
5. can be changed later without programs or libraries noticing?

## The routes
- **A. Our own code generator.** Core, then MIR, then Cranelift writes an object file. A runtime library in Rust is prebuilt for each kind of machine and shipped with `asterion`. A linker inside `asterion` joins them into one static program.
- **B. Write Rust and build it with `cargo`.** Handlers become Rust functions that are passed down, `Fail` becomes a returned error, and code that waits becomes `async` Rust.
- **C. A Rust program that hosts an engine.** One file holds Tokio, hyper, and the drivers, and runs the compiled program inside: C1 the JavaScript we already write, in V8 through `deno_core`; C2 QuickJS or Boa, which interpret JavaScript; C3 WebAssembly in wasmtime, which needs a new backend.
- **D. Others.** Writing C needs a C compiler on the developer's machine: the problem of B, with slower builds than Cranelift. The backends of other languages (JVM, .NET, GraalVM, Go) bring a collector and a large runtime of their own, and none of them can call Tokio-based Rust libraries without a second layer of foreign calls. None of them was built.

## What was built
Everything is outside the repository, in `review/native-scratch/`, with a `README` for each route. The same five programs were used: hello world; `fib(32)` and a sum to 10 million by a function that calls itself last; an effect with a handler that resumes, one that does not (`Fail`), one that resumes after a sleep, and a `defer` that runs when `async.timeout` cancels; an HTTP server that answers JSON with a time limit of 1 second per request; a PostgreSQL pool with parameters and a transaction that is rolled back when the Asterion code fails.

- **A** (built and run, all five programs, and four more for costs). A small structured stand-in for MIR, its lowering to Cranelift (one file of 740 lines), and a runtime library of 870 lines of Rust with Tokio, hyper, tokio-postgres, deadpool-postgres, and stacks of their own for tasks (the `corosensei` crate). The programs were written in that stand-in by hand, as the compiler would lower them from Core: there is no lowering from Core yet. The linker is libwild, a linker written in Rust, used as a library. The output matches Node line for line, and a debug switch of the runtime counts every object: 0 are left at the end of every program.
- **B** (built, all five programs written as a generator would write them; program 5 was compiled, not run).
- **C1** (built: the unchanged JavaScript of `asterion build` runs programs 1 to 4 in a Rust host with V8).
- **C2** (only read about).
- **C3** (a tiny host built and run on a hand-written WebAssembly module with stack switching and Wasm GC; no backend).

## Measurements
One machine (16 processor cores, shared with other work), the middle of three runs. "Build" is the time of `asterion build` after a change; the HTTP servers ran on 4 processor cores and the load came from `wrk` with 100 connections for 30 seconds on 2 other cores.

| | Node (today) | A: Cranelift | B: Rust and `cargo` | C1: V8 host | C3: wasmtime |
|---|---|---|---|---|---|
| A developer installs | Node | nothing | Rust, the musl target, the crates | nothing | nothing |
| Build of a small program | 0.16 s | 0.16 s front end + 2 ms code + 10 ms link | 0.85 s (warm), 21–27 s (cold) | 0.16 s (no Rust build) | not measured |
| Build of `notes_api` (1,441 lines and its libraries) | 0.25 s | 0.25 s front end + about 0.4 s code on one thread (measured on 1,400 copied functions of the spike) + 10 ms link | 17.4 s release, 5 s debug (measured on 5,000 made-up lines of Rust) | 0.25 s | not measured |
| Size of the program | JavaScript + Node (about 100 MB) | hello 0.64 MB, HTTP 1.06 MB, PostgreSQL 1.47 MB | HTTP 1.57 MB, PostgreSQL 2.34 MB | 55 MB | host 22 MB |
| Container | Node image | 1.19 MB (`scratch`) | 1.57 MB (`scratch`) | 78.4 MB (distroless) | not built |
| Start to first answer | 50 ms | 6 ms | 6 ms | 25 ms | not measured |
| Memory at rest | 53 MB | 7.3 MB (1.0 MB with musl's own allocator) | 3.4 MB | 29.5 MB | not measured |
| Memory with 100 connections | 176 MB | 11.7 MB | 8.7 MB | 109 MB | not measured |
| Requests per second, 4 cores | 13,625 | 269,230 | 278,551 | 18,831 | not measured |
| Requests per second, 1 worker thread | not measured | 109,081 | not measured | (one thread) | not measured |
| `fib(32)` | 208 ms | 14 ms | 10–15 ms | 134–183 ms | 12 ms |
| Sum to 10 million | 325 ms | 13 ms | 5–8 ms | 206–248 ms | not measured |
| 1,000,000 calls deep through a handler | stack full at about 5,000 | works, 47 MB | stack full; works on a thread with a 4 GB stack | stack full (as Node) | not measured |
| One operation of a handler that resumes at once | not measured | 2.6 ns | 0.44 ns (inlined by LLVM), 15 ns when it can wait | as Node | 16 ns (suspend and resume) |
| One wait (give other tasks a turn) | not measured | 52–66 ns (in `main`, which Tokio runs on its own thread) | 460 ns (measured in another way: the two are not comparable) | not measured | not measured |
| Code written for the spike | | 870 runtime + 1,280 code generator and programs | 480 | 230 | 90 |

A runs with mimalloc as its allocator. Numbers of `i64`: Node uses `BigInt`, which explains most of its slowness in `fib` and the sum. A and B check overflow of every addition (`[TYP-43]`).

## Recommendation: route A, with Cranelift alone
1. **Nothing to install, and fast builds.** Code generation and linking took 12 ms for each spike program, and 0.4 s for 1,400 functions on one thread. B needs Rust on every machine and takes 15–20 s for a release build of a real service. C1 needs nothing, but gives a 55 MB program that is as slow as Node and holds `i64` in `BigInt`.
2. **Effects are ours.** A runs a handler that resumes at once as a plain call (`[EFF-15]`), stops with a returned status instead of an exception (`[ARC-26]`), and waits by switching stacks, so no function has to be compiled twice and deep recursion through a handler works. B fights Rust here: recursion in `async` functions needs boxes and still fills the stack, and Rust cannot run a `defer` that waits from a destructor.
3. **One small static program.** 1.06 MB for an HTTP server, 1.19 MB as a container from `scratch`.
4. **The libraries are Rust's own.** The runtime library is ordinary Rust with Tokio, hyper, and the drivers, built by us once for each kind of machine. Only what a program calls is linked: the HTTP server without the PostgreSQL driver is 1.06 MB, the PostgreSQL program without hyper is 1.47 MB, from the same runtime library.
5. **It can change later.** Programs and libraries see only Asterion and the `extern "intrinsic"` functions of `0020`. Another code generator, or a different runtime, can come later behind the same set.

**Cranelift only, for every build.** LLVM is dropped from the plan. What is given up: the heavy optimisations of loops and the automatic use of vector instructions, which matter for numeric code and little for services. A second code generator could be added later from the same MIR without programs noticing. The optimisations that matter for Asterion are ours to do before Cranelift sees the code (see "Optimisations of ours").

### The strongest argument against
A is the most code that we own, and its worst bugs are of a kind that JavaScript never had: a reference count that is one too low frees memory that is still used, and the program crashes later, somewhere else, or gives a wrong answer. The spike shows that the parts work; it does not show that 20,000 lines of them have no such bug. The answer is in "Checking", and it costs work every week, not once.

The second strongest: tasks on stacks of their own run Rust code (the drivers' futures) on stacks of 256 KB, and some Rust futures are large (the AWS SDK). A stack that overflows there is a crash, not a message. Such futures have to be put on the heap by the runtime, and stack overflow has to be caught (see the parts below).

## The smallest version that is worth having
These are the owner's choices for the first version, each with what it saves, what it costs, and whether it can be undone without programs noticing.

1. **Tiny operations inline, everything else in the runtime.** Generated code does itself: reading a field, checking a variant, arithmetic with its overflow check, changing a reference count, the bounds check of an array index, and the fast path of allocation. It calls the runtime for anything with a loop or a slow path: text, maps, growing an array, freeing, JSON, input and output, tasks.
   - *Measured* on the spike, with the same programs compiled with everything as calls (`SPIKE_MODE=calls`):

     | Program | All calls | Split | More inline (handler inlined at the operation) |
     |---|---|---|---|
     | `fib(32)` | 22 ms | 14 ms | |
     | Sum to 10 million | 22 ms | 13 ms | |
     | 10 million operations of a handler | 63 ms | 27 ms | 22 ms |
     | Lists: 10 times 1 million records made, copied, summed, freed | 2,357 ms | 2,205 ms (musl's allocator), 1,000 ms (mimalloc) | |

     The calls cost 1.6 to 2.3 times on code made of small operations. Lists are bound by allocation and freeing, which are calls in both: the allocator matters more than inlining there (musl's own allocator doubles the time; mimalloc in the runtime library fixes it).
   - *What the inline set costs:* in the spike, reference counts are 30 lines, overflow checks 20, fields 5. The bounds check is about 20 more, and the fast path of allocation about 100 to 200 (a free list per size kept by the runtime, which generated code takes from). So about 300 to 600 lines. The estimate of 1,000 to 3,000 lines saved by calling instead is too high: making them calls saves a few hundred lines and costs up to 2 times in speed. The split is right.
   - *Undo:* moving an operation between inline and the runtime changes only the code generator.
2. **One shape of values.** Every value is 8 bytes: a number, or the address of an object with a count. Generic code is compiled once. It gets the trait implementations as arguments, as on JavaScript, and for each type parameter one bit that says whether its values are objects, so that it can change their counts. No tagging: the types already say which values are objects.
   - *Saves:* the stage that makes specialised copies of generic functions and types (`[TYP-31]`), and layouts for each type. 3,000 to 8,000 lines and a stage is a fair estimate: about 1,500 to 3,000 for making and naming copies and keeping their number in check, 1,000 to 2,000 for layouts of records, variants, and `unboxed` records (`[TYP-08]`), and more for the descriptions of types that shared versions need.
   - *Costs:* a call through a trait implementation for each element in `map`, `sort`, and `==` on generic code, and every record and `f64` in an array is behind an address. Not measured; measure it with sorting and `map` over 1 million `i64` against Rust.
   - *Triggers specialising:* a program of the conformance or benchmark set where calls through trait implementations take more than a third of the time, or arrays of numbers that are 3 times slower than in Rust.
   - *Undo:* yes. Specialising changes only code generation and memory layout. Foreign code sees values only through the runtime's functions.
3. **All processor cores from the first version.** Tokio's scheduler with several threads runs Asterion tasks on every core, as `[EFF-25]` and `[EFF-32]` say. One thread was rejected: it would let programs and libraries come to depend on it.
   - *Measured:* 109,081 requests per second with one worker thread, 269,230 with four.
   - *What it costs:* the counts of values that two tasks can reach must be atomic, and handlers that keep `mut` state need a lock. See "Several processor cores" below.
   - *Undo:* going from several threads to one is always possible; the other way is what was rejected.
4. **Reference counts, not a collector.**
   - *No cycles:* values do not change after they are made, closures that share a `mut` variable cannot leave its block (`[MODE-20]`), and top-level functions are code addresses (`[ARC-13]`), so no value can reach itself (`[MODE-29]`). The exceptions: a channel can be sent through itself, which emptying channels when their scope ends breaks (`[EFF-23]`); a saved `resume` (`[EFF-27]`, not built) cannot hold the `mut` state of its handler, because `[EFF-27]` keeps it in its block when it uses such state. Handlers are passed to the code at each call, not kept in closures (`0021`), so a closure in a handler's state cannot reach the handler.
   - *What `local` and `kept` save:* a `local` value cannot escape its call, so it needs no count changes while it is borrowed and MAY live on the stack (`[MODE-07]`). A parameter that is not `kept` is borrowed: the caller keeps it alive, and the function changes no count for it. That is most parameters, and the spike uses this already: arguments are borrowed, results are owned.
   - *A collector instead:* Boehm's collector, linked in, would remove the insertion of counts (1,500 to 3,000 lines) and the class of bugs where memory is freed too early. But it has to scan every stack of every waiting task, and Tokio's threads, and Rust libraries hold Asterion values where it cannot see them; it stops all threads to collect, and memory is freed late, which a service with 100 connections in 11 MB would notice. MMTk is precise and needs stack maps: at every call, Cranelift must say where each live address is, which Cranelift supports for its own `wasmtime`, and a moving collector must also change addresses on the stacks of waiting tasks. That is more work than counts, not less.
   - *Arrays changed in place (`[EXP-07]`):* this is already decided in Core for every target (`0022-arrays-changed-in-place.md`): a mark on the array, which the compiler trusts only where one variable reaches it. The native target keeps the mark as a bit in the object's header. It works the same with counts or a collector. A count of 1 could give more changes in place later.
   - *Undo:* a collector could replace counts later, inside the code generator and the runtime. Programs cannot see when memory is freed, except through `defer`, which does not depend on it.
5. **Waiting on stacks of their own.** Each task has a stack of its own (256 KB reserved; only used pages take memory). A wait for a Rust future switches back to Tokio, and Tokio switches to the stack again when the future is ready.
   - *Measured:* a wait costs 52–66 ns including Tokio, an operation that resumes at once 2.6 ns, and 1 million calls deep through a handler work (47 MB).
   - *State machines instead* (functions whose row contains `Async` become objects that keep their variables between waits, as Rust's `async` and JavaScript's generators): no stacks to reserve, and Rust's own async functions show how. But functions with a row variable need two copies (as `0021` does for JavaScript), recursion through waiting code needs the heap at every call, and the transform must keep every live value of the function in that object at every wait. In Cranelift that is a large stage: 2,000 to 4,000 lines that we own, against about 200 lines of runtime on a crate that wasmtime's fibers have tested for years.
   - *Sharing with JavaScript:* the JavaScript backend has to use generators, because JavaScript cannot switch stacks. The logic of handlers is still shared where it is the same: passing handlers down, stopping with a status, `defer` on every way out, and clauses that do something after `resume`, which can run when the handled code ends on both targets (`0014-handlers-in-javascript.md`). Only waiting differs.
   - *Undo:* yes; only the code generator and the runtime know how a task waits.
6. **One static program, with nothing installed.** The compiler ships, for each kind of machine it builds for: the runtime library (14 MB, of which only the used part is linked), musl's C library and start files (6.4 MB), and `libunwind` (0.2 MB). It links them in its own process with libwild, a linker written in Rust: 10–16 ms per program in the spike, the same as `mold`. The result runs in a container from `scratch`.
   - *Building for Linux on a Mac:* Cranelift writes code for any kind of machine from any machine, and the shipped files are for the target, not the host. libwild writes Linux programs, but is tested mainly on Linux; on a Mac, `ld.lld` built without other libraries is the fallback. Not tried.
   - *Undo:* the linker can change at any time.
7. **Checking.** See "Checking" below.

A later, faster version would change: specialised copies of generic code and flat records; an allocator inline in generated code; reuse of the memory of a value whose count is 1 (Perceus `reuse`); removing pairs of count changes across calls; inlining of small functions and handlers across modules; debug information for debuggers; and perhaps a second code generator.

## Several processor cores
**(a) Rules that have to move into the language now**, and be checked on JavaScript too, so that no program can come to depend on one thread:
- `[EFF-31]` (a task cannot use `mut` variables or `local` values from outside) is in the specification and checked today. It is what makes the rest small: the only `mut` state that two tasks can reach is the state of a handler around them.
- `[EFF-32]` (programs SHALL NOT rely on the order in which tasks make progress) moves to the specification. Nothing can check it; the conformance tests must not rely on an order, and the test scheduler `async.simulate` stays exact.
- `[EFF-33]` moves to the specification: a clause that changes a `mut` variable from outside deals with one operation at a time, and the handled code cannot use that variable. The compiler does not check it today. On JavaScript the first part holds by itself. The second needs a new check. By reading the 19 handlers in `examples/` and `stdlib/src` that keep `mut` state (such as `routes.counting_requests`, `storage.memory_notes`, the `Trace` handler in `fetch_all`, `tree.nodes` in `ui`), none uses its variable in the handled code, so none would be rejected; the check itself has to confirm that. *Done:* the check rejects none of them, and nothing else in `examples/`, `stdlib/src`, `tests/`, or `design/examples`.
- `[EFF-34]` moves to the specification: a clause that saves `resume` or does something after it cannot handle code whose row has `Async`. Decision 0021 allows such clauses around code that waits today, so programs that use them would be rejected. Which ones is not known; the check has to be built to know it. *Open:* a check was built: it rejects nothing in `examples/`, `stdlib/src`, or `design/examples`, and 20 clauses in 13 conformance tests, 16 of them only because a generic helper has a row variable. It prevents no data race, as the parts after `resume` run one after another at the end, so it stays in `later/tasks.md` for the owner to decide, with the options written there.
- `[EFF-27]` (saving `resume`) can stay in `later/`.

The publisher of `notes_api` and channels are objects of the runtime; on native they are Tokio's channels, which are safe between threads already.

**(b) Counts between cores.** Measured on 50 million count changes on one object: plain counts 3.4 ns for a pair, atomic counts 15 ns, and the scheme of Lean 4 (a plain count while one task holds the value; atomic once it is marked shared) 3.6 ns while the value is not shared. The spike's HTTP server uses the scheme of Lean 4: `spawn` marks everything that the new task's closure reaches as shared, and the server ran correctly on four threads.
- *Handed over* means: passed to `spawn` or `start`, sent on a channel, published, stored in the `mut` state of a handler, or given to `resume` by a clause that other tasks can reach. Marking visits every object that the value reaches and is not marked yet, once: its cost grows with the size of what is sent, the first time. It was not measured.
- What else needs care: arrays changed in place must check that they are not marked shared (a shared array is always copied); the `mut` state of a handler lives in an object of its own with a lock, and what is stored there is marked; channels and publishers mark what is sent; values that Rust libraries give to Asterion are new and belong to one task.

**(c) A paused task on another core.** A stack of its own is ordinary memory, and Tokio may continue the task on any of its threads. What the runtime must make sure: no Rust code keeps a value that belongs to one thread across a wait (the runtime's wait function is the only place that switches), and the objects on a waiting stack are reached by no other running task with plain counts (marking at hand-over ensures this). State machines would need exactly the same.

**(d) What must be `Send` or `Sync` in the runtime from the start.** The future that runs a task is `Send` (in the spike it is declared so by hand, which is only sound because of marking). Every Rust value that the runtime gives Asterion (a pool, a request, a connection) must be `Send`; the spike's `new_resource` requires it, so the Rust compiler refuses a library value that is not. Locks of handlers, channels, and timers are `Sync`. Asterion values on the Rust side should be two Rust types, one for values of one task and one for marked values, so that only a marked value can be given to code that runs on another thread.

## How expensive route A is
The parts of a first version, with an estimate of their size in lines and the kind of bug each can have. The JavaScript backend is 11,600 lines of Rust and 4,900 of JavaScript today, for comparison.

| Part | Lines | Worst bug | How it is caught |
|---|---|---|---|
| MIR and the lowering from Core (`[ARC-11]`): names for every value, matches, closures, `defer` on every way out | 3,000–5,000 | wrong result | the conformance tests on both targets; programs made at random that must give the same output on both |
| Handlers: passing them down, stopping with a status, clauses after `resume`, cancelling | 1,500–3,000 | wrong result, a `defer` that does not run, a leak on a way out | the same; the runtime's count of live objects at the end of every test |
| Inserting counts, with borrowed parameters | 1,500–3,000 | freed too early (crash or wrong result), leak | the count of live objects; a debug runtime that fills freed memory and checks counts; AddressSanitizer or valgrind on the conformance tests in CI |
| MIR to Cranelift (the spike's lowering is 740 lines for a part of it) | 2,000–3,000 | crash, wrong result | Cranelift's own checker of its input; the conformance tests |
| Layout of values (one shape) | 500–1,000 | crash | the same |
| The runtime: values, text, arrays, maps, tasks on their own stacks, scopes, cancelling, channels, timers, `Console`, `Files`, `Env`, `Clock`, `Random`, HTTP, JSON, numbers | 6,000–10,000 Rust | in safe Rust: wrong result or panic; in the `unsafe` part at the edge: crash | Rust's own checks; Miri on the edge; the conformance tests |
| Stack overflow on task stacks caught, and reported as a panic | 200 | crash without a message | a test that recurses without end |
| Panics with the Asterion function names (frame pointers are already on) | 300 | poor messages | tests of messages |
| Linking, the shipped files, building them for each kind of machine in CI | 500 + CI | does not start | a test that builds and runs hello world in an empty container for each kind |

About 15,000 to 28,000 lines. Not needed in a first version: LLVM, reuse of memory, specialised and flat values, debug information for debuggers (function names in panics are enough), source positions in profiles beyond function names, Windows.

## Optimisations of ours
Before Cranelift: what a first version needs to be respectable, and what it bought in the spike.
- **Calls to itself as a loop (`[EXP-30]`)** — needed: without it the sum to 10 million needs 10 million frames. In the spike it is 20 lines and the sum runs in 13 ms.
- **Inlining small operations** (fields, counts, arithmetic) — needed; measured above, up to 2.3 times.
- **Borrowed parameters instead of a count change per argument** — needed, and nearly free: it follows from `kept` and `local`.
- **Inlining a handler that resumes at once into the code that uses it** — later: 27 ms to 22 ms for 10 million operations, because the call through the handler is already cheap.
- **Removing pairs of count changes, reuse of memory, specialising generic code, inlining small functions** — later, each when a measurement asks for it.

## How a library wraps a Rust library
The library author writes Asterion on top, and the Rust part is a built-in function of the runtime (`0020`). For PostgreSQL:

```text
// std/postgres, the part that programs see. Pool and Transaction are opaque.
extern "intrinsic" {
  fn postgres_pool(address: String, size: usize) -> Pool does Fail[DbError]
  fn postgres_begin(pool: Pool) -> Transaction does Async, Fail[DbError]
  fn postgres_commit(tx: Transaction) -> Unit does Async, Fail[DbError]
  fn postgres_rollback(tx: Transaction) -> Unit does Async, Fail[DbError]
  fn postgres_execute(tx: Transaction, sql: String, parameters: Array[Value]) -> u64 does Async, Fail[DbError]
  fn postgres_query(tx: Transaction, sql: String, parameters: Array[Value]) -> Array[Row] does Async, Fail[DbError]
}

/// Runs `body` in a transaction: commits if it ends, rolls back if it fails or is cancelled.
pub fn transaction[T, E](pool: Pool, body: fn(Transaction) -> T does (Async, Fail[DbError], E)) -> T does (Async, Fail[DbError], E) {
  let tx = postgres_begin(pool)
  match try body(tx) {
    Ok(value) => {
      postgres_commit(tx)
      value
    }
    Err(error) => {
      postgres_rollback(tx)
      Fail.raise(error)
    }
  }
}
```

The Rust side, in the runtime library, is a few lines for each function (the spike's `pg.rs` is 130 lines for six of them):

```rust
#[unsafe(no_mangle)]
pub extern "C" fn ast_pg_begin(fail: i64, pool: i64) -> Ret {
    guard("postgres.begin", || {
        let pool = unsafe { resource::<Pool>(pool) }.clone();
        run(fail, "begin", async move {
            let client = pool.get().await.map_err(|e| e.to_string())?;
            client.batch_execute("BEGIN").await.map_err(|e| e.to_string())?;
            Ok::<_, String>(client)
        }, |client| new_resource(Connection { client: Some(client), open: true }))
    })
}
```

- A Rust `async` function is awaited by the runtime's wait function: the Asterion task waits, others run. A Rust function that blocks goes to Tokio's threads for blocking work (`[FFI-24]`).
- A Rust error becomes `Fail` of the handler that the call was given; a Rust panic is caught at the edge and ends the program as an Asterion panic. The spike showed both: with the database stopped, the program printed `failed: begin: ... error connecting to server`.
- Values cross as objects of the runtime: text and bytes are copied, records and `Option`/`Result` are built by the Asterion side from simple results, a Rust value that Asterion only holds is an opaque object whose Rust destructor runs when its count reaches 0 (the spike rolls back a transaction that nobody ended). Streams are an opaque object with a `next` that waits.
- A transaction that is cancelled leaves it open: the destructor of the connection rolls back before the connection goes back to the pool.

**Packages outside the standard library** cannot bring Rust code that the developer compiles, because nobody has `cargo`. The choices, none of which needs deciding now:
1. Only the standard library has Rust code. Others wrap what the standard library offers, or speak a protocol in Asterion over `Net`. This is where to start.
2. A package brings Rust code, and a service of ours builds it into a runtime library for each kind of machine, which the package then ships (a prebuilt runtime per package set). Builds stay without `cargo`, but someone runs foreign code at build time, which `[PKG-10]` forbids on the developer's machine, not on ours.
3. C files that `asterion` compiles itself (`later/foreign-code.md`, `[FFI-25]`) need a C compiler in `asterion`, which this proposal drops with LLVM. They would need `clang` shipped again, or Cranelift does not help.

## What a developer installs
Nothing but `asterion`. It holds Cranelift and the linker, and the files for each kind of machine it can build for (about 20 MB each, less compressed). CI needs the same. The compiler's own developers need Rust, the musl target, and a C compiler for mimalloc, to build the runtime library: 14 s from nothing in the spike.

## The order of building
1. MIR from Core, with closures, matches, `defer`, and handlers that resume at once or stop, shared with JavaScript where it is the same (4,000 lines). The JavaScript backend may move onto MIR later; whether it does is a first-version choice that is reversed if the two need different shapes.
2. Cranelift from MIR, counts inserted, one shape of values, a runtime with text, arrays, `Console`, and panics (5,000). Conformance tests run on both targets from here, with the count of live objects checked.
3. Tasks on stacks of their own on Tokio, scopes, cancelling, timers, channels, the lock of handlers with state, marking of shared values (2,500). The rules of "Several processor cores" go into the specification and into the checker before this step.
4. `HttpServer`, `Http`, `Files`, `Env`, `Clock`, `Random` in the runtime (3,000).
5. Linking in `asterion`, the shipped files for x86-64 and arm64 Linux, a container test in CI (500).
6. `std/postgres` (500), then Kafka and DynamoDB, each with a decision record for its Rust library and version (`0020`).
7. Then, as measured: specialising, the inline allocator, reuse.

## What is decided now, and what is left open
Decided if this is accepted:
- Machine code comes from our own code generator with Cranelift only; LLVM is out of the plan.
- The runtime is a Rust library, prebuilt and shipped; programs are linked by `asterion` itself, statically, with musl.
- Tasks run on all cores; the rules of "Several processor cores" go into the specification now.
- Memory is managed by reference counts, with the scheme of Lean 4 for values shared between tasks.
- Tasks wait on stacks of their own.
- The interface between generated code and the runtime is the set of `extern "intrinsic"` functions; nothing else of the runtime is visible to programs or libraries.

Left open: specialising, how packages outside the standard library bring native code, building for Linux from a Mac, debug information, and whether JavaScript moves onto MIR.

## Reconsider if
- The conformance tests find crashes from counts faster than they can be fixed: then a collector (Boehm first) instead of counts.
- Rust libraries that the standard library needs do not fit on a stack of 256 KB, or cannot be awaited from a task's own stack.
- A target appears where stacks cannot be switched (WebAssembly without stack switching): then state machines, as on JavaScript.
- libwild cannot link for a kind of machine we need: then `ld.lld`, shipped.
- Builds of real programs take more than a second.

## What would change elsewhere if this is accepted
- `later/backends.md` `[ARC-15]`: "Uses Cranelift for fast development builds and tests, and LLVM for optimized release builds ... The LLVM backend writes LLVM IR as text and runs a pinned version of `clang`, so the compiler itself does not link LLVM. The system linker combines the results with the runtime library." becomes: Cranelift for every build; `asterion` links with a linker inside itself and the runtime library that it ships.
- `later/backends.md` `[ARC-12]`: "Suspending / `Async` handlers lower to fiber/stack-switching primitives (Native)" stays, and gains that clauses that do something after `resume` run when the handled code ends, on both targets.
- `later/backends.md` `[ARC-14]` and `spec/03-types.md` `[TYP-31]`: "Where the types are known, the compiler SHOULD make a copy for them" becomes MAY, and the first version makes none.
- `later/backends.md` `[EFF-25]`: "Values that several tasks can reach SHALL use thread-safe reference counts; other values SHOULD use ordinary ones" stays, and gains how a value becomes one that several tasks can reach (marking at hand-over).
- `later/tasks.md`: `[EFF-32]`, `[EFF-33]`, and `[EFF-34]` move to `spec/04-effects.md`. *Done* for `[EFF-32]` and `[EFF-33]`; `[EFF-34]` stays open in `later/tasks.md`. With them: `[EFF-21]` "Tasks take turns: a task runs until it waits, and then another one runs. Programs SHALL NOT rely on which task goes on first, except where `wait` fixes it." becomes "Tasks run at the same time as each other and as `body` (`[EFF-32]`)."; `[EFF-47]` "Code that waits lets other tasks run" becomes "Other tasks can run between any two operations of a task (`[EFF-32]`)"; `[EFF-24]` gains that tasks never run at the same time under `async.simulate`; and `[EFF-48]` gains that one `publish` reaches every subscriber before another one of the same publisher reaches any.
- `later/foreign-code.md` `[FFI-25]`: "The compiler compiles every named file with the `clang` that it already runs at a fixed version (`[ARC-15]`)" no longer holds; C files of packages wait for a decision.
- `decisions/0020`: the column "Machine code" says "The runtime" (a Rust library, prebuilt) where it says "A library", and the costs gain that the runtime library is built by us for each kind of machine.
- `decisions/0010`: "For machine code, we have to build both" (pausing a function and cleaning up memory) names how: stacks of their own and reference counts.
