# `asterion-js`

`asterion-js` turns Core into JavaScript text for a browser.

It has two entry points: `start(program, folders)` produces a module that runs `main`, and
`tests(program, folders)` produces a module that runs the program's tests. `folders` gives the
directory of foreign code for each package. Both are pure functions from a Core `Program` to a
string; this crate never runs Node or touches files.

## How it works

- **Compile bodies.** `code/` turns each Core expression and statement into JavaScript functions
  and blocks. Arithmetic and other built-ins call helpers on the runtime object `$`. Names are
  made unique and kept away from JavaScript keywords (`names.rs`). A `for` over a prelude `Range`,
  `Array`, or `List` becomes a counting or walking loop instead of the calls of `Iter`.
- **Effects and handlers.** `effects/` gives a function with effects a final `$handlers`
  parameter. A `handle` becomes handler objects: a clause that returns after `resume` is an
  ordinary function; a clause that does work after `resume`, or code that waits, becomes a
  generator. `defer` blocks keep a list of cleanup functions and run them in `finally`.
- **Waiting code.** `effects/planner.rs` and `waiting.rs` decide which copies of functions must
  be generators. A function waits when `Async` is in its row, when a row parameter waits at that
  copy, or when a named effect in its row is handled by a waiting clause. The plan is computed
  from Core's effects and handlers, so callers and callees agree on which copy to call.
- **Traits.** An implementation becomes an object with its functions. A function with a trait
  bound receives the implementation object (evidence) as a parameter. Implementations that have
  bounds themselves become functions that build that object (`traits.rs`).
- **Foreign code.** `foreign.rs` imports each foreign function through a wrapper that checks
  values crossing the boundary using Core's shapes. A foreign function that returns a promise is
  wrapped as a generator and waits through the scheduler.
- **Runtime parts.** `runtime.js` is embedded in the crate. Lines `// part: <name> needs: ...`
  divide it into named parts such as `generators`, `numbers`, `text`, `arrays`, `tasks`,
  `foreign`, `maps`, `console`, `files`, `http`, `server`, and `net`. The compiler collects the `$.name`
  references the generated program uses, takes those parts plus their needs, and leaves out
  comments that fill a whole line. `runtime.rs` parses and checks the parts.
- **Changes in place.** JavaScript does not count references. An array that only one variable can reach
  is in the set `owned`, and a map that only one can reach has an object as its `owner`, which its
  nodes that nobody else has carry too. A read that keeps the value takes the mark away.
- **Whole program.** `module.rs` assembles imports, declarations, `main` or test entries, the
  system handlers, and only the runtime parts needed. For `main` it emits `$.start` or
  `$.startWaiting`; for tests it emits `$.test`.

## Main parts

| Path | What is in it |
|---|---|
| `src/module.rs` | Whole modules for `start` and `tests`, plus runtime selection |
| `src/code/` | JavaScript for expressions, patterns, loops, matches, statements |
| `src/effects/` | Handlers, cleanup, calls, waiting plan, generators, hidden parameters |
| `src/traits.rs`, `src/keys.rs` | Evidence objects and text keys for effects and types |
| `src/foreign.rs`, `src/values.rs` | Foreign boundary wrappers, literals, quoting, field names |
| `src/runtime.js`, `src/runtime.rs` | The JavaScript runtime and its part parser |
| `src/names.rs` | Collision-free JavaScript names |

## Heads-up when changing it

- **This crate sees only Core.** It must not need syntax trees, source places, or checker state.
  If code generation needs a fact, Core is where it belongs.
- **Keep runtime dependencies honest.** A part's `needs:` list must contain every part whose
  names it uses. `runtime.rs` and its tests check this; a missing part only fails when a program
  happens to need both.
- **Waiting copies must agree.** Changing when a function becomes a generator affects calls,
  closures, trait functions, handlers, and foreign promises. Use the waiting plan rather than
  guessing from one expression.
- **Preserve evaluation order and effect order.** Core lists steps explicitly; generated
  JavaScript must run them in that order, including argument evaluation and cleanup.
- **The runtime is part of the output.** Changes to `runtime.js` affect every built program and
  must keep the same observable behavior as the native runtime.

## Tests

`tests/it/javascript.rs` checks generated JavaScript, `tests/it/loops.rs` checks the loops of
`for`, `tests/it/traits.rs` checks trait evidence, and `tests/it/runtime.rs` checks runtime parts
and their `needs:` closure. The programs
in the repository's `tests/conformance/` directory are compiled and run to check behavior.

From `compiler/`:

```text
cargo nextest run -p asterion-js --locked
```

The full conformance suite runs from `just test`.
