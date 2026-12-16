# 04 — Effects

## 1. Effect Declarations
- **[EFF-01]** An effect defines a named set of abstract operations:
  `effect Http { fn get(url: String) -> String }`
- **[EFF-02]** Effects MAY be parameterized by types (e.g., `effect Fail[E] { fn raise(err: E) -> Never }`, `effect State[S] { fn get() -> S; fn put(s: S) -> Unit }`).
- **[EFF-03]** Effect operations are invoked using qualified syntax (`Http.get(url)`); invoking an operation requires the corresponding effect to be present in the enclosing function's effect row. If the row contains several versions of the effect, such as `State[i32]` and `State[String]`, the argument and expected result types decide which one is meant; if they do not, it is a compile-time error.
- **[EFF-44]** **Operations that can fail:** An operation MAY declare `Fail` in its signature. No other effect is allowed there. The caller then needs `Fail[X]` in its own row and can handle the failure of that one call. In the handler's clause, `resume` takes a `Result`: `resume(Ok(value))` returns normally, and `resume(Err(error))` raises the error where the operation was called.
  ```ml
  effect Db { fn query(query: Query) -> Array[Row] / {Fail[DbError]} }
  ```
  Without this, a clause could only stop everything inside the handler. One failed query would then end a whole server.

## 2. Effect Rows & Purity
- **[EFF-04]** Every function type carries an effect row following `/`: `fn(A) -> B / {Eff1, Eff2}`.
- **[EFF-05]** Omitting `/ { ... }` denotes a **pure** function (empty effect row `/ {}`).
- **[EFF-06]** A pure function SHALL NOT invoke any effect operation, perform ambient I/O, or call an effectful function unless all of its effects are locally handled inside the function body.
  - A pure function always gives the same result for the same arguments, except that it MAY panic or run forever.
  - The compiler MAY reorder, share, or skip pure calls only if the program's effects and panics stay the same and happen in the same order.
- **[EFF-07]** Effect rows are unordered sets: `/ {Http, Clock}` is equivalent to `/ {Clock, Http}`, and duplicate effects collapse. Type arguments are part of an effect's identity: `Fail[i32]` and `Fail[String]` are different effects, and a row MAY contain both.

## 3. Effect Polymorphism
- **[EFF-08]** Higher-order functions MAY be polymorphic over an effect row variable `E`. A row is written either as `E` alone or as `{Eff1, Eff2 | E}`, meaning the named effects plus whatever effects `E` stands for:
  ```ml
  fn map[A, B, E](items: local List[A], f: local fn(local A) -> B / E) -> List[B] / E
  fn catch[T, X, E](f: local once fn() -> T / {Fail[X] | E}) -> Result[T, X] / E
  ```
  At most one row variable MAY appear in a row, and it SHALL come last, after `|`.
- **[EFF-09]** A function MAY be passed wherever a function with more effects is expected, because it simply does not use the extra ones. In particular, a pure function fits everywhere.
- **[EFF-10]** Effect row variables in local closures and function calls SHALL be inferred automatically by the type checker.
- **[EFF-37]** **Naming a set of effects:** `effect App = {Db, Clock, Log}` gives a row a name. In a row, `App` then stands for its members: `/ {App, Net}` means `/ {Db, Clock, Log, Net}`. Such a name cannot be handled or performed itself.
- **[EFF-38]** **Row parameters of types:** A type MAY have a row as a parameter, as in `type Job[E] = { run: fn() -> Unit / E }`. Each type parameter is either a type or a row, decided by how it is used; using it as both is a compile-time error. A row is passed in braces: `Job[{Net}]`.

## 4. Handlers & Continuations
- **[EFF-11]** A `handle` expression intercepts all operations of one or more effects within its body and removes those effects from the resulting effect row:
  ```ml
  handle expr {
    Eff.op(arg) => resume(value)
    return v    => v
  }
  ```
- **[EFF-12]** Inside a handler clause, `resume(val)` resumes the suspended computation from the operation site with `val` and evaluates to the final result of the handled block. The handler stays in place for the rest of the computation, so later operations reach it too. Operations performed by a clause itself go to the handlers further out.
- **[EFF-39]** A `handle` expression SHALL have exactly one clause for every operation of each effect it handles. A missing or repeated clause is a compile-time error.
- **[EFF-13]** A handler clause that finishes without calling `resume` **stops** the handled computation: the rest of that computation never runs, its pending `defer` expressions run per `[EXP-33]`, and the `handle` expression then returns the clause's value (e.g., converting `Fail.raise(e)` into `Err(e)`). Any operation MAY be stopped by its handler. An operation that returns `Never` can only be stopped; calling `resume` in its clause is a compile-time error.
- **[EFF-14]** Continuations are strictly **one-shot**: `resume` is a `once` function per `[MODE-21]`, so calling it more than once in the same handler invocation is a compile-time error. Multi-shot continuations are NOT supported. `resume` SHALL NOT leave its clause: it cannot be returned, stored, or used in a closure that outlives the clause.
- **[EFF-16]** A `handle` block MAY omit the `return v => v` clause; when omitted, the normal return value passes through unchanged.
- **[EFF-29]** **Handler clauses use up nothing from outside:** An operation clause runs once for every operation performed, and the `return` clause can run as well. A clause SHALL NOT use up a `once` function declared outside the `handle` expression.
- **[EFF-30]** **Which handler catches an operation:** An operation goes to the nearest enclosing handler for exactly its effect, including type arguments. A handler only catches effects that the type of its body names:
  - Effects hidden in a row variable `E` pass through the handler, even if `E` turns out to stand for the same effect. To catch an effect of a function parameter, name it in the parameter's type, as in `{Fail[X] | E}`.
  - A handler for an effect that the type of its body does not name is a compile-time error.
  - If the body has several versions of the effect, the clause says which one it catches: `Fail[i32].raise(code) => ...`.
  - A function uses the handlers around the place where it is called, not where it was created.
  ```ml
  fn attempt[T, E](f: local fn() -> T / E) -> Option[T] / E {
    handle Some(f()) { Fail.raise(_) => None }   // error: the body does not name Fail
  }
  fn attempt_code[T, E](f: local fn() -> T / {Fail[i32] | E}) -> Option[T] / E {
    handle Some(f()) { Fail.raise(_) => None }   // catches only the named Fail[i32]
  }
  ```

## 5. Failure & `Result` Interop
- **[EFF-17]** The standard prelude defines `effect Fail[E] { fn raise(err: E) -> Never }`.
- **[EFF-18]** `expr?`, where `expr` is a `Result[T, X]`, gives the value inside `Ok`, or calls `Fail.raise(error)` for an `Err`. This is its only meaning, also in functions that return a `Result`.
  - It requires `Fail[X]` in the effect row, with exactly the error type `X`. A row may list several, so errors need no conversion; use `map_err` to change one.
  - To do the same for an `Option`, use `option.or_fail(error)`.
- **[EFF-40]** **`Fail` or `Result`:** The standard library uses `Fail` for functions that can fail, and `Result` where a failure is kept as data: stored, sent, or collected. `Result.catch` converts in one direction and `?` in the other.
- **[EFF-19]** `Result.catch(|| expr)` handles `Fail[X]` locally and returns `Result[T, X]`, passing any other effects of `expr` through to the caller. Its signature is the `catch` example in `[EFF-08]`. If `expr` can raise several kinds of `Fail`, the expected result type decides which one is caught; if it is not known, the compiler asks for an annotation.
