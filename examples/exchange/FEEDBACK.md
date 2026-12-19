# Feedback from building `exchange`

This is what building `examples/exchange` was like from inside the language: where the design
helped, where it got in the way, and which parts were harder to understand than they should be.
It is written for whoever changes the language or the compiler. Everything here was hit while
making the example run and pass `asterion test examples/exchange`.

The short version: the effect system, handlers, `deriving (Remote)`, streams, `Decimal`,
`async.simulate`, opaque validated types, and the API lock all did what they promised, and the
same engine code really did run against memory, HTTP, a failing clearing house, and a stopped
clock. The friction was mostly at the seams: transport failures versus operation failures,
context not crossing task boundaries, ownership of arrays handed to helpers, persistence without
a codec for collections, and a few small library hooks.

## Ranked summary

| # | Issue | Kind | Pain |
|---|---|---|---|
| 1 | `at` raises `Fail[CallProblem]` separately from an operation's own `Fail[X]`, so a service that handles an effect cannot turn a transport failure into its own problem type without a hand-written handler | design | high |
| 2 | `remote.on_behalf_of` and the request id do not cross into a task or actor, so a worker that calls the next service loses the id | design | high |
| 3 | `Result`, `Map`, and `Set` have no `Encode`/`Decode`; persistence needs manual array flattening | library | medium-high |
| 4 | `EXP-07` warns about an array being given away on a call whose parameter is `local`; the only quiet fix was changing the array to a `List` | compiler/ownership | medium-high |
| 5 | `data.live` needs every read to be `Versioned[T]`; that shape had to be added after the API already existed | library/documentation | medium |
| 6 | Opaque newtypes need hand-written accessors and cannot carry `Add`/`Mul`/`Sub` or number literals; arithmetic on validated prices is noisy | language/ergonomics | medium |
| 7 | A handler with state that waits on files needs `async.alone(lock, ...)` around every clause; forgetting the lock is subtle and not diagnosed | design/documentation | medium |
| 8 | Fieldless enum variants encode as `{"type":"Buy"}` rather than `"Buy"`, and there is no simple option for either form | JSON design | medium-low |
| 9 | Plain `ui` has no command batch, and `ui/visit` page tests need stub handlers for `Http` and `HttpParts` that the in-process route never calls | library | medium-low |
| 10 | Tests cannot use `Files`; file persistence is tested only by hand or with a fake `Files` handler | testing | medium-low |
| 11 | `try` around nested effects needs type annotations on the inner `Result`, producing verbose nested matches | ergonomics | low-medium |
| 12 | Types and variants share names (`Resting`, `Price`, `Trade`, ...), so imports and constructors sometimes need qualification that reads inconsistently | syntax | low |

Each item below gives the concrete thing that happened, a snippet, what we did, and what would
have helped.

## 1. Transport failures do not fit the failure type of an API

`std/remote` generates `X.at(address) { body }` with effect

```ml
X.at : (String, fn() -> T does (X, E)) -> T does (Http, Async, Fail[CallProblem], E)
```

The operations of `X` declare their own `Fail[XProblem]`. Inside an actor task that calls the
next service, both failures are live at once. We wanted the engine to see one failure type,
`ClearingProblem`, and treat an unreachable clearing house as one more refusal it can retry.

Doing that took a hand-written handler (`clearing_client.through_http`, about 90 lines) with one clause
per operation and this shape in each clause:

```ml
let outcome: Result[Result[Unit, ClearingProblem], CallProblem] = try Clearing.at(url) {
  let inside: Result[Unit, ClearingProblem] = try Clearing.hold(...)
  inside
}
resume(match outcome {
  Ok(inner) => inner
  Err(call) => Err(ClearingProblem.Unreachable { reason: "${call}" })
})
```

The inner annotation is required so `try` knows which of the two failures it catches (the EFF-19
message is clear about this, the code is not). Then we added `Unreachable { reason: String }` to
`ClearingProblem` even though the clearing service itself never returns it, and `StorageFailed`
for the file-backed handler. Both are real variants in the API description and in `api.lock`.
The page and the service share the enum, so a failure that only the caller can produce is now
part of the published contract.

What would have helped: a standard way to lift a call's transport failure into a variant of the
effect's own failure type, for example a handler combinator that runs `body` and turns
`CallProblem` into `XProblem.Unreachable` without restating every operation; or `Fail` rows that
allow both errors to be caught in one `try` and returned as a sum. Failing that, a documented
Pattern in `docs/1-language.md` for "a service calling a service through an effect" would save
rediscovering the nested-`try` shape.

## 2. The request id does not cross a task or actor boundary

`remote.on_behalf_of(request) { body }` puts the request's `request-id` on every request that
`body` makes. It works when the HTTP call to the next service happens inside the answer to the
request, as in `examples/orders`. Our engine is a task owning the book, and the clearing calls
are made inside that task after it receives a message from its channel. The task has no
`Request`; only a value message. So:

- the page sends `request-id`, the exchange log shows it, and the clearing log does not;
- the only handle we had in the request handler was the whole `Request`, and the actor message
  type would have to carry it (or a string id) just for logging;
- there is no `remote.on_behalf_of_id(id)` or ambient request effect for the task side, and
  `Caller` is only handled inside `remote.answer` around the call code, not around tasks that
  outlive or sit behind that call.

We left request-id propagation implemented only between the two HTTP hops that are in the same
call stack; the actor and the retry loop have no id to propagate. For a language that puts
"calls between programs" in the standard library this is the most visible gap in tracing. Either
make the id a first-class value that can be passed into a `to`/`at` call without a `Request`, or
let a request context be captured by a task when it is started from a handler, or say plainly
that actors lose it.

## 3. `Encode`/`Decode` gaps make persistence manual

Persistence is demonstrated with two snapshot files, one for the engine and one for the ledger.
Both had to convert collections and results by hand:

- `Option[T]` implements `Encode`/`Decode`; `Result[T, X]` does not. Our idempotency record is
  conceptually `{ client_id, result: Result[OrderView, OrderProblem] }`. It could not derive
  `Codec`, so `journal.SeenFile` stores `order: Option[OrderView]` and
  `problem: Option[OrderProblem]` and reconstructs the result on load.
- `Map[K, V]` and `Set[T]` do not implement `Encode`/`Decode`. `Ledger` and the engine state hold
  maps keyed by `Trader`, `Symbol`, or order id. `ledger.to_file`/`from_file` and
  `engine.snapshot_of` flatten every map to an array and rebuild it with `Map.insert` or
  `Map.from_array`. That is about 100 lines whose only purpose is serialization.
- Tuples also have no obvious JSON shape without writing the conversion; we avoided them in
  stored records.

`Decimal` encodes as a JSON string (`"10"`), `i64` as a JSON string (because JSON numbers are
`f64`), and `i32` as a number. That is defensible, but it means the JSON shape of a record is
not uniform, and the page and persistence have to know which numbers survive a round trip as
numbers. `OrderView.quantity` is `i32` for that reason; internal share counts are `i64`.

What would have helped: `Encode`/`Decode` for `Result`, `Map`, and `Set` (and a documented tuple
shape), or a generic `derive Codec` that can map a `Map` to an array of pairs. As it stands,
"save a record with a map in it" is a hand-written conversion exercise. It worked, and
`Files.save_text`'s atomic replace made crash safety easy to reason about, but the codec gaps are
the largest chunk of boilerplate in the example.

## 4. Array ownership warning on a `local` helper, workaround with `List`

In `engine.ast`, the actor keeps `seen` (the client ids it already answered). Snapshotting the
engine state reads `seen` and builds a new array; it must not consume the actor's value, because
the loop pushes to `seen` again in the next round. We wrote:

```ml
fn snapshot_of(
  ...,
  seen: local List[Seen],
  ...
) -> EngineFile { ... seen.map(fn(entry) SeenFile { ... }).to_array(), ... }
```

Originally `seen` was `Array[Seen]` and the parameter was `Array[Seen]`; the compiler warned:

```text
warning[EXP-07]: each step of this loop copies `seen`, because the array is given away in each round, so the next change has to copy it
```

Changing the parameter to `local Array[Seen]` and copying inside with `seen.map(fn(entry) ...)`
required the array to be put into the returned record (which `local` forbids, MODE-05), so we
used `.map(...)` to build a new array; the warning stayed, pointing at the `seen` argument of the
`snapshot_of` call. In the end `seen` became `List[Seen]` (prepend with `[new, ..seen]`), which is
also cheaper, and the warning went away. `trades` and `release_pending` also need a copy in
`snapshot_of`; with `local` parameters that is `trades.map(fn(trade) trade)`, which looks like a
no-op and is only there to satisfy the ownership checker.

This is a case where the compiler is probably right about the general rule and the mistake is
hard to see from the warning: passing a value to a helper that only reads it should not force a
copy at every call. A short explanation in the warning ("the parameter is not `local`, so the
function may keep it") and recognising a `local` parameter whose body copies into a new value
would make this clearer or remove the warning. `List` as the escape hatch is fine, but the
example's first version allocated a copy of `seen` every time it recorded a client id.

## 5. `data.live` shapes every read operation, and versions reset on restart

The web page uses `ui/data.live` so its book, tape, orders, and account stay current from the
change stream. `live` requires the exchange function passed to it to be of type

```ml
Exchange[Versioned[T], Never, R]
```

Our read operations initially returned `BookView`, `Array[OrderView]`, `Array[TradeView]`, and
`AccountView`. They could not be used with `live` at all, so every read operation changed to
`Versioned[...]`, and the engine had to keep a version number, increment it once per published
change, return it with every read, and make account reads go through the actor (they had been a
direct call to the clearing house from the request handler) so the version and the value come
from the same moment.

Two consequences worth noting:

- The version counters were not in the persisted snapshots at first. On restart the engine starts
  at version 0 while a page may still have data and a stream from before. A page that reopens its
  stream receives `Opened` and reloads, and `Versioned` keeps newer loads from being overwritten,
  but the state machine is subtle; it deserves a paragraph in the API/remote documentation:
  versions are per process run, and a service that persists data must decide what its version
  means after a restart.
- `Stats` is not part of any `Change`, so there is no pure `apply_stats` that returns `Some`.
  Returning `None` means "load again" for every change, which would reload stats on every trade;
  we dropped stats from the page instead. An API that wants `live` must either put every
  derivable field into its change events or accept the extra loads.

The library worked well once the shapes matched; the cost was changing the API after the
services and scenarios were already written. Documenting the `Versioned` requirement at the top
of the streaming section (not only in the notes example) would steer the shape earlier.

## 6. Validated opaque types are good until arithmetic starts

The page and service share validation through opaque types (`Symbol`, `Price`, `Quantity`,
`Trader`, `ClientId`) with `deriving (Encode, Decode(check))`. That part is excellent: the page
calls the same `price` and `quantity` functions the service decodes with, and a hand-written
request with `"price": "1.234"` is refused at the boundary with the path of the field.

Inside the example, though, arithmetic and comparisons need the wrapped value:

- `if level.price <= Decimal.zero()` fails with `TYP-23` (Price versus Decimal). We added
  `price_amount(price) -> Decimal` and wrote `price_amount(level.price) <= Decimal.zero()`.
- `Price` has `Eq` and `Ord` but no `Add`/`Sub`/`Mul`, so cost calculations convert to `Decimal`
  with `price_amount` and multiply by `Decimal.from(quantity.to_i64())`. `Money` in
  `examples/shop_api` already had to write `impl Add for Money` by hand; every newtype repeats
  that.
- `Quantity` needs `quantity_count(quantity) -> i32`; `Trader`, `Symbol`, and `ClientId` need
  `trader_text`, `symbol_text`, `client_id_text` to put values in errors, JSON, or map keys.
  This is acceptable for an opaque type, but for a validated newtype over a primitive that
  supports standard traits the boilerplate is considerable.
- `Display` on `Price` forwards to `Decimal`, which normalizes `"10.00"` to `"10"`. A market UI
  wants two decimal places in prices; `Decimal.with_places` exists, returns `Fail[DecimalError]`,
  and the shop example resorted to splitting strings in `shown`. A `Decimal`-backed price or
  money display that always shows a fixed number of places would be a welcome standard helper.

Suggestion: let an opaque newtype forward selected traits (`Add`, `Sub`, `Mul`, `Zero`-like
constructors) without giving up the checked constructor, or provide a standard `Money`/`Price`
pattern in the library. A `Display` option with fixed places on `Decimal` would remove a small
but pervasive UI paper cut.

## 7. A handler that waits needs a lock in every clause, and that is easy to miss

The file-backed clearing service keeps `let mut current = loaded` in the handler that wraps
`http.serve`. Each clause changes `current` and saves with `Files.save_text`, which waits when
`main` names `Async`. A handler runs one clause at a time only until the clause waits; while one
request is waiting on the file write, another clause could read the old `current` and both would
save. The fix, copied from `examples/notes_api/src/storage.ast`, is:

```ml
let saving = async.lock()
Clearing.hold(...) => {
  let outcome = async.alone(saving, fn() {
    match current.hold(...) {
      Err(problem) => Err(problem)
      Ok(next) => match ledger_file.save(folder, next) {
        Ok(_) => { current = next; Ok(()) }
        Err(reason) => Err(storage_failed(reason))
      }
    }
  })
  resume(outcome)
}
```

It is short once known, but nothing at the handler says "this clause waits, so it is not atomic
with the other clauses". The rule in `docs/1-language.md` is accurate, and the compiler flagged
nothing because the mutation happens inside the lock. A `serial` handler modifier or a
`with lock` around `handle body()` (taking the lock before every clause automatically) would
make the common persist-after-change handler one line safer. For the engine, we used a single
actor task instead, which avoids the question entirely but adds the channel/reply plumbing and
the retry task.

## 8. Fieldless enum JSON is an object with `type`

`Side.Buy` encodes as `{"type":"Buy"}`, and `OrderKind.Resting` as
`{"type":"Resting"}`, because `deriving Codec` writes every variant the same way. Our first JSON
test expected `"side":"Buy"` and failed. `curl` calls must be written as
`"side":{"type":"Sell"}`. The remote layer handles this seamlessly, and the API description
shows the exact shape, so it is consistent; it is just noisy for the many enums that have no
fields (`Side`, `OrderKind`, `OrderStatus`, `OrderStatus` in errors). A deriving option to write
a fieldless variant as its name, with a matching decode, would make the public JSON smaller and
hand-written clients nicer. If the current shape stays, one example of a simple enum's JSON in
the language guide would save the surprise.

## 9. Page and UI friction

- **No command batch in plain `ui`.** `ui.run_page` takes one `first: Cmd[Msg]`, and `update`
  returns one `Cmd[Msg]`; `Cmd` has only `Nothing`, `After`, and `Send`. A page that wants to
  load four things at once either chains each answer into the next command or moves to
  components (`live`/`load`, which register separately through `Parts`). We used components,
  which was the right tool, but a `Cmd.batch` in `ui` would keep simple pages simple.
- **`data.live` and component `state_with` both want `Codec` everywhere.** `state_with` needs the
  edit/message type to implement `Encode`; we added `deriving (Codec)` to `forms.Edit` only after
  the error `Edit does not implement Encode` pointed at `form.send(...)`. That message is clear
  once seen, but a note in `components.state_with`'s doc comment ("the change type is stored as
  JSON, so it needs `Encode`") would help.
- **In-process page tests need stub effects.** The route function `exchange_answer` has effects
  `Exchange, Http, HttpParts, Async` because `Exchange.receive` has a stream operation.
  Running the page against the real service inside `remote.service`, with no network, still
  requires `Http` and `HttpParts` handlers because those effects appear in the route's type even
  though the non-stream calls never use them. We copied `without_parts` from the notes tests and
  added a `without_http` that panics. That is about 25 lines of pure ceremony in every page
  integration test; either `remote.service` should discharge the server-only effects for a route
  it calls directly, or `Exchange.receive` should not force `HttpParts` into the type when no
  stream is opened, or `std/testing` should have `no_http()` and `no_parts()` handlers.
- **Live stream behavior is still tested by hand.** `ui/visit` opens the page and answers loads,
  and `visit.hear` lets a test feed stream events, but `visit` does not open the stream itself,
  so the page test checked the pure `apply_*` functions and the submit/cancel path, not an event
  arriving over a real stream. This matches how `examples/notes_components` is tested, and it is
  workable, but the path from stream task to session is not covered by the visit tests.
- **`exchange_web` build plus `asterion dev --api` works well.** Building the page and proxying
  to the service is easy; the custom `index.html` is picked up as expected.

## 10. Tests cannot use `Files`, so file persistence is tested by hand

`asterion test` runs tests without system effects. That is a sensible rule, but it means
`ledger_file.load`/`save`, `journal.file_journal`, and `clearing_files.persistent` have no
automated test. To test them without a browser we either had to build an in-memory `Files`
handler (as `tests/conformance/programs/PRG_13_files.ast` and `examples/notes_api` do, which is
a fair amount of code to stand in for open/read/write/rename) or do what we did: automate the
pure snapshot round trips and an in-memory restart through `journal.recorded`, then run the two
real processes, submit orders, `kill -9` both, restart them with the same folders, and inspect
the book, tape, and accounts with `curl`. The manual check passed, including a duplicate client
id after restart and completing the remaining shares, but it is not part of `asterion test`.

A test helper that provides a temporary real folder (or a `std/testing` in-memory `Files`
handler with rename semantics) would let crash/save tests live with the rest of the suite. The
atomic `Files.save_text` is good enough to build on; the gap is only how to test it under
`asterion test`.

## 11. `try` annotations and nested `Result`s

The EFF-19 error when `try` can catch two failures is helpful, and writing the type makes it
work. In the HTTP clearing handler every operation needed a nested shape:
`Result[Result[Unit, ClearingProblem], CallProblem]`, with one `let` annotated inside an
`at` body and one outside. It is verbose but mechanically clear. Middle ground: let `try` name
the failure (`try[ClearingProblem] expr`) or let an `at` wrapper return `Result[T, CallProblem]`
directly as a value when the body has no failure, so trivial forwarding does not need two
`try`s. This is a smaller point than the other items because the compiler's suggestion is
exact; it only adds up across every clause of a hand-written handler.

## 12. Names, constructors, and imports

- Types and variants share one namespace, and `deriving (Eq, ...)` records often repeat a name:
  the book has a record `Resting` and `OrderKind` has a variant `Resting`; `forms.Edit` has
  variants `Price` and `Quantity` while `exchange_api` has types `Price` and `Quantity`. In
  `engine_plan.ast` we had to write `OrderKind.Resting` because bare `Resting` resolved to the
  book record (the error asked for fields of `Resting`, which was confusing for a moment). In
  `app.ast` the variant `BookUpdated` needed `Change.BookUpdated` when there was no expected
  type (TYP-40). Qualified variants are fine; it is the occasional collision with type names that
  makes simple code wordier.
- `import` does not bring variants, by design, and they are inferred from context when they are
  alone. In `forms.ast` that worked well; in test assertions the expected type often had to be
  written (`let change: Change = ...`).
- `Map.filter`'s closure takes `(key, value)` while `Map.to_array().filter` takes a pair, and
  `Map.fold` takes `(total, key, value)` while `Array.fold` takes `(total, item)`. We tripped
  once over an unused-name warning in the key position. Not wrong, just two shapes to remember.

## What helped, and should stay

- **Handlers as the testing and deployment seam.** The same `engine` and `ledger` code ran with
  an in-memory clearing house, a clearing house that fails the first settlement, a clearing
  house where every call is unreachable, a file-backed clearing house, and an HTTP clearing
  service, because the effect was the only thing that changed. Scenario 3 (`outage`) is a
  convincing demonstration of the language's thesis in under 100 lines.
- **`async.simulate` with a fixed clock.** A 250 ms retry task runs in simulated time; the
  scenario calls `Async.sleep(Duration.millis(300))` and sees the trade move from
  `settled: false` to `settled: true` with no real waiting. The scheduler behavior was what the
  docs said.
- **`deriving (Remote)` and the API lock.** One effect declaration gave request encoding,
  streaming over `text/event-stream`, typed failures, read-only `GET` operations, and a
  human-readable API description. `asterion api check`/`accept` made the contract visible. The
  only friction was the transport failure item above.
- **Opaque validation shared between page and service.** `forms.checked` and the service's
  decoder call the same `price`, `quantity`, `client_id`, `symbol`, and `trader`. The page test
  types `1.234` into the Price field and shows the reason; a hand-written request with the same
  value gets a 400 with `invalid.at`.
- **The invariant checks caught real domain bugs.** The leftover-hold bug (a buy limit filled
  below its limit kept the price-improvement difference held forever) was found by
  `checks.problems` in the calm scenario, and a self-trade overwrote one side of the ledger
  until a dedicated ledger test caught it. The check code is pure and reads like the rules it
  checks.
- **Small syntax that pulled its weight:** `with` blocks for nesting handlers, `|>` for
  left-to-right calls, `defer` for closing the inbox, `match` exhaustiveness on problems and
  changes, `Result.err()`/`ok_or`, and the clean error messages with `asterion explain <RULE>`.
- **The formatter and workspace layout.** `asterion fmt` formatted the workspace; a single
  `asterion test examples/exchange` ran the four packages' tests in order. `example exchange`
  compiled and ran on the JS target without changing the compiler.
