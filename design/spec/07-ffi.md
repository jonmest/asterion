# 07 — Foreign Code

This is what programs need to call JavaScript. Everything else about the border is in `../later/foreign-code.md`.

- **[FFI-01]** Foreign functions are declared inside target-tagged `extern` blocks:
  ```ml
  extern "c" {
    fn sqlite3_open(path: CStr, db: Ptr[Ptr[SqliteDb]]) -> i32 does IO
  }

  extern "js" from "date-fns" {
    fn format(date: JsValue, fmt: String) -> String does ()
  }
  ```
  The text after `from` names a JavaScript module. If it starts with `./`, it is a file in the folder of the Asterion module, or further inside.

  A function in an `extern` block MAY have `pub` or `pub(pkg)` before `fn`, with the meaning that it has on any function (`[MOD-11]`); without one, it is visible only in its module. A visibility does not change what a package with `extern` declarations needs: `[PKG-11]` and `[PKG-12]` count its foreign functions, whether they are visible to other packages or not, and a `pub` one is a public function of the package like any other (`[PKG-14]`).
- **[FFI-02]** Every `extern` declaration SHALL specify explicit parameter types, return type, and effect row. Leaving out the row is a compile-time error.
- **[FFI-03]** The empty row `does ()` claims that a foreign function is pure (e.g., deterministic math or formatting). The compiler trusts this claim and cannot verify it.
- **[FFI-04]** An `extern` function is called like any other function, so calling one with effects requires those effects in the caller's row.
- **[FFI-22]** The effect row of an `extern` declaration MAY contain only `IO` (`[PRG-08]`), `Async` (`[FFI-12]`), and the effects of the functions that it passes to foreign code (`[FFI-27]`). Foreign code cannot perform an application's own effects; a handler function connects the two, per `[PRG-09]`.
- **[FFI-23]** **Checking values from JS:** Every value that comes from JS, as a result or as an argument to an Asterion function that JS calls, SHALL be checked against its declared type at run time, including the contents of records and arrays. For example, `3.7` is not an `i32`. Strings with broken surrogate pairs are rejected. A mismatch is a panic.
  - **Type parameters:** If the type is a type parameter, there is nothing to check: the foreign code promises to pass on only values that it got for this type. So a type parameter in what comes from JS SHALL also be in what is passed to JS: in a part of a parameter that is not a function, or in the result of a function that JS can call with values that it has. `fn make[T]() -> T` is an error, and so is `fn repeat[T](f: fn(T) -> T) -> T`, because JS has no `T` to call `f` with.
  - **The form in JS** is the same in both directions:

    | Asterion | JS |
    |---|---|
    | A tuple | An array of that length |
    | A record | An object |
    | A value of a type with variants | An object whose field `tag` holds the name of the variant, next to its fields, which are named `_0`, `_1`, and so on if the variant does not name them, as in `{ tag: "Rgb", _0: 1, _1: 2 }` |
    | `None` | `null`, and `undefined` as well when it comes from JS |
    | `Some(x)` | What `x` is |

  - **`Option`:** `null` stands for `None`. So `Option[Unit]` and an `Option` directly inside of an `Option` are errors, because JS could not tell `None` from `Some(())` or `Some(None)`. If a type parameter stands for `Unit`, passing `Some(())` to JS as `Option[T]` is a panic.
  - **Functions:** A function that comes from JS can have only `IO` in its row, so it cannot wait as an `extern` function can (`[FFI-12]`): what the program calls it with is passed to JS in the same way, and its result is checked. A function that goes to JS, also inside of a record, an array, or a variant, checks what JS calls it with.
  - **Types in themselves:** A type MAY contain itself, as a tree does, and a value of any depth is checked without running out of stack.
- **[FFI-27]** **Effects of callbacks:** A function that goes to JS MAY have effects, except `Async`. Foreign code can call it while the `extern` function that got it runs, so its effects SHALL also be in the row of that `extern` function, and calling that function needs them (`[FFI-04]`):
  ```ml
  extern "js" from "./page.js" {
    fn on_click(run: kept fn() -> Unit does Console) -> Unit does IO, Console
  }
  ```
  When foreign code calls the function, also one that such a function returned, it uses the handlers around the call of the `extern` function that got it (`[EFF-30]`):
  - The real handlers of system effects (`[PRG-06]`) and the handler of `main` for `Fail` come from the runtime, not from a `handle`. They stay while foreign code can call the program, also after the call and after `main` ended. A `Fail` that reaches the handler of `main` in a later call ends the program as at the end of `main` (`[PRG-05]`): the error is written to standard error, and the exit code is 1.
  - A `handle` or `attempt` of the program answers only while the call of the `extern` function runs. An operation for it in a later call is a panic.
  - When a handler around the call stops the code, as one for `Fail` does with a failure, this passes through the foreign code as a JavaScript `throw` does, and pending `defer` expressions run. Foreign code that catches it and goes on is a panic.
  - A function that waits cannot go to JS: foreign code would get it back before it is done, and it would go on outside of every `async.scope` (`[EFF-22]`). An operation of a real handler that waits, such as one of `Http`, is a panic in a function that foreign code calls.
  - A type parameter for effects in the row of an `extern` declaration is not supported yet.
- **[FFI-12]** **Foreign functions that wait:** An `extern "js"` function whose row has `Async` returns a JavaScript promise. Calling it waits until the promise is settled, and other tasks run meanwhile (`[EFF-21]`). So a page can wake a task when someone clicks:
  ```ml
  extern "js" from "./page.js" {
    fn next_click() -> i32 does IO, Async
  }
  ```
  ```js
  export const next_click = () =>
    new Promise((resolve) => document.addEventListener("click", (event) => resolve(event.button), { once: true }));
  ```
  - The value that the promise is resolved with is the result, and it is checked as any result of foreign code (`[FFI-23]`). A value that is not a promise counts as a promise that is already resolved with it, as for `await` in JavaScript.
  - A rejected promise is an exception of foreign code, as if the foreign function had thrown what the promise is rejected with: the program cannot catch it, its pending `defer` expressions run, and it ends as JavaScript ends with an exception that nobody catches.
  - A task that is cancelled while it waits for the promise, by `async.timeout` or by a failing task of its scope, stops waiting at once and runs its pending `defer` expressions (`[EFF-36]`). What the promise is settled with later is dropped. Foreign code is not told.
  - Once the foreign function has returned its promise, foreign code that calls a function of the program calls it after the call, also while the promise is not settled: a `handle` or `attempt` of the program around the call does not answer it (`[FFI-27]`).
  - A promise that is never settled holds the call forever. If nothing else is left that could wake the program, it ends with a panic that names the function (`[PRG-05]`), and does not look like a success.
  - Under `async.simulated`, calling such a function is a panic, because the simulation cannot know when the promise is settled, and two runs would not do the same (`[EFF-24]`).
