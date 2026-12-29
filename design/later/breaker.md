# A Breaker: Not Asking a Service That Is Down

**What:** A value around the calls to one service. After several failures in a row it is open: calls fail at once, without asking. After a while one call may try, and if it works, the breaker is shut again.

**Why later:** No program needs it. `async.timeout` and `Lock.new(at_once: 5)` around the calls give most of it: a service that hangs then holds at most five tasks of this program, each for a few seconds. `async.retry` does not wear a service down, because its pauses grow and differ by chance.

**What was there:** `resilience.breaker` of the first library. It was wrong in three ways, which a new one has to do better:
- An open breaker *waited* until it was shut again, for 30 seconds. So every request that needed the service held its memory and its connection for that time, and the program went down together with the service. A breaker has to answer at once.
- If the one call that tried was cancelled, as by a time limit, nobody said how it ended. After that no call was let through again, for as long as the program ran.
- It was found by a text, `breaker("payments", settings)`, so a mistake in the text or other settings at a second place made another breaker without a word.

**How it would look:** a value, as `Lock` and `Rate` are, whose failure says that it does not help to try again now:
```ml
let paying = Breaker.new(failures: 5, open: duration"30s")
paying.run { shop.post("/payments", payment)? }?         // Fail[Open] while it is open
```
It counts a failure if `is_temporary` of `CanRetry` says that the service is the reason (`[PRG-150]`): a card that was refused says nothing about the service. The calls that began before it opened say nothing when they end.

**Come back when:** A program asks a service that is down for minutes, and the time limits of its calls are the reason why its own answers come too late.
