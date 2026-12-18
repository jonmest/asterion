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
- **[FFI-02]** Every `extern` declaration SHALL specify explicit parameter types, return type, and effect row. Leaving out the row is a compile-time error.
- **[FFI-03]** The empty row `does ()` claims that a foreign function is pure (e.g., deterministic math or formatting). The compiler trusts this claim and cannot verify it.
- **[FFI-04]** An `extern` function is called like any other function, so calling one with effects requires those effects in the caller's row.
- **[FFI-22]** The effect row of an `extern` declaration MAY contain only `IO` (`[PRG-08]`). Foreign code cannot perform an application's own effects; a handler function connects the two, per `[PRG-09]`.
- **[FFI-23]** **Checking values from JS:** Every value that comes from JS, as a result or as an argument to an Asterion function that JS calls, SHALL be checked against its declared type at run time, including the contents of records and arrays. For example, `3.7` is not an `i32`. Strings with broken surrogate pairs are rejected. A mismatch is a panic. If the type is a type parameter, there is nothing to check: the foreign code promises to pass on only values that it got for this type. So a type parameter in what comes from JS SHALL also be in what is passed to JS: in a part of a parameter that is not a function, or in the result of a function that JS can call with values that it has. `fn make[T]() -> T` is an error, and so is `fn repeat[T](f: fn(T) -> T) -> T`, because JS has no `T` to call `f` with. In JS, a value has the form that the program gives it, in both directions: a tuple is an array of that length, a record is an object, and a value of a type with variants is an object whose field `tag` holds the name of the variant, next to its fields, which are named `_0`, `_1`, and so on if the variant does not name them, as in `{ tag: "Rgb", _0: 1, _1: 2 }`. `Option` is different: `None` is `null` or `undefined` when it comes from JS and `null` when it goes there, and `Some(x)` is `x`. So `Option[Unit]` and an `Option` directly inside of an `Option` are errors, because JS could not tell `None` from `Some(())` or `Some(None)`. If a type parameter stands for `Unit`, passing `Some(())` to JS as `Option[T]` is a panic. A function that comes from JS can have only `IO` in its row, as an `extern` function (`[FFI-22]`): what the program calls it with is passed to JS in the same way, and its result is checked. A function that goes to JS, also inside of a record, an array, or a variant, checks what JS calls it with. A type MAY contain itself, as a tree does, and a value of any depth is checked without running out of stack.
