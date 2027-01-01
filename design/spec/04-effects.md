# 04 — Effects

## 1. Effect Declarations
- **[EFF-01]** An effect defines a named set of abstract operations:
  `effect Http { fn get(url: String) -> String }`
- **[EFF-02]** Effects MAY be parameterized by types (e.g., `effect Fail[E] { fn raise(err: E) -> Never }`, `effect State[S] { fn get() -> S; fn put(s: S) -> Unit }`).
  - An operation MAY also have type parameters of its own, with bounds as a function has them. A call finds them as it does for a function:
    ```ml
    effect Store {
      fn put[T: Debug](key: String, value: T) -> Unit
      fn pick[T](items: Array[T]) -> Option[T]
    }
    ```
  - A clause for such an operation works for every type. In the clause, each of these type parameters is a type that is not known, and only its bounds say what can be done with its values. Such a value can be the answer and can be passed to other functions, but it SHALL NOT leave the clause in another way, such as in a variable from outside or as the result of the `handle`, because the type is another one in each call.
- **[EFF-03]** Effect operations are invoked using qualified syntax (`Files.remove(path)`); invoking an operation requires the corresponding effect to be present in the enclosing function's effect row. If the row contains several versions of the effect, such as `State[i32]` and `State[String]`, the argument and expected result types decide which one is meant; if they do not, it is a compile-time error.
- **[EFF-44]** **Operations that can fail:** An operation MAY declare one `Fail` in its signature. No other effect is allowed there, and no second kind of `Fail`, because one sum type says what can go wrong. The caller then needs `Fail[X]` in its own row and can handle the failure of that one call. In the clause of the handler, `Fail.raise(error)` and `?` raise the error where the operation was called (`[EFF-12]`). After `resume`, it is `resume(Ok(value))` or `resume(Err(error))` (`[EFF-14]`).
  ```ml
  effect Db { fn query(query: Query) -> Array[Row] does Fail[DbError] }
  ```
  Without this, a clause could only `stop` everything inside the handler. One failed query would then end a whole server.

## 2. Effect Rows & Purity
- **[EFF-04]** Every function type carries an effect row, written after `does`: `fn send(mail: Mail) -> Unit does Net, Log`. In a function type, several effects go in parentheses (`[GRM-22]`).
- **[EFF-05]** Omitting `does` denotes a **pure** function, whose effect row is empty. Only `main` MAY leave out effects that it has (`[PRG-78]`), and those of a closure are inferred (`[EXP-27]`). Where an empty row has to be written, it is `does ()`.
- **[EFF-06]** A pure function SHALL NOT invoke any effect operation, perform ambient I/O, or call an effectful function unless all of its effects are locally handled inside the function body.
  - A pure function always gives the same result for the same arguments, except that it MAY panic or run forever.
  - A stream is no exception (`[PRG-120]`): `numbers.next()` of a `Stream[i32, ()]` gives the same value each time, and the stream after it.
  - Functions of the standard library that keep something in a cell of `std/core/cell`, which only the library can use, do not hold this yet, and neither do those that unpack bytes with the runtime library. Record 0119 lists what is left.
  - The compiler MAY reorder, share, or skip pure calls only if the program's effects and panics stay the same and happen in the same order.
- **[EFF-07]** Effect rows are unordered sets: `does Http, Clock` is equivalent to `does Clock, Http`, and duplicate effects collapse. Type arguments are part of an effect's identity: `Fail[i32]` and `Fail[String]` are different effects, and a row MAY contain both. When two rows are compared, and one of them has an effect several times with type arguments that are not known, as in `Fail[A], Fail[B]`, the effects of the other row decide which is which. If they fit in several ways, it is a compile-time error where the two rows meet, as in [EFF-03]. A variable for more effects is one of these ways: `Fail[String], Fail[i32]` fits `Fail[X], E` with either failure as `Fail[X]` and the other one in `E`, so that is an error as well, and a single `Fail[String]` is `Fail[X]`. An implementation for a type with such a row is valid, and the compiler SHALL warn that a type which has the effects with different type arguments cannot use it.
- **[EFF-51]** **Several failures that are treated alike:** A function that takes a function which can fail in several ways lists as many as it takes, each with a type parameter. If nothing in its signature tells these type parameters apart, it does not matter which failure is which, and `[EFF-07]` asks nobody to say it. This is so if they are used only for a `Fail`, in the same rows (that of the function itself is one), and have the same bounds:
  ```ml
  fn on[X: Display, Y: Display, E](answer: fn(Request) -> Response does (Fail[Refusal], Fail[X], Fail[Y], E)) -> Unit does E
  ```
  So `on(add)` is fine for an `add` with `does Database, Storage, Fail[Refusal], Fail[StorageError], Fail[DatabaseError]`.
  - Each failure of the function that is passed takes the next one of these type parameters that is left, in an order that the compiler chooses, and one that is left over is `Never` (`[EFF-09]`). A failure that the signature names itself, as `Refusal` here, is always that one.
  - More failures than the signature has room for are a compile-time error, also if there is a variable for more effects, because it matters which one goes on with them. If the code is written there, the message SHALL say which failures fit.
  - Type parameters that are used anywhere else, as in the type of the result, or that have other bounds, are told apart, so `[EFF-07]` holds for them.
- **[EFF-59]** **Closures over variables that change:** A closure that changes a `mut` variable from outside has an effect, and so has one that reads such a variable if the variable can change while the closure can still be called. So a function without effects never gets one of them, and gives the same result for the same values (`[EFF-06]`):
  ```ml
  fn twice(count: fn(i32) -> i32) -> (i32, i32) { (count(1), count(1)) }

  fn sums() -> i32 {
    let mut sum = 0
    let both = twice(fn(n) { sum += n; sum })     // error: this closure changes `sum`
    let all = [1, 2].map(fn(n) { sum += n })      // fine: `map` has the effects of its function
    let same = twice(fn(n) n + sum)               // fine: `sum` stays as it is during the call
    sum
  }
  ```
  - The effect is called `Mutate`. The compiler finds it, also for a closure whose other effects are written, and a program cannot write it. A function passes it on with a row variable (`[EFF-08]`).
  - It is about one variable, and ends with the block of that variable, which the closure cannot leave (`[MODE-20]`). So a function that changes only its own variables has no effect.
  - A closure that is an argument can be called until that call ends, and any other one until the block of the variable ends. A variable can change in that time if an assignment to it, or to a part of it, comes later in the code, or is in code that can run meanwhile: in another closure, in a clause of a `handle`, or in a loop around both.
  - A closure without this effect behaves as if it had copied the values of its variables when it was made. Two of them are equal only if the copied values are.

## 3. Effect Polymorphism
- **[EFF-08]** Higher-order functions MAY be polymorphic over an effect row variable `E`. A row is written either as `E` alone or as `Eff1, Eff2, E`, meaning the named effects plus whatever effects `E` stands for. `E` is declared among the type parameters, which tells it apart from an effect:
  ```ml
  fn map[A, B, E](items: List[A], f: fn(A) -> B does E) -> List[B] does E
  fn attempt[T, X, E](f: fn() -> T does (Fail[X], E)) -> Result[T, X] does E
  ```
  At most one row variable MAY appear in a row, and it SHALL come last.
- **[EFF-09]** A function MAY be passed wherever a function with more effects is expected, because it simply does not use the extra ones. In particular, a pure function fits everywhere. A type parameter of the called function that appears only as a type argument of effects in the types of its parameters, as `X` in `fn guard[X: Display, E](f: fn() -> i32 does (Fail[X], E))`, and that the passed function does not decide because it does not have that effect, is `Never`: no value of it is ever made.
- **[EFF-10]** Effect row variables in local closures and function calls SHALL be inferred automatically by the type checker.
- **[EFF-45]** **Effects that cannot fail:** The bound `NoFail` after a row variable allows only effects whose operations can all return. An effect with an operation that returns `Never`, such as `Fail`, is then a compile-time error where the function is used, and so is another row variable without this bound. `NoFail` cannot be implemented, and is only for row variables.
  ```ml
  fn cleaning_up[T, E: NoFail](close: fn() -> Unit does E, body: fn() -> T does E) -> T does E {
    defer close()
    body()
  }
  ```
- **[EFF-37]** **Naming a set of effects:** `effect App = Db, Clock, Log` gives a row a name. In a row, `App` then stands for its members: `does App, Net` means `does Db, Clock, Log, Net`. Such a name cannot be handled or performed itself, and it SHALL NOT stand for itself, also not through other names.
- **[EFF-38]** **Row parameters of types:** A type MAY have a row as a parameter, as in `type Job[E] = { run: fn() -> Unit does E }`. Each type parameter is either a type or a row, decided by how it is used; using it as both is a compile-time error. A row is passed like a type, with several effects in parentheses (`[GRM-22]`): `Job[Net]`, `Job[(Net, Clock)]`, and `Job[()]` for none. An effect from another module is named with it, as in `Job[net.Net]`. An implementation MAY have row parameters as well: `impl[E] Debug for Job[E]` is one implementation for every row, and a call finds the row from the type. `deriving` puts its bound only on the parameters that are types (`[TYP-35]`), so `type Step[E] = Wait | Work(Job[E]) deriving (Debug)` needs `impl[E] Debug for Job[E]`, and a row parameter needs nothing.

## 4. Handlers & Continuations
- **[EFF-11]** A `handle` expression intercepts all operations of one or more effects within its body and removes those effects from the resulting effect row:
  ```ml
  handle expr {
    Eff.op(arg) => value
    return v    => v
  }
  ```
- **[EFF-12]** **The value of a clause is the answer** to the operation, and the handled code goes on with it:
  ```ml
  handle body() {
    Stock.left(item) => stop rows.get(item).unwrap_or(0)

    Stock.take(item, count) => {
      let left = rows.get(item).ok_or(NoSuchItem)?
      if left < count { Fail.raise(TooFew { left }) }
      rows = rows.insert(item, left - count)
      stop left - count
    }

    Fail.raise(_) => stop stop None
  }
  ```
  - A clause is like a function with the parameters, the result, and the `Fail` (`[EFF-44]`) of its operation. `return` answers early. Its deferred expressions run before the answer, as they run before a function gives its result (`[EXP-34]`). `?` and `Fail.raise` go to whoever called the operation, if it can fail with that. If it cannot, they are a compile-time error, also where the code around the `handle` could fail like this.
  - The handler stays in place for the rest of the code, so later operations reach it too. An operation that a clause itself uses goes to the handlers further out, also the one of its own name: `Http.ask(call) => Http.ask(call)?` passes a request on, and does not call itself.
  - `break` and `continue` SHALL NOT leave a clause.
- **[EFF-39]** A `handle` expression SHALL have exactly one clause for every operation of each effect it handles. A missing or repeated clause is a compile-time error.
- **[EFF-13]** **`stop value` ends the `handle`:** the rest of the handled code never runs, its pending `defer` expressions run per `[EXP-33]`, and `value` is what the `handle` gives. `stop` alone is `stop ()`. Any operation MAY be stopped by its handler. The clause of an operation that returns `Never` cannot answer: it ends with `stop`, with a panic, or with another call that never returns. It answers nobody, so its failures go to the code around the `handle`: `Fail.raise(error) => Fail.raise(shown(error))` gives a failure another error.
  - The value of a `stop` is the value of the `handle`, so what fails in it fails there: `stop load(id)?` and `stop Fail.raise(refusal)` end the `handle` with this failure, and the code around it gets it.
    ```ml
    handle body() {
      Notes.list() => {
        let owner = match signed_in() {
          Ok(session) => session.person
          Err(refusal) => stop Fail.raise(refusal)   // ends the `handle`
        }
        load(owner)?                                 // goes to whoever called `Notes.list`
      }
    }
    ```
  - `stop value` has the type `Never` and extends as far right as `return` (`[GRM-12]`). It SHALL be written in the clause itself, in any branch of it, and not in a closure, in a block after a call, or in a `defer` expression.
- **[EFF-14]** **`resume(value)` is for what comes after the answer.** It answers with `value`, runs the rest of the handled code, and gives what the `handle` would give. The last value of a clause that uses it is the result of the `handle`:
  ```ml
  handle body() {
    Log.write(line) => {
      let rest = resume(())
      [line, ..rest]
    }
    return _ => []
  }
  ```
  - Every path of such a clause SHALL call `resume` exactly once, unless it ends with `stop` or never returns. A `stop` is the last thing of a branch of such a clause, and not in the handled code of another `handle` in it. It cannot be called twice, because continuing the same code twice would also run its cleanup twice. `resume` SHALL be called directly in the clause: it is not a value, and it SHALL NOT be used in a closure, a loop, or a `defer` expression.
  - `resume(value)` as the last thing that a clause does is a compile-time error, because the value alone says the same. So wherever `resume` stands, something follows. A `defer` of the clause also follows: it runs once the rest of the handled code is done.
  - Such a clause does not answer with its value, so `return`, `?`, and `Fail.raise` are a compile-time error in it. An operation that can fail is answered with `resume(Ok(value))` or `resume(Err(error))`.
- **[EFF-61]** **A `handle` in a clause:** `stop` and `resume` belong to the innermost clause that they are written in. The handled code of a `handle` is not in one of its clauses, so there they belong to the clause around it, and leave both, as `return` leaves a `handle`:
  ```ml
  handle body() {
    Store.load(id) => {
      let found = handle Some(read(id)?) { Fail.raise(_) => stop None }   // ends the inner `handle`
      match found {
        Some(note) => note
        None => stop "a note is lost"                                    // ends the outer one
      }
    }
  }
  ```
  If the value of a `stop` has the wrong type, the message shows which `handle` it ends.
- **[EFF-16]** A `handle` block MAY omit the `return v => v` clause; when omitted, the normal return value passes through unchanged.
- **[EFF-30]** **Which handler catches an operation:** An operation goes to the nearest enclosing handler for exactly its effect, including type arguments. A handler only catches effects that the type of its body names:
  - Effects hidden in a row variable `E` pass through the handler, even if `E` turns out to stand for the same effect. To catch an effect of a function parameter, name it in the parameter's type, as in `fn() -> T does (Fail[X], E)`.
  - A handler for an effect that the type of its body does not name is a compile-time error.
  - If the body has several versions of the effect, the clause says which one it catches: `Fail[i32].raise(code) => ...`.
  - A function uses the handlers around the place where it is called, not where it was created.
  ```ml
  fn attempt[T, E](f: fn() -> T does E) -> Option[T] does E {
    handle Some(f()) { Fail.raise(_) => stop stop None }   // error: the body does not name Fail
  }
  fn attempt_code[T, E](f: fn() -> T does (Fail[i32], E)) -> Option[T] does E {
    handle Some(f()) { Fail.raise(_) => stop stop None }   // catches only the named Fail[i32]
  }
  ```

## 5. Failure
- **[EFF-17]** The standard prelude defines `effect Fail[E] { fn raise(err: E) -> Never }`.
- **[EFF-40]** **`Fail` or `Result`:** A function that can fail says so with `Fail` in its effect row. `Result` is for a failure that is kept as a value: stored, sent, or collected. A function SHOULD NOT return a `Result` only to report that it failed.
  ```ml
  fn parse(text: String) -> Email does Fail[EmailError]      // can fail
  fn send_all(mails: List[Mail]) -> List[Result[Unit, MailError]] does Net   // keeps the failures
  ```
- **[EFF-19]** **What a call gives:** If the effects of a call name a `Fail[X]`, the call gives a `Result[T, X]`, where `T` is the result type of the function: `Ok(value)` when the function succeeds, and `Err(error)` when it raises `error`. All other effects go on to the caller.
  ```ml
  let count = i32.parse(input).unwrap_or(0)
  match load(id) {
    Ok(user) => welcome(user)
    Err(problem) => explain(problem)
  }
  assert(parse("x") == Err(Empty))
  ```
  - What counts are the effects with everything that the call decides about the type parameters: `lines.map(purchase)` gives a `Result` if `purchase` can fail, and an array if it cannot. So `map` is one function for both. A closure can fail if something in it passes a failure on: a `?`, or a call that gives `Never`, such as `Fail.raise(error)`.
  - The result is that of this one call. A failure in an argument is a failure of the argument: in `save(load(id)?)`, a failure of `load` goes on, and that of `save` is in the `Result`. A block after a call is an argument as well (`[EXP-50]`), so `database.transaction { ... }` gives a `Result` if something in the block passes a failure on.
  - A function whose result type is written as `Never`, such as `Fail.raise` or `http.refuse`, gives no `Result`. It stops the code, and its failure goes on as with a `?`.
  - A `Fail` that only a type parameter of the function around it hides is not seen (`[EFF-30]`): in `fn twice[T, E](f: fn() -> T does E) -> T does E`, the call `f()` gives a `T`.
  - A function can fail and give a `Result` as well. The call of a function `fn read() -> Result[A, X] does Fail[Y]` gives a `Result[Result[A, X], Y]`, and each `?` takes one away, the outer one first.
  - **Two kinds of failure:** If the effects of a call name several kinds of `Fail`, no `Result` can hold them, so the call SHALL have a `?` after it, which passes on all of them, or in a `let` all but one (`[EFF-50]`).
  - **Known at the call:** Whether a call can fail SHALL be known where it is written. It is for a declared function, for an operation, and for a value whose function type is written. For a closure that a `let` names, the code of the closure says it, and if the types of its parameters are not written, the first call has to decide them. Code after the call never changes what the call gives: if it adds a `Fail` to the effects of the function, that is a compile-time error at the call, which asks to write the type of the function where it is made.
- **[EFF-18]** **`?`** passes a failure on. After a call that can fail, `f(x)?` gives the value of the function, and its failure goes to the code around, as if it was raised there. No `Result` is made for this. After any other `Result[T, X]`, `?` gives the value in `Ok`, or calls `Fail.raise(error)` for an `Err`. After anything else it is a compile-time error.
  - It requires `Fail[X]` in the effect row, with exactly the error type `X`. A row may list several, so errors need no conversion. To put another one in its place, write `parse(text).ok_or(NotAnAmount)?`, and to make one from it, `load(id).map_err(Broke)?`.
  - A handler for a failure catches what its code passes on: `handle load(id)? { Fail.raise(error) => ... }`.
  - `option.ok_or(error)?` does the same for an `Option`.
- **[EFF-50]** **Looking at one of several failures:** `?` after a call that can fail in several ways passes all of them on. A `let` with a written type whose value is this call keeps one: the one with the error in the `Result` that is written, and `?` passes only the others on:
  ```ml
  // fn place(order: NewOrder) -> i64 does Database, Fail[OrderError], Fail[DatabaseError]
  let id = place(order)?                                   // both go on
  let placed: Result[i64, OrderError] = place(order)?      // a `DatabaseError` goes on
  let answer = placed.map_err(refused)?
  ```
  - Nothing else keeps one, so the line with the `?` always says which failure stays. Where a `Result` with one of the errors is needed for something else, as for a parameter or the result of a function, it is a compile-time error, and the message shows the `let` to write before it:
    ```ml
    // in place of `answered(sign_up(name)?)`
    let made: Result[Unit, AccountProblem] = sign_up(name)?
    answered(made)
    ```
    A `match` or a `let` without a type that asks for `Ok` and `Err` has the same message.
  - To answer each failure, a `handle` has a clause for each: `handle place(order)? { Fail[OrderError].raise(error) => ...  Fail[DatabaseError].raise(error) => ... }` (`[EFF-30]`).
  - It is the call before the `?` that ends with the failure, with everything in it. So in `let saved: Result[i64, OrderError] = database.transaction { place(order)? }?`, the transaction is undone, as for every failure that leaves its block.
  - If the function gives a `Result` itself that fits, that one is meant, and all failures go on (`[EFF-19]`). If a call can fail in only one way, a `?` in the place of its `Result` is a compile-time error, because it would pass nothing on.
- **[EFF-52]** **A `Result` in a `Result` that nobody sees:** If a function gives a `Result` itself, and its call can also fail, the call gives a `Result` in a `Result` (`[EFF-19]`), and the outer one is `Ok` even if the inner one is an `Err`. Mostly a `?` in a block is missing:
  ```ml
  let sent = within(limit) { send(mail) }       // warning: `Ok` also if `send` failed
  let sent = within(limit) { send(mail)? }      // one `Result`
  assert(sent.is_ok())
  ```
  The compiler SHALL warn about such a call where the code shows that nobody looks at the inner one: before `.is_ok()`, `.is_err()`, or `.err()`, for a parameter that takes a `Result` with any value, and in a `match` or `if let` that leaves the value in `Ok` out. If a `let` without a type gives it a name, this holds for the uses of the name, and there is no warning if one of them can see the inner one, as a pattern `Ok(Err(problem))`, a comparison with `==`, and `found?` do.
- **[EFF-60]** **A failure in a closure that gets a value:** A closure that gets a value and only makes a call that can fail has to say what happens to the failure: `?` ends all of it at the first one, and `attempt { ... }` keeps each. `items.map(save)` ends at the first failure. `items.map(fn(item) save(item))` looks the same, and would go on and put a `Result` for each item into the array, where nobody sees a failure. So it is a compile-time error:
  ```ml
  items.map(save)?                               // ends at the first failure
  items.map(fn(item) save(item)?)?               // the same
  items.map(fn(item) attempt { save(item)? })    // keeps each, as a `Result`
  ```
  - This holds also for a gap (`[EXP-11]`), as in `items.map(price(_, today))`, and for a block whose last line is such a call. If the function that gets the closure gives back what the closure gives, as `transaction` does, the `Result` is in plain sight (`[EFF-19]`), and there is no error.
  - A type that is written, as in `let all: Array[Result[Unit, String]] = ...`, says that a `Result` is meant.
  - A closure without parameters, and a block after a call, MAY give a `Result`: in `async.timeout(limit, fn() ask(address))`, whether the answer came in time and whether it is a failure are two questions about one piece of work. If nobody looks at the second one, that is a warning (`[EFF-52]`).
  - A closure that has to give `Unit` cannot drop a `Result` (`[EXP-45]`).
- **[EFF-49]** **`attempt`** in the prelude gives one `Result` for several calls:
  ```ml
  fn attempt[T, X, E](body: fn() -> T does (Fail[X], E)) -> Result[T, X] does E
  ```
  ```ml
  let saved = attempt {
    let order = read(path)?
    check(order)?
    save(order)?
  }
  ```
  - The first failure ends the block. One that the block raises in another way, as with `Fail.raise(error)`, is caught as well.
  - If the block passes on several kinds of `Fail`, the type that is expected decides which one is caught. The others are effects of the call of `attempt`, which therefore needs a `?`. A single call needs no `attempt` for this (`[EFF-50]`).
  - The block is one after a call (`[EXP-50]`), so `return`, `break`, `continue`, and `resume` cannot leave it. For those, handle the failure: `handle { ... } { Fail.raise(error) => ... }`.

## 6. Waiting
- **[EFF-20]** Code that waits says so with the standard effect `Async` from `std/async`. There are no `async` and `await` keywords: a function that waits is called like any other, and its row names `Async`.
- **[EFF-41]** **Timers:** `Async.sleep(duration)` waits for at least that long, and gives `Unit`. While a program waits, it uses no processor time. A `Duration` is a length of time, from `std/time`, such as `duration"250ms"` or `Duration.seconds(n)` (`[PRG-136]`).
  ```ml
  import std/async (Async)
  import std/time (Duration)

  fn retry[T, X](attempts: i32, action: fn() -> T does (Async, Fail[X])) -> T does (Async, Fail[X]) {
    match action() {
      Ok(value) => value
      Err(error) => if attempts <= 1 {
        Fail.raise(error)
      } else {
        Async.sleep(Duration.seconds(1))
        retry(attempts - 1, action)?
      }
    }
  }
  ```
- **[EFF-26]** On the JS target, a function whose effects include `Async` is compiled to a generator that the runtime continues, and a clause that answers with its value becomes a direct call. All other functions remain ordinary JS functions, so code that does not wait is no slower. None of this is visible in Asterion source: a function with a row variable, such as `map`, works with a function that waits and with one that does not.
- **[EFF-21]** **Scopes and tasks:** A task is code that runs while other code goes on. Tasks are started inside `async.scope(fn(s) ...)`, and the scope does not end until all of its tasks have ended or been cancelled. `std/async` has:
  ```ml
  fn scope[T, E](body: fn(local Scope[E]) -> T does (Async, E)) -> T does (Async, E)
  fn spawn[T, E](scope: local Scope[E], task: kept fn() -> T does (Async, E)) -> Task[T] does Async
  fn wait[T](task: Task[T]) -> T does Async
  fn cancel[T](task: Task[T]) -> Unit does Async
  ```
  - `spawn` starts a task and gives a `Task[T]`, and `wait` waits for its result. A task that gives nothing needs no `wait` and no `let _ =` (`[EXP-63]`).
  - `cancel` stops a task (`[EFF-36]`).
  - What is done with a value stands behind its dot: `s.spawn { ... }`, `task.wait()`, `lock.run { ... }`, `channel.send(value)`.
  - The result of `body` is the result of the scope, once all tasks have ended.
  - A task uses the handlers around `async.scope`, not those around the `spawn` call.
  - A scope needs the handler of `Async` that the runtime gives to `main`, or the one of `async.simulated`. Under a `handle` for `Async` that the program wrote, `async.scope`, `async.timeout`, `lock.run`, and `async.check` panic, because such a handler can only answer `sleep`.
  - Tasks run at the same time as each other and as `body` (`[EFF-32]`).
- **[EFF-22]** Tasks that outlive every scope do not exist. Work that should run as long as the program does belongs in a scope in `main`.
- **[EFF-32]** **Tasks run in parallel:** Tasks MAY run at the same time, on different processor cores, as they do in machine code. On JavaScript they take turns on one thread: a task runs until it waits, and then another one runs. A program SHALL NOT rely on either of these:
  - The order in which tasks make progress, except where `wait`, a channel, a `Lock`, or a publisher fixes it.
  - A task running alone between two of its waits. Another task can run between any two operations, also when neither waits: between `let n = Counter.get()` and `Counter.set(n + 1)`, another task can set the counter. One operation whose clause does both, as `Counter.add(1)`, cannot be split (`[EFF-33]`), and `lock.run` keeps several together (`[EFF-47]`).

  The compiler cannot check these two. What it checks, on every target, is that two tasks never use the same variable at the same time (`[EFF-31]`, `[EFF-33]`), so that a program that compiles for JavaScript is also safe where tasks run in parallel.
- **[EFF-31]** **What a task may use:** The function of a task SHALL NOT be `local`. A task therefore cannot use `mut` variables or `local` values from outside. Tasks share results by returning them.
  ```ml
  let mut total = 0
  async.scope(fn(s) {
    s.spawn(fn() { total += 1 })   // error: total is a mut variable from outside
  })
  ```
- **[EFF-33]** **Handlers that tasks share:** Tasks use the handlers around their scope (`[EFF-21]`), so a clause can run for several tasks at the same time. This rule is about a `handle` whose handled code **can run tasks**: an effect of that code that no handler inside it handles is `Async` or a row variable (`[EFF-08]`), and the `handle` does not handle `Async` itself. For each `mut` variable from outside the `handle` that one of its operation clauses uses, directly or through a closure that shares it (`[MODE-20]`):
  - The handled code SHALL NOT use that variable. It uses it where it names the variable, or a function value that may share it. The compiler decides this from the names in the code, without following values through calls, so a value may share the variable if it is:
    - a closure that names the variable;
    - a variable of function type whose value comes from code that names such a value;
    - a parameter of function type of a closure or clause that contains the `handle` and is inside the block of the variable, because the compiler cannot tell what is passed to it.

    A call counts as such a `handle` as well, if the function that it calls runs one of its arguments in a clause and another one, or the same one again, under the `handle` of that clause: `counting(fn() count += 1) { ... count ... }` is an error if the block can run tasks. The compiler follows the arguments through the functions that are called. It takes a function value or an operation that gets two functions for one that does this, and a function that does this with one argument alone cannot be used as a value. In a test and under `async.simulated`, such a call is fine, because tasks take turns there.

    The `return` clause and code after the `handle` MAY use the variable, because the tasks have ended there.
  - The handler deals with one operation at a time: while a clause has its **turn**, no other clause of the same `handle` runs. The turn begins when the clause begins, and ends when it ends or calls `resume`. It holds in the functions that the clause calls as well, because they may use the variable. While the task of the clause waits, for whatever it is and in whatever function, others have the turn, and the clause gets it again before it goes on. So a clause that reads the variable, waits, and then changes it can have another clause in between, on every target; `lock.run` keeps them together (`[EFF-47]`). A clause never holds its turn while it waits, so the turn alone never leaves tasks waiting for each other forever, and five clauses that wait at the same time take as long as one.
  - A handler whose clauses use no `mut` variable from outside, no function that may share one, and no value whose type is a type parameter, which can be such a function, has no turn: its clauses MAY run at the same time.
  ```ml
  let mut count = 0
  handle async.scope(fn(s) {
    s.spawn(fn() { Counter.inc() })
    s.spawn(fn() { Counter.inc() })
    count                                 // error: a clause changes count while tasks run
  }) {
    Counter.inc() => count += 1
    return _ => count                     // fine: the tasks have ended
  }
  ```
  On JavaScript a clause runs alone until it waits, so the turn costs nothing there. In machine code it is a lock.
- **[EFF-58]** **Tasks and code after `resume`:** A task cannot use a handler that goes on after `resume`, because that handler waits in the middle of one task until the handled code ends. If a clause of a `handle` does something after `resume`, it is a compile-time error when code uses one of the effects of that `handle` in the block of `async.scope`, in a task, or in the block of `async.timeout`, or in a function that runs its code there, such as `async.map` and `http.serve`, and that scope is under the `handle`. This holds on every target.
  - The compiler follows the calls: a function that uses the effect in a task is found, and so is one that gets the code as a parameter and calls it under such a `handle`. A function value whose code it cannot follow, such as a field of a record, counts as one that runs tasks if `Async` is among its effects.
  - Code that only waits uses the handler like all other code. So does code that handles `Async` itself under the `handle`, as `async.simulated` does: it runs its tasks where they can reach the handler.
  ```ml
  handle async.scope(fn(s) { s.spawn(fn() { Ask.ask(1) }) }) {   // error: a task uses `Ask`
    Ask.ask(n) => {
      let result = resume(n * 2)
      print_line("asked ${n}")
      result
    }
  }
  ```
  The `handle` can be inside of the function of the task, or a clause can answer with its value and keep what it collects in a `mut` variable (`[EFF-33]`).
- **[EFF-35]** **When a task fails:** If a task raises a `Fail` that is handled outside of the scope, or panics, every other task of the scope is cancelled. Once all of them have run their pending `defer` expressions, the failure goes on from `async.scope` as if the scope had raised it. If several tasks fail, the first failure is the one that goes on. A panic in a `defer` of a task that is being cancelled goes on in place of a `Fail`, because a panic is never dropped. To keep the failure of one task from the others, handle it inside the task, or let the task give the `Result`.
  - A panic goes on like this from scope to scope, up to the request that `http.serve` answers with the code (`[PRG-100]`), or to the end of the program. It ends the program only after the other tasks of each of them have run their pending `defer` expressions. The task that panicked and the code that waits for one of these scopes do not run theirs (`[MODE-26]`), and their locks (`[EFF-47]`) and turns (`[EFF-33]`) are free again.
  - The program ends at the latest 5 seconds after the panic, because a `defer` can wait forever, and a task that calculates without an operation of `Async` cannot be stopped (`[EFF-36]`). What did not run by then never runs. On JavaScript a task that calculates also holds up this end, as it holds up every other task there.
  - Only the message of the first panic is written. It MAY be written before or after the `defer` expressions run.
- **[EFF-36]** **When cancelling takes effect:** A task that waits is cancelled at once. Only one that waits for a change of a file stops when that is done (`[PRG-13]`). A task that runs is cancelled at its next operation of `Async`. A long calculation can call `async.check()` to allow it. Cancelling a task stops it as `stop` in a clause stops code (`[EFF-13]`): its pending `defer` expressions run, last one first, and `[EXP-36]` still protects them. A task that is cancelled while it runs such an expression stops where that ends.
  - A task that waits for something from outside of the program, and gets it in the moment in which it is cancelled, goes on with it to its next operation of `Async`. So bytes that came over a connection, a message, a line of the input, or a part of a file are not lost to a program that stops waiting now and then.
  - `task.cancel()` cancels one task, and the others of its scope go on. It does not wait for the `defer` expressions of the task, and does nothing to a task that ended.
  - A task that failed or was cancelled has no result, so `wait` for it is a panic, before and after. This says nothing about the tasks of one scope when one of them fails: those that wait for it are cancelled with it (`[EFF-35]`). It is for a task that `cancel` stopped, and for one of another scope, whose `Task` came through a channel: nobody stops the task that waits for it, so without the panic it would end and nobody would learn why. A program that cancels both a task and the one that waits for it cancels the one that waits first: in the other order, that one can panic before it is cancelled, which `async.simulated` does not show.
- **[EFF-46]** **Time limits:** `async.timeout(within, body)` gives `Some(result)`, or cancels `body` and gives `None` when the time is up:
  ```ml
  fn timeout[T, E](within: Duration, body: fn() -> T does (Async, E)) -> Option[T] does (Async, E)
  ```
  - `body` stops as every cancelled task does (`[EFF-36]`), and so do the tasks of its scopes. `timeout` gives `None` only after all of their `defer` expressions have run, so what `body` had is free again: its locks, its places in a line, its files and connections. If these expressions wait, `timeout` takes longer than `within`.
  - What `body` did until then stays done, such as a message that it sent. What is on its way to another program, such as a statement to a database or a command to Redis, can still arrive, also after one that this program sends next, because that one goes over another connection. Where the order matters, the change says what it follows, as an `update ... where version = 7` or a number of `locks.alone` does (`[PRG-257]`). Code that must be done as a whole belongs into a transaction, or behind the limit.
  - If `body` ends at the same moment as the time, the limit comes first. A `body` that only calculates is not stopped (`[EFF-36]`). If it goes on after the time is up and ends without another operation of `Async`, `timeout` gives its result, so a value that it took out of a channel, or bytes that it read, are not lost.
  - A failure of `body` goes on. If the limits of two calls inside of each other end at the same moment, the outer one counts.
  - Everywhere in the library, the time that something may take is a parameter with the name `within`.
- **[EFF-24]** **Tests:** A test handles all of its effects itself, but for `Fail` and `Test` (`[MOD-23]`). `async.simulated(body)` runs code that waits inside of one: tasks take turns in a fixed order, the one that was started first goes first, and `sleep` takes no time, because the clock of the simulation jumps to the next timer. Two runs of the same test therefore do the same. Tasks never run at the same time there, so a test sees one of the orders that `[EFF-32]` allows, always the same one. A task that is woken, by a timer, a task that ended, a lock, or a channel, joins the end of the line of tasks that are ready, so tasks that become ready at the same moment run in the order in which they were woken: first in, first out. Timers that are due at the same moment wake their tasks in the order in which they were set. If no task of a scope waited, the code after the scope goes on at once, before the tasks that are ready.
  ```ml
  fn simulated[T, E](start: Time = epoch, body: fn() -> T does (Async, Clock, E)) -> T does E
  ```
  - `body` gets the time as well: `Clock.now()` is `start` when it begins, and the time that everything has slept later. Without `start`, that is `async.epoch`, the start of 1970. `Clock.elapsed()` counts the same time from 0, and `Clock.zone()` is UTC. So a test of code that waits and looks at the clock sees one time.
- **[EFF-47]** **One task at a time:** Other tasks can run between any two operations of a task (`[EFF-32]`), so two tasks that read something, wait, and then write it can undo each other's work. A `Lock` lets only one task at a time run a piece of code, or only a few:
  ```ml
  fn new(at_most: usize = 1) -> Lock does Async
  fn run[T, E](lock: Lock, body: fn() -> T does (Async, E)) -> T does (Async, E)
  fn run_now[T, E](lock: Lock, body: fn() -> T does (Async, E)) -> Option[T] does (Async, E)
  ```
  ```ml
  let saving = Lock.new()
  // ...
  saving.run {
    let notes = load()          // waits for the file
    save(notes.push(note))      // no other task is between the two
  }
  ```
  - `Lock.new(at_most: 5)` has places for five tasks, as for a service that takes no more requests at the same time. `at_most` of 0 is a panic.
  - `run` waits until the lock has a place, runs `body`, and gives its result. Tasks get their turn in the order in which they came.
  - `run_now` gives `None` if there is no place at this moment, and does not wait for one.
  - The place is free again however `body` ends: with a result, a failure, a panic that a scope passes on, or by being cancelled. A task that is cancelled while it waits for its turn does not get it.
  - A task has at most one place of a lock. Calling `run` or `run_now` with a lock inside of `body` of the same lock could wait forever, and is a panic that says so, also inside of an `async.scope` or `async.timeout` there. A task that `body` starts with `spawn` is another one.
  - A `Lock` is an ordinary value: it can be kept, and used by tasks. It works under `async.simulated` in the same way.

- **[EFF-23]** **Channels:** Tasks send each other values through a `Channel[T]`. A channel is made for a scope, with a capacity: the number of values that can wait in it.
  ```ml
  fn channel[T, E](scope: local Scope[E], capacity: usize) -> Channel[T] does Async
  fn send[T](channel: Channel[T], value: T) -> Unit does (Async, Fail[Closed])
  fn receive[T](channel: Channel[T]) -> Option[T] does Async
  fn close[T](channel: Channel[T]) -> Unit does Async
  fn send_now[T](channel: Channel[T], value: T) -> Bool does Async
  fn stream[T, E](channel: Channel[T]) -> Stream[T, (Async, E)]
  ```
  ```ml
  fn total(count: i32) -> i32 does Async {
    async.scope(fn(s) {
      let numbers: Channel[i32] = s.channel(8)
      s.spawn(fn() {
        defer numbers.close()
        let _ = attempt { for n in 1..=count { numbers.send(n)? } }
      })
      let mut sum = 0
      for n in numbers { sum += n }
      sum
    })
  }
  ```
  - `send` puts the value into the channel. While the channel holds `capacity` values, it waits until a task takes one. `receive` gives `Some` with the oldest value, and waits while the channel is empty. Values come out in the order in which they went in, and each one goes to one receiver.
  - Tasks that wait on the same channel get their turn in the order in which they began to wait: the receiver that waits longest gets the next value, and the sender that waits longest puts its value in next.
  - `send_now` puts the value into the channel when a receiver waits or the channel has room, and gives `true`. It never waits: when the channel is full or closed, it gives `false` and sends nothing. So a task can hand on a value without being held up by a receiver that is slow.
  - `close` ends the channel. Afterwards, `send` raises `Closed` and sends nothing, and `receive` gives the values that are still in the channel and then `None`. Senders that wait when the channel is closed raise `Closed` too, and receivers that wait get `None`. Closing a channel that is closed does nothing.
  - When the scope of a channel ends, the channel is closed, and the values still in it are dropped. A channel can leave its scope as a value, but nobody waits on it afterwards.
  - A capacity of 0 is a panic.
  - A value that is sent is an ordinary value (`[MODE-05]`): a `local` value, or a closure that uses a `mut` variable from outside (`[MODE-20]`), cannot be sent. Values do not change (`[EXP-07]`), so the receiver gets the value as it was sent, whatever the sender does afterwards.
  - Cancelling (`[EFF-36]`) a task that waits in `send` or `receive` takes it out of the line, and a `send` that is cancelled while it waits sends nothing. If a value was given to a waiting `receive` and its task is cancelled before it runs again, the value goes back to the front of the channel. So no value is lost or given twice, also when `async.timeout` ends a `receive`. A `send` whose value was taken has sent it, even if its task is cancelled before it runs again.
  - `channel.stream()` gives the values as a `Stream` (`[PRG-120]`), which ends when the channel is closed and empty, and closes the channel when it is closed. `for value in channel` goes through it (`[EXP-60]`). So a `break` closes the channel, and a task that sends learns with `Closed` that nobody wants more. A program that goes on with the channel afterwards uses `while let Some(value) = channel.receive()`. Nothing waits on several channels at once: several senders can share one channel instead.
  - `Channel` and `Closed` are in `std/async`, and the functions are functions of the library with `Async`. They work under `async.simulated` in the same way.
- **[EFF-48]** **Publishers:** A `Publisher[T]` hands each value to every task that subscribed, each through a channel of its own, as a service tells every page that is open about a change:
  ```ml
  fn publisher[T, E](scope: local Scope[E]) -> Publisher[T] does Async
  fn subscribe[T](publisher: Publisher[T], capacity: usize) -> Channel[T] does Async
  fn publish[T](publisher: Publisher[T], value: T) -> Unit does Async
  fn subscribers[T](publisher: Publisher[T]) -> usize does Async
  ```
  ```ml
  async.scope(fn(s) {
    let news: Publisher[String] = s.publisher()
    let mine = news.subscribe(16)
    news.publish("hello")
    assert(mine.receive() == Some("hello"))
  })
  ```
  - `subscribe` makes a channel with the capacity, for the scope of the publisher, that gets every value published from then on. Closing the channel ends the subscription at once: the subscriber leaves the publisher, and nothing of it stays in the publisher or in its scope. When the scope of the publisher ends, the channels of its subscribers are closed, as the channels of a scope are.
  - `publish` puts the value into the channel of each subscriber with `send_now`, in the order in which they subscribed, and never waits. One `publish` reaches every subscriber before another `publish` of the same publisher reaches any, so all subscribers get the values in the same order, also when tasks publish at the same time (`[EFF-32]`). A subscriber whose channel is full is dropped: its channel is closed, so that subscriber gets the values in it and then `None`, and knows that it missed a value. So one slow subscriber cannot hold up the publisher or the others.
  - `subscribers` gives the number of subscribers whose channels are open.
  - A `Publisher` is an ordinary value, as a `Lock` is. It is in `std/async`, its functions are functions of the library with `Async`, and they work under `async.simulated` in the same way.
- **[EFF-43]** **Waiting forever:** If every task waits, and nothing can wake one, the program panics with a list of what each task waits for. Nothing can wake a task when no timer is set and nothing from outside is awaited, such as a request, a connection, or a promise of foreign code. Under `async.simulated`, that is when no task is ready and no timer is left.
  ```text
  `async.simulated` is stuck: every task waits, and nothing can wake one
    the body of `async.simulated` waits to receive from channel 1
      src/shop.ast:31 in shop.orders
    task 1 waits to send to channel 2, which is full
      src/shop.ast:12 in shop.fill
      src/shop.ast:29 in a function in shop.orders
    src/shop.ast:40 in test "orders are filled"
  ```
  - The first task is `main`, or the body of `async.simulated`. The tasks of `spawn` are `task 1`, `task 2`, and so on, in the order in which they were started. The body of `async.scope` and of `async.timeout` is the task that called it. Channels are numbered in the order in which they were made.
  - A task that waits for its scope has no line, because the tasks of the scope have one.
  - The calls of each task (`[MODE-42]`) come after its line. Those that all of them have are at the end, once. JavaScript does not keep the calls of code that waits, so there the message has none.
  - A program that waits for something from outside is not stopped, because it can still be woken.
- **[EFF-54]** **A failure without a value:** `Fail[Never]` is no failure, because there is no value that anybody could raise. A call whose effects name it gives its value and not a `Result`, needs no `?`, and the code around it does not have to say it. So a type or a function that says what can go wrong also works where nothing can:
  ```ml
  let prices: Cache[String, Decimal, Never] = Cache.new(most: 1000, lives: Duration.minutes(1))
  let price = prices.get("tea") { calculate("tea") }     // a `Decimal`: nothing can fail
  ```
  - This holds if the type is `Never` when the call is checked. A type parameter that nothing else decides is still the mistake of `[EFF-06]`: `ask { 3 }` passes on a failure that `{ 3 }` does not have.
- **[EFF-55]** **Several things at once:** `std/async` has four functions that start tasks and wait for them. Each has a scope of its own, so a failure cancels the rest and goes on (`[EFF-35]`), and a function that gives a `Result` keeps its failure from the others.
  ```ml
  fn map[A, B, E](items: Array[A], parallel: usize, change: kept fn(A) -> B does (Async, E)) -> Array[B] does (Async, E)
  fn each[T, E](items: Stream[T, E], parallel: usize, each: kept fn(T) -> Unit does (Async, E)) -> Unit does (Async, E)
  fn both[A, B, E](one: kept fn() -> A does (Async, E), other: kept fn() -> B does (Async, E)) -> (A, B) does (Async, E)
  fn first[T, E](bodies: Array[fn() -> T does (Async, E)]) -> T does (Async, E)
  ```
  - `map` gives `change` of each item, in the order of the items, with at most `parallel` of them running at the same time. `parallel` of 0 is a panic:
    ```ml
    with address = async.map(addresses, parallel: 8)
    http.get(address)?
    ```
  - `each` runs a function for every item of a stream, which may have no end, with at most `parallel` of them running at the same time. It SHALL ask the stream for the next item only when one can begin, so an item that is taken from a queue is not held while others run. When the stream ends, it waits for those that run. A failure of one also closes the stream. `parallel` of 0 is a panic.
  - `both` runs two functions at the same time, whose results can have different types.
  - `first` runs all bodies, gives the result of the one that ends first, and cancels the others at once: one that would fail a moment later does not. An array without a body is a panic. Another body can have ended as well before it is cancelled, and its result is lost. So `first` does not receive from the first of several channels that has a value: it would lose one of two values that come at the same time. Tasks that have different things to say send them to one channel, whose type is a sum type.
- **[EFF-56]** **A question to a task:** `inbox.ask(question)` sends a question to the task that reads the channel `inbox`, and waits for its answer. `question` gets a channel for the answer and makes the message from it:
  ```ml
  fn ask[M, T](inbox: Channel[M], question: fn(Channel[T]) -> M) -> Option[T] does Async
  ```
  ```ml
  type Question = | Balance { account: String, answer: Channel[Decimal] }

  let balance = inbox.ask(fn(answer) Balance { account: "ada", answer })
  ```
  - It gives `None` if `inbox` is closed, or if the scope of `inbox` ends before the answer came: then nobody is left who could answer. While that scope goes on, its tasks have to answer every question, also those that are still in `inbox` when it is closed. An answer that nobody waits for any more, because `ask` was cancelled, does nothing.
- **[EFF-57]** **Waits that differ by chance:** `async.sleep_about(duration)` waits for between half of `duration` and all of it, so that programs that lost the same service do not come back at the same moment. Where a test handles `Async`, and under `async.simulated`, it waits for all of it, so that a test can say how long something takes.
