# Tools

**What:** Project lints, tracing, a debugger, and replaying a recorded program.

**Why later:** They need a language that runs.

**Come back when:** Programs run, and finding bugs in them is hard.

## 1. Project Lints
Types, effects, and layers (`[PKG-09]`) express most rules of a project. Lints are for what remains.

- **[TOL-01]** A package MAY define its own lints in `asterion.toml`. A lint is a piece of code to look for, optionally limited by types:
  ```toml
  [[lint]]
  name = "money_stays_exact"
  pattern = "$amount.to_f64()"
  where = { amount = "shop_api.Money" }
  message = "Floats lose cents. Use round() instead."
  fix = "$amount.round(2)"          # optional
  except = ["adapters/reports"]     # optional: modules where it does not apply
  ```
- **[TOL-02]** **Matching:** A pattern is an Asterion expression in which `$name` stands for any expression. The same name used twice has to match the same code.
  - Names in a pattern are resolved, so renamed imports and different ways to write a call make no difference.
  - `where` requires the expression to have the given type. The compiler checks that every type and name in a lint exists.
- **[TOL-03]** A match is reported as a warning with the lint's name (`[ARC-21]`), in the editor as well. Lints apply only to the package or workspace that defines them, never to its dependencies or users.

## 2. Tracing
- **[TOL-04]** `trace(value)`, in the prelude, prints the value with its position to the error output and returns it. It works everywhere, including pure functions, and is not part of the effect row:
  ```ml
  fn trace[T: Debug](value: T) -> T
  ```
  It is only for finding bugs. The compiler warns about every use, and release builds reject it. How often and in which order pure code prints is not specified.

## 3. Debugging
- **[TOL-05]** `asterion debug` lets editors set breakpoints, step through the source, and look at variables, using the Debug Adapter Protocol. Values are shown as Asterion values. Development builds SHALL contain the information needed for this: source maps on JS, and DWARF on native targets.
- **[TOL-06]** **Recording:** `asterion run --record file` stores everything a program receives from outside: the answers of all system effects, and the order in which tasks received messages and answers. This is complete, because pure code always gives the same result (`[EFF-06]`).
- **[TOL-07]** **Replaying:** `asterion replay file` runs the program again with the recorded answers and without touching the outside world. In the debugger, replaying also allows stepping backwards.
  - It requires the same source code as the recording and says so if the code is different.
  - Results of `extern` functions outside the standard library are recorded if their types implement `Encode`. Replaying stops with an explanation at the first call whose result could not be recorded.
- **[TOL-08]** **Private data:** The content of a `Secret` (`[RMT-11]`) SHALL NOT be recorded; replaying asks for a replacement when the program uses it. Other data, such as received messages, is recorded as it is, so recordings SHALL be treated like production data. `asterion run --record` says so.
