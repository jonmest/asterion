# Collections of `local` Values

**What:** Lists and other values that contain something `local`, functions that return `local` values, and `Slice`, a view of part of an array that does not copy it.

**Why later:** Every function of every collection had to promise not to keep its arguments, for example `fn map[A, B, E](items: local List[A], change: local fn(local A) -> B does E) -> List[B] does E`. Almost no program puts something like a transaction into a list.

**Come back when:** A program needs a list of things that end, or copying parts of arrays is too slow.

## Rules
- **[MODE-18]** Numbers, `Bool`, `Char`, and `Unit` are always copied, so `local` does not restrict them.
- **[MODE-22]** Standard functions that do not keep their callback, such as `Option.map`, SHALL accept it as `local`, so callbacks may use `local` values and `mut` variables.
- **[MODE-39]** **Copying out:** `copy(value)` makes an ordinary copy of a `local` value, for code that needs to keep it. The type SHALL NOT contain functions.
- **[MODE-40]** **`local` in callbacks:** In a signature such as `fn each[T, E](items: local List[T], f: local fn(local T) -> Unit does E) -> Unit does E`, the callback receives elements of `items`. They are `local` only if `items` is. Called with an ordinary list, the callback receives ordinary values. In general:
  - If the type of the callback's parameter is just a type parameter, such as `T`, its `local` applies only if another argument of the call is `local`. The function cannot make a `T` itself, so the value must come from its arguments. Callbacks count for this only if they return a `local` value.
  - If it is any other type, its `local` always applies, because the function may have made the value itself.

`[MODE-05]` and `[MODE-06]` would change back as well: a `local` container could hold `local` values, and a function marked with a `local` result could return its `local` arguments.
