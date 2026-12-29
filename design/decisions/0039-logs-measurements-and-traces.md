# 0039 — Logs, Measurements, and Traces Are Effects

**Date:** 2026-12-22

**Status:** Accepted. Decision 0084 has other names, and moved what goes around a request to `std/net/http/observed`.

## Context
A service has to say what it does: to a person who looks for a mistake, to Prometheus, and to a program that shows traces. Until now, a program could only write to the standard output, and every example wrote its own line for a request.

## Choice
- **Three application effects, written in Asterion**: `Log`, `Metrics`, and `Trace` (`[PRG-33]` to `[PRG-35]`). So the type of a function shows them, a test handles them, fields of a block and spans hold in tasks because handlers do, and both targets do the same.
- **One system effect is new, `StandardError`** in `std/console`. As a part of `Console`, it would have broken every handler of `Console` in every program, because a handler has a clause for each operation.
- **`Log` has one operation.** A test needs one clause. The handler decides what is left out, and the value of a field becomes JSON only when the handler looks at it, so there is no question "is this level on?" for the code to ask.
- **`Secret[T]` has no `Encode`**, instead of one that gives `***`. An API or a file would otherwise get that text in place of the password, and nobody would notice until it is needed.
- **A field takes a value with `Debug`, not with `Encode`** (changed on 2026-12-22). A log is for people who look for a mistake, which is what `Debug` is for, and nobody reads the values back. So a record with a `Secret` can be logged with `***` in its place, and nearly every type has `Debug` already. Before, such a record did not compile in a log, and types such as `Tokens` of `std/oauth`, which hide themselves in `Debug` and not in JSON, were in the log in full.
- **`Debug` gives its value as data too**, with `debug_parts`, so that a record in a log is an object that can be searched, and not one text. `deriving` writes it, and a program that does not log does not contain it, because the compiler leaves out each function of a trait that nothing calls. The data has a small type of its own, `DebugParts`, and not `Json`: the prelude would need all of `std/json`, which made checking a small program a quarter slower.
- **Whole numbers of 64 bits are numbers in a log.** In JSON for programs they are texts, because a reader in JavaScript would lose digits. In a log, `order > 1000` has to work, and an ID has to look the same whether it is an `i32` or an `i64`. From 10^15 on they are texts, so no digit is lost.
- **The function for the level `Debug` is `log.detail`.** A function `debug` in `std/log` would be what `entry.debug()` calls.
- **The fields of a JSON line are an object of their own**, so that no field can take the place of `time`, `level`, or `message`.
- **A metric is a value with a type**, `Counter`, `Gauge`, or `Histogram`, so that a counter cannot be set. It names its labels once.
- **Each `request` is put around the code of a request by the program**, not a setting of `http.serve`: the effects of `serve` stay as they are, and the order of the three is in the code.
- **Traces are sent as JSON**, which every OpenTelemetry Collector and Jaeger take. The protocol with protobuf would need a library.

## Costs
- No package is new. The runtime library has two small functions more, and `asterion` three modules.
- `millis` comes from the clock of the system, which can be set. A clock for measuring is still open (`effects.md`).
- A request to a collector that fails is not repeated.
- A type with `Encode` and without `Debug` needs `deriving (Debug)` before it can be in a log. If somebody left a value out of the `Encode` of a type by hand and not out of its `Debug`, the log has it now.

## What we did not choose
- **A `Level` from a variable of the environment.** A program that wants one reads it with `Env.var`.
- **Measurements of the pool of Postgres and of tasks**, which `0045` added later. The runtime library does not give its numbers to the program, and more operations of `Postgres` for this alone are not worth it yet.
- **A trait of its own for logs**, which `deriving` would write. It is one more word to know, and says the same as `Debug`.
- **A second function beside `log.field`**, or `Encode` for `Secret` only in logs. With both, somebody chooses the wrong one.
- **Taking a part of all traces.** The caller decides with its header. A service with too many spans needs more.

## Reconsider if
- A service needs the route in the measurements of its requests. The path cannot be a label, because it has too many values.
- The array of fields shows up in a profile of code that logs below the level.
