# 0082 — Tasks, Trying Again, and What Is Kept for a While

**Date:** 2026-12-23

**Status:** Decided. It is the part `std/async` of the new library (decision 0074), with `std/async/rate` and `std/async/cache` in place of `std/resilience` and `std/cache`.

## Context
Scopes, tasks, channels, publishers, and `simulate` were good, and stay with the names of the new library. What stood around them was not: a rate that waited for the wrong moment, a cache that kept old values and was asked again every 5 ms by everybody who waited, a breaker that waited in place of answering. All of it was found by a text, `at_most("pay", 5, ...)`, so a mistake in the text made a second limit, and an effect `Shared` with seven operations stood in every signature between. No program used it.

## Trying again: the failure knows whether it helps
`async.retry { shop.get("/books/7")? }?` has no rule for what to try again, and no settings before one needs them. The failure says it, with the trait `CanRetry` (`[PRG-150]`).

**Two questions, and not one.** `can_retry` asks whether doing it again is safe and helps. `is_temporary` asks whose fault it was. A database that is lost while it keeps a transaction shows the difference: nobody may do it again, because it may be kept already, but the message that was worked on is not wrong either. A consumer of messages that asks the first question throws away all messages while the database is away. One that asks only the second pays an invoice twice.

**`repeatable: true`** is for blocks that may run twice, because the other side knows them again by a key. The program knows this and the failure cannot. Then `is_temporary` decides.

**`HttpError` has a third field, `repeatable`.** After a request without an answer, everything depends on the method, and the failure did not know it. The first design sent a `post` again and said so in a comment. We did not take this: `async.retry` around a payment looks right to everybody who reads it. The field also knows `idempotency-key`, the header that services use for this. It costs one more field in tests that make an `HttpError` by hand.

**A code that sounds safe is not enough.** We went through all failures and asked for each one: can the work be done already? Five that others call safe are not:
- **503.** Envoy, Varnish, and others also give it when the server behind them breaks off in the middle of a request. A `retry-after` does not change that: Varnish writes `retry-after: 5` on every such answer of its own.
- **`Unavailable` of gRPC.** A connection that is lost during a call gives it too, and the documents of gRPC say that trying again is not always safe. So our client notes in `Status.repeatable` whether a server began the call. `ResourceExhausted` is the same: our own client gives it for an answer that is too large, which comes after the work.
- **What comes after an answer that points elsewhere.** A server that answers a payment with 303 has done it. If the next address then refuses the connection or says 429, that is about the second request. The failure is `NoAnswer` then.
- **What comes after the code of a sign-in.** The provider takes the code once, and may end the tokens if it comes again. Asking for its keys after that is harmless on its own, so its failure said "again" for the whole sign-in. It is a `NoAnswer` now, as after an answer that points elsewhere.
- **`TimedOut` of Kafka.** The message can be there already. Sending it again is usual, but only right if those who read it know it again, so the program says it with `repeatable: true`.

The price is that a program waits for a person, or for a consumer that comes back to it, where another try would have been fine. The other mistake charges a card twice.

**A block may fail in three ways** (`[EFF-51]`). So `fn place() does Fail[TooLittle], Fail[DatabaseError]` works in `async.retry` if `TooLittle` has its line, `impl CanRetry for TooLittle {}`. We looked for a way without the line. A failure without an answer would then have to count as one, and "do not try again" would come without a word for a failure whose author forgot it.

**A pause that the server asks for is a pause, or the end.** If `retry-after` says a minute and the program waits five seconds at most, `retry` does not ask earlier and does not wait longer. It gives the failure back, which has the time in it.

**The pauses are between half and all of a length that doubles.** Chance comes from the runtime and not from `Random`, so no signature gets an effect for it, and wherever a test handles `Async` there is none.

## Time limits have one name
`async.timeout(within: ...)` for a block, and a parameter `within` wherever a function has a limit of its own. The body of a limit stops where it waits, its deferred code runs, and then `timeout` gives `None`: so it can take longer than the limit, and nothing that belongs to the body goes on after it. Rust drops the code where it stands, and Go leaves it running. Neither says what became of what it held.

## A lock with places
`Lock.new(at_once: 5)` took the place of `at_most`. It is what others call a semaphore, and needs no second word: `lock.run { ... }` is the same for one place and for five. A task has one place at most, because two tasks that each have one of two places and want the second wait for each other forever. The body of a limit or a scope inside counts as the same task: with a limit around it, such a mistake was only a wait, which nobody finds.

## A question ends with the scope of its inbox
`inbox.ask(...)` waits for a channel that another task answers. The first form made this channel in a scope of its own, so a task that asked from outside waited forever when the scope of the inbox had ended, with the question in it. Now the channel is in the scope of the inbox, and `ask` gives `None` when that scope ends. A task that takes a question and forgets it, while its scope goes on, still leaves the one who asked waiting: to see that, the compiler has to know when an answer goes away unused (`design/later/tasks.md`).

A scope that goes on for as long as a service forgets a channel that is over. It kept all of them before, and grew with each request that made one. The native target knows when nothing refers to a channel any more. JavaScript does not, so there it is over when it is closed and empty: whoever makes a channel in the scope of a whole service closes it. The scope does not know its publishers at all, only the channels of those who subscribed, so one for each room of a chat goes away with the last one who has it.

## `Rate` and `Cache` are values
They are made where the program starts, and passed to who needs them, as a lock is. **They need no scope**, other than in the design: nothing in them is a task. The time comes from the clock that never goes back.

- **`Rate` counts exactly.** The design had one moment for each key, as many do (a token bucket). Then `most: 5, each: 15 minutes` lets up to nine through in a quarter of an hour, and a service that takes a hundred requests in a minute answers 429 to a program with that limit. So the last `most` times are kept for each key, in a circle, and one look at the oldest answers the question. For a limit of five that is 40 bytes. The times are in rows of 1024, because the array of a million was copied for each call.
- **Keys from outside** cannot fill the memory (`[PRG-153]`). We looked at refusing new keys when there are too many, which would let one attacker lock everybody else out. Forgetting the one that nobody used for a long time costs an attacker 100,000 requests for each five tries.
- **`Cache` names what can go wrong,** `Cache[u32, Book, HttpError]`, because those who wait get the same failure as the one who asked. Without the type, each of a thousand who wait would ask a service that is down on its own, one after the other.
- **Which value goes** when the cache is full is decided by a line of the keys and a mark for those that were used since they joined it. That is nearly the one that was not used for the longest time, and using a value changes nothing but the mark.
- **`get_if`** is for values that know their own end. `std/oauth` had a cache of its own for this and uses it now. A task that waited for a value which is not good for it asks again, together with all others: it made one of its own at first, beside that of the next task, and nobody kept it.
- **Not there:** giving an old value while a new one is made. The new one would need a task that no scope waits for. `get_if` with a value that has an end of its own does the part that we needed: an old value is better than none if whoever makes new ones is away.

## Cells
`Rate` and `Cache` change what many tasks see. A lock would do, but a lock waits, and a panic under it leaves half a change. So `std/core/cell` has what Clojure calls an atom: the new state is calculated from the old one, and put there if nobody was faster. Values do not change (`[EXP-07]`), so the old state stays right until then. Only the library can use a cell.

## `Fail[Never]` is no failure
A cache whose values cannot fail is a `Cache[String, Html, Never]`, and `get` gave a `Result` with an `Err` that nobody can make. Now an effect `Fail[Never]` counts for nothing (`[EFF-54]`).

## Tasks compared with a model
`asterion-cli` makes thousands of programs at random, of tasks, channels, locks, limits, deferred code, failures, and cancelling, and compares every step with a model that is written from the rules. Tests of the library do the same with a cache and a rate that eight tasks share. It found six mistakes that no test had shown, all of them in code that was there before:
- On JavaScript, a cancelled task went on after a `defer` that waited, if that `defer` was in a function that it had called. So the code after such a call ran although the time limit around it was up.
- On JavaScript, deferred code of a cancelled task was thrown away where it waited for a lock.
- On the native target, a task that got a lock and was cancelled before it went on kept the lock forever.
- On the native target, cancelling a task at its `Async.check()` freed a value a second time, which could end the program with a memory error.
- On the native target, the text of a failure was never freed if another failure of the scope around it came first.
- After a scope that failed at once, the two targets went on in another order.

The first programs only cancelled other tasks. When tasks also cancelled themselves and the tasks around them, which a task can do that got its own `Task` through a channel, three more came out:
- On JavaScript, a panic of such a task was lost if deferred code that waits was on its way.
- On JavaScript, its `run_now` said that a lock had no place, where the native target stopped it.
- Deferred code stopped it on its way, any on the native target, and only such that waits on JavaScript. Now it goes on to its next operation. Only a task that was cancelled while its deferred code ran stops where that code ends (`[EFF-36]`), because nothing in there could stop it.

Some mistakes need real cores, because in a simulation tasks take turns. All are of the native target. In two of them, a task that another core cancelled went on, so the scope around it waited for it, also after its own time was up, and so did the end of the whole program:
- The task was cancelled at the moment at which it opened a scope or a time limit. Nobody told the body in there.
- It was cancelled just after it got the turn of a handler (`[EFF-33]`). It got its stop signal there, where nothing can stop, and nobody gave it another one.

Random programs that run at the same time found these two once they also had `async.first`, `async.both`, tasks that start in the middle of a scope, and a handler that all of them share. The other three came out by reading how a task is woken without the lock of all tasks, and by a program whose deferred code waits for another task than the code before it:
- A task was cancelled on its way into `task.wait()`. When that other task ended later, it gave its value to whatever the cancelled one waited for in its deferred code, so a text could be read as a number.
- The answer of a file or a connection came at the moment of a cancel, and ended a wait of the deferred code in the same way, such as one for a lock.
- A task got what it waited for and began its deferred code at the moment of a cancel, which then stopped that code.

So whoever wakes a task looks what it waits for, under the same lock.

## The effect has a file of its own
A function that stands beside an effect can be called with the name of the effect. While `Scope` and `Task` stood beside `Async`, there was `Async.cancel(task)` next to `task.cancel()`, and somebody who wrote `async.spawn { ... }` was told to write `Async.spawn(...)`, which cannot work. So the effect is in `std/async/waiting`, with `check` and `sleep_about`, which are about the task that calls them.

## A task without a result
`task.wait()` for a task that failed or was cancelled used to cancel the task that waited, unless `cancel` had stopped the other one. In one scope this is never seen, because a failure cancels all of its tasks anyway. But a `Task` can go through a channel to another scope. Then nobody cancelled the scope of the one that waited, and it ended without a value for its result: a native program read the address 0 and crashed, JavaScript went on with `undefined`, and at the top of `main` the program ended with the exit code 0 and without a word. Kotlin has the same rule, and it is known as a trap there. Now it is a panic, as it was after `cancel`. A `Result` in place of it would make every `wait` in a scope say something about a case that cannot happen there.

## Scopes inside of scopes
A task that starts a task in a scope, and so on, can go as deep as the memory allows, because each task has a stack of its own. Cancelling them, a panic in the innermost one, and the message when all of them wait went from scope to scope by calls, so 13,000 of them ended a native program with a memory error at a time limit, and 10,000 a program on JavaScript. They are loops now.


## Costs
- A `Result` that is declared, `let ended: Result[Unit, String] = async.scope(fn(s) { s.spawn { ... } })`, is an error if the last task gives something other than `Unit`: `start` gave nothing, and `spawn` gives a `Task`. The message says so, and `()` at the end helps.
- Each type of failure that takes part in `async.retry` has one more line.
- Modules whose failures can be tried again import `std/async` for the trait. JSON does not: that a `DecodeError` cannot is said in `std/encoding/retry`, which a program gets if it has both folders, so a program without tasks does not read `std/async`. `std/async/patterns` does the same for the patterns of `std/text/regex`.

## Reconsider if
- Programs often need a limit for all tries together that gives the last failure, and not `None`.
- A service has more copies than one, and its limits have to count for all of them: that needs a store that they share.
