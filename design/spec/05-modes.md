# 05 — Modes: `local` and `once`

Two words can be added to a type. `local` means that a value may not be kept, and `once` that a function may be called only once. Ordinary code needs neither.

## 1. Basics
- **[MODE-01]** **The two modes:** A value is either ordinary or `local`. A function can be called any number of times, or it is `once`. A mode does not change what a value is; it only restricts what may be done with it.
- **[MODE-02]** Without an annotation, a value is ordinary and a function may be called any number of times.
- **[MODE-03]** Modes are checked when the program is compiled. They cost nothing at run time.
- **[MODE-36]** **Where modes are written:** Modes can be written on parameters, results, and the types of variables. `once` can also be written on fields, variant payloads, and type arguments; `local` cannot, because a container is `local` as a whole.

## 2. `local`: May Not Be Kept
- **[MODE-04]** A `local` value SHALL NOT be used after the block it belongs to has ended.
- **[MODE-05]** A `local` value SHALL NOT be returned from its block, stored in an ordinary record or container, or captured by an ordinary closure. It MAY be stored in a variable or a `local` container only if the value's block lasts at least as long as that variable or container. Anything taken out of a `local` container is `local` to the same block.
- **[MODE-06]** A `local` value MAY be passed to a parameter marked `local`. The called function SHALL NOT keep it, except in its result. A function MAY return a value that holds its `local` arguments if its return type is marked `local`:
  ```ml
  fn push[once T](queue: local Queue[T], item: local T) -> local Queue[T]
  ```
  - At each call, the result may live as long as the shortest-lived `local` argument. If no argument was `local`, the result is an ordinary value, so one `push` serves both cases.
  - A function still SHALL NOT return `local` values from its own block.
- **[MODE-39]** **Copying out:** `copy(value)` makes an ordinary copy of a `local` value, for code that needs to keep it. The type SHALL NOT contain functions.
- **[MODE-18]** Numbers, `Bool`, `Char`, and `Unit` are always copied, so `local` does not restrict them.

## 3. `once`: May Be Called Once
- **[MODE-21]** **Call-once functions:** A closure that calls or passes on a captured `once` function is itself `once`: it SHALL be called at most once.
  - The compiler infers this for closures. It is written only in types, e.g. `fn run(f: once fn() -> Unit)`.
  - Calling, passing, or storing a `once` function uses it up. Using the same variable again on the same path is a compile-time error.
  - A value that contains a `once` function follows the same rule, so it cannot be shared to get a second call.
  ```ml
  fn run(task: once fn() -> Unit) -> Unit {
    let start = || task()   // task is once, so start is too
    start()
    start()                 // error: start was already used
  }
  ```
- **[MODE-32]** **Containers of `once` values:** A type parameter accepts types that contain `once` functions only if it is written `[once T]`. The body is then checked as if every `T` can be used only once, so it cannot copy one. `Option`, `Result`, and the standard containers SHALL be declared this way.

## 4. What Fits Where
- **[MODE-17]** The less restricted value fits where the more restricted one is expected:
  - An ordinary value MAY be passed where a `local` one is expected.
  - An ordinary function MAY be passed where a `once` function is expected.
  - Neither works the other way around.

## 5. Closures
- **[MODE-20]** A closure that captures a `local` value is itself `local`, for as long as that value. A closure that uses a `mut` variable from outside shares that variable rather than copying it, so it is also `local` to the variable's block. To keep the current value instead, copy it first: `let now = total`.
- **[MODE-22]** Standard functions that do not keep their callback, such as `Option.map`, SHALL accept it as `local`, so callbacks may use `local` values and `mut` variables.
- **[MODE-40]** **`local` in callbacks:** In a signature such as `fn each[T, E](items: local List[T], f: local fn(local T) -> Unit / E) -> Unit / E`, the callback receives elements of `items`. They are `local` only if `items` is. Called with an ordinary list, the callback receives ordinary values. In general:
  - If the type of the callback's parameter is just a type parameter, such as `T`, its `local` applies only if another argument of the call is `local`. The function cannot make a `T` itself, so the value must come from its arguments. Callbacks count for this only if they return a `local` value.
  - If it is any other type, its `local` always applies, because the function may have made the value itself:
  ```ml
  // fn transaction[T, E](body: local once fn(local Tx) -> T / E) -> T / {Db | E}
  let order = transaction(|tx| tx.load(id))   // fine
  let kept = transaction(|tx| tx)             // error: tx is local to the transaction
  ```
- **[MODE-30]** Closures SHALL NOT refer to themselves or to each other in a circle. Top-level functions can.

## 6. Cleanup and `panic`
- **[MODE-25]** **Scoped helpers:** A library that offers something that needs cleanup, such as a database transaction, SHOULD offer a function that passes it as a `local` value, so it cannot be kept, and releases it with `defer` (`[EXP-32]`):
  ```ml
  fn transaction[T, E](body: local once fn(local Tx) -> T / E) -> T / {Db | E} {
    let tx = Db.begin()
    defer tx.rollback_if_open()
    let result = body(tx)
    tx.commit()
    result
  }
  ```
- **[MODE-26]** **`panic`:** A `panic` signals a bug and cannot be caught. It ends the whole program, per `[PRG-05]`. Pending `defer` expressions are NOT guaranteed to run.
