# 05 — Modes: `local` and `once`

Two words restrict what may be done with a value. `local` means that it may not be kept, and `once` that a function may be called only once. Ordinary code needs neither.

## 1. Basics
- **[MODE-01]** **The two modes:** A value is either ordinary or `local`. A function can be called any number of times, or it is `once`. A mode does not change what a value is; it only restricts what may be done with it.
- **[MODE-02]** Without an annotation, a value is ordinary and a function may be called any number of times. Functions passed as arguments are the exception: they are `local` (`[MODE-41]`).
- **[MODE-03]** Modes are checked when the program is compiled. They cost nothing at run time.
- **[MODE-36]** **Where modes are written:** `local` is written only on parameters, such as `tx: local Tx` or `local self`. The variables and closures that hold a `local` value need no annotation. `once` is written before function types, and before type parameters (`[MODE-32]`).

## 2. `local`: May Not Be Kept
- **[MODE-04]** A `local` value SHALL NOT be used after the block it belongs to has ended. For a parameter, that is the body of the function.
- **[MODE-05]** A `local` value MAY be used, put into a variable of the same block or one inside it, and passed to a parameter that is `local`. It SHALL NOT be:
  - returned, raised as an error, or given to `resume`
  - put into a record, variant, tuple, list, or any other value
  - used where an ordinary value is expected, such as for a parameter of type `T`
- **[MODE-06]** Because nothing contains a `local` value, anything read out of one is ordinary, and so is the result of every call. To protect what is inside, make the type `opaque` (`[MOD-14]`).
  ```ml
  // fn transaction[T, E](body: fn(local Tx) -> T / E) -> T / {Db | E}
  let order = transaction(|tx| tx.load(id))   // fine: the order is an ordinary value
  let saved = transaction(|tx| tx)            // error: tx would outlive the transaction
  let saved = transaction(|tx| Some(tx))      // error: an Option cannot hold it either
  ```
- **[MODE-41]** **Functions as arguments:** A parameter whose type is a function type is `local` without saying so. A function that keeps its argument writes `kept`:
  ```ml
  fn map[A, B, E](items: List[A], change: fn(A) -> B / E) -> List[B] / E
  fn button(text: String, on_click: kept fn() -> Unit) -> Button
  ```
  - This holds for the parameters of functions, effect operations, trait functions, and function types. An alias of a function type counts as a function type.
  - Function types elsewhere, such as in a field, a result, or `List[fn() -> Unit]`, are ordinary.
  - `kept` is written only before the function type of a parameter, and `local` never is.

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
  - A function that does not keep its argument MAY be passed where one that keeps it is expected.
  - None of these works the other way around.

## 5. Closures
- **[MODE-20]** A closure that uses a `local` value from outside is itself `local`, for as long as that value. A closure that uses a `mut` variable from outside shares that variable rather than copying it, so it is also `local` to the variable's block. To keep the current value instead, copy it first: `let now = total`.
- **[MODE-30]** Closures SHALL NOT refer to themselves or to each other in a circle. Top-level functions can.

## 6. Cleanup and `panic`
- **[MODE-25]** **Scoped helpers:** A library that offers something that needs cleanup, such as a database transaction, SHOULD offer a function that passes it as a `local` value, so it cannot be kept, and releases it with `defer` (`[EXP-32]`):
  ```ml
  fn transaction[T, E](body: once fn(local Tx) -> T / E) -> T / {Db | E} {
    let tx = Db.begin()
    defer tx.rollback_if_open()
    let result = body(tx)
    tx.commit()
    result
  }
  ```
- **[MODE-26]** **`panic`:** A `panic` signals a bug and cannot be caught. It ends the whole program, per `[PRG-05]`. Pending `defer` expressions are NOT guaranteed to run.
