# 0039 — Logs, Measurements, and Traces Are Effects

**Date:** 2026-12-22

## Context
A service has to say what it does: to a person who looks for a mistake, to Prometheus, and to a program that shows traces. Until now, a program could only write to the standard output, and every example wrote its own line for a request.

## Choice
- **Three application effects, written in Asterion**: `Log`, `Metrics`, and `Trace` (`[PRG-33]` to `[PRG-35]`). So the type of a function shows them, a test handles them, fields of a block and spans hold in tasks because handlers do, and both targets do the same.
- **One system effect is new, `StandardError`** in `std/console`. As a part of `Console`, it would have broken every handler of `Console` in every program, because a handler has a clause for each operation.
- **`Log` has one operation.** A test needs one clause. The handler decides what is left out, and the value of a field becomes JSON only when the handler looks at it, so there is no question "is this level on?" for the code to ask.
- **`Secret[T]` has no `Encode`**, instead of one that gives `(secret)`. An API or a file would otherwise get that text in place of the password, and nobody would notice until it is needed.
- **The function for the level `Debug` is `log.detail`.** A function `debug` in `std/log` would be what `entry.debug()` calls.
- **The fields of a JSON line are an object of their own**, so that no field can take the place of `time`, `level`, or `message`.
- **A metric is a value with a type**, `Counter`, `Gauge`, or `Histogram`, so that a counter cannot be set. It names its labels once.
- **Each `request` is put around the code of a request by the program**, not a setting of `http.serve`: the effects of `serve` stay as they are, and the order of the three is in the code.
- **Traces are sent as JSON**, which every OpenTelemetry Collector and Jaeger take. The protocol with protobuf would need a library.

## Costs
- No package is new. The runtime library has two small functions more, and `asterion` three modules.
- `millis` comes from the clock of the system, which can be set. A clock for measuring is still open (`effects.md`).
- A request to a collector that fails is not repeated.

## What we did not choose
- **A `Level` from a variable of the environment.** A program that wants one reads it with `Env.var`.
- **Measurements of the pool of Postgres and of tasks**, which `0045` added later. The runtime library does not give its numbers to the program, and more operations of `Postgres` for this alone are not worth it yet.
- **Taking a part of all traces.** The caller decides with its header. A service with too many spans needs more.

## Reconsider if
- A service needs the route in the measurements of its requests. The path cannot be a label, because it has too many values.
- The array of fields shows up in a profile of code that logs below the level.
