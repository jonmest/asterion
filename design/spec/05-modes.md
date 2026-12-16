# 05 — Modes: Locality, Uniqueness & Call-Once Functions

## 1. Mode Axes & Defaults
- **[MODE-01]** Modes qualify bindings, parameters, and return values without splitting the type hierarchy:
  - **Locality:** `global` (default) vs. `local`
  - **Uniqueness:** `aliased` (default) vs. `unique`
  - **Call count** (function values only): callable any number of times (default) vs. `once`
- **[MODE-02]** Unannotated bindings and parameters default to `(global, aliased)`, and unannotated function types may be called any number of times. Everyday application code requires zero mode annotations.
- **[MODE-03]** Modes are checked statically at compile time and carry zero runtime representation overhead.
- **[MODE-36]** **Where modes are written:** Modes can be written on parameters, results, and the types of variables. `unique` and `once` can also be written on fields, variant payloads, and type arguments; `local` cannot, because a container is `local` as a whole. A `unique` field can be moved out only if the record that holds it is itself `unique`.

## 2. Locality (`local`)
- **[MODE-04]** A `local` value SHALL NOT escape the lexical region (stack frame or block) in which it is allocated.
- **[MODE-05]** A `local` value SHALL NOT be returned from its defining region, stored in a `global` record/ADT/cell, captured by a `global` closure, or sent across a `Channel`. It MAY be stored in a variable or a `local` container only if the value's block lasts at least as long as that variable or container. Anything taken out of a `local` container is `local` to the same block.
- **[MODE-06]** A `local` value MAY be passed to functions whose parameter is annotated `local`; the callee is guaranteed not to retain a reference after returning, except in its return value. A function MAY return a value that holds its `local` arguments if its return type is marked `local`:
  ```ml
  fn push[once T](queue: local Queue[T], item: local T) -> local Queue[T]
  ```
  - At each call, the result may live as long as the shortest-lived `local` argument. If no argument was `local`, the result is an ordinary value, so one `push` serves both cases.
  - A function still SHALL NOT return `local` values from its own block.
- **[MODE-07]** On native targets, `local` allocations MAY be placed directly on the call stack (or region arena) with deterministic frame-exit deallocation.

## 3. Uniqueness (`unique`)
- **[MODE-08]** A `unique` value guarantees that the current binding holds the sole live reference to that value at runtime.
- **[MODE-09]** Using a `unique` binding by value consumes it, unless it is only borrowed per `[MODE-33]`; any subsequent use of the same binding in the same control-flow path is a compile-time error. Assigning a new value to a consumed `mut` binding makes it usable again.
- **[MODE-10]** A `mut` variable holding a `unique` value is changed in place by assignment (`[EXP-07]`), and `{ value with ... }` reuses its memory on native targets.
- **[MODE-38]** **`unique` by inference:** A local variable without a mode annotation is treated as `unique` from the moment it receives a new value, such as a literal or a `unique` result, until the value is shared. This only makes changes cheaper; it never causes an error. The compiler SHALL warn when an assignment to an element inside a loop has to copy the whole array.
- **[MODE-11]** A `unique` value MAY be silently dropped (affine semantics) if not consumed before scope exit or early return.
- **[MODE-33]** **Borrowing:** Some uses of a `unique` binding only read it. They do not consume it, and it stays `unique` afterwards:
  - Passing it to a parameter marked `local`. For the length of the call, neither the called function nor any other argument may change or consume it.
  - Reading a field or element. An ordinary field gives an ordinary value. A field whose type is `unique` is borrowed in the same way.
  ```ml
  // len takes `local Array[T]`, and sort takes `unique Array[T]`
  let n = numbers.len()         // borrows: numbers is still usable
  let sorted = numbers.sort()   // consumes numbers
  ```
- **[MODE-34]** **Borrows that last longer:** If a call returns a `local` value that may hold the borrowed value (`[MODE-06]`), such as a `Slice`, the original SHALL NOT be changed or consumed until the block of the variable holding the result ends. Without a variable, the borrow ends with the statement. A part of the result whose declared type is just a type parameter, as in `fn first[T](items: local Array[T]) -> local Option[T]`, is an element rather than the borrowed value; it is an ordinary value unless `T` is itself `unique`.
- **[MODE-35]** **Borrowing in closures:** A closure that only borrows a captured `unique` value is `local`, not `once`, and the value SHALL NOT be consumed until the closure's block ends. Where a closure that is not `local` is required, as for `spawn`, the value moves into the closure when the closure is created.
- **[MODE-37]** **Matching:** `match` on a `unique` value follows `[MODE-33]`: testing it and binding its ordinary parts only borrows it. A pattern that binds a `unique` or `once` part takes that part out and consumes the whole value. This happens only once the arm is chosen, so a guard that fails leaves the value untouched for the next arm; the guard itself can only borrow such parts.
- **[MODE-39]** **Copying out:** `copy(value)` makes an ordinary copy of a `local` value, for code that needs to keep it. The type SHALL NOT contain functions or `unique` parts.

## 4. Linearity (Withdrawn)
`linear` is not part of v1. Resources that need cleanup use `defer` and scoped helpers per `[MODE-25]`. The rule IDs below are retired and SHALL NOT be reused.
- **[MODE-12]** *Withdrawn with `linear`.*
- **[MODE-13]** *Withdrawn with `linear`.*
- **[MODE-14]** *Withdrawn with `linear`.*
- **[MODE-15]** *Withdrawn with `linear`.*
- **[MODE-16]** *Withdrawn with `linear`.*

## 5. Subtyping & Mode Crossing
- **[MODE-17]** Mode subtyping permits safe weakening:
  - `global` <: `local` (a heap value can be passed where a `local` parameter is expected).
  - `unique` <: `aliased` (a unique value can be consumed and frozen into a shared immutable value). This SHALL NOT remove a `once` restriction.
  - An ordinary function MAY be passed where a `once` function is expected. A `once` function SHALL NOT be used where an ordinary function is expected.
- **[MODE-18]** **Mode crossing:** Pure, immutable primitive scalar types (`i8`–`i64`, `u8`–`u64`, `usize`, `f32`, `f64`, `Bool`, `Char`, `Unit`) and `unboxed` records containing only mode-crossing fields cross `local` and `unique` boundaries freely (copied by value).
- **[MODE-19]** *Withdrawn with `linear`.*

## 6. Closures & Higher-Order Functions
- **[MODE-20]** A closure that captures a `local` binding is itself `local` and SHALL NOT escape the captured binding's region. A closure that uses a `mut` variable from outside shares that variable rather than copying it, so it is also `local` to the variable's block. To keep the current value instead, copy it first: `let now = total`.
- **[MODE-21]** **Call-once functions:** A closure that consumes a captured `unique` value, or calls or passes on a captured `once` function, is itself `once`: it SHALL be called at most once.
  - The compiler infers this for closures. It is written only in types, e.g. `fn run(f: once fn() -> Unit)`.
  - Calling, passing, or storing a `once` function uses it up; any later use of the same binding is a compile-time error, as in `[MODE-09]`.
  - A value that contains a `once` function follows the same rule, so it cannot be shared to get a second call.
  ```ml
  let send = || consume(buffer)   // buffer is unique, so send is once
  send()
  send()                          // error: send was already used
  ```
- **[MODE-22]** Standard higher-order functions (e.g., `Option.map`, `Result.map`) that do not keep their callback SHALL accept it as `local`, so callbacks may use `local` values and `mut` variables and do not force heap allocation.
- **[MODE-40]** **`local` in callbacks:** In a signature such as `fn each[T, E](items: local List[T], f: local fn(local T) -> Unit / E) -> Unit / E`, the callback receives elements of `items`. They are `local` only if `items` is. Called with an ordinary list, the callback receives ordinary values. For a borrowed `unique` argument, `[MODE-34]` decides in the same way. In general:
  - If the type of the callback's parameter is just a type parameter, such as `T`, its `local` applies only if another argument of the call is `local`. The function cannot make a `T` itself, so the value must come from its arguments. Callbacks count for this only if they return a `local` value.
  - If it is any other type, its `local` always applies, because the function may have made the value itself:
  ```ml
  // fn transaction[T, E](body: local once fn(local Tx) -> T / E) -> T / {Db | E}
  let order = transaction(|tx| tx.load(id))   // fine
  let kept = transaction(|tx| tx)             // error: tx is local to the transaction
  ```
- **[MODE-32]** **Containers of `once` values:** A type parameter accepts types that contain `once` functions only if it is written `[once T]`. The body is then checked as if every `T` can be used only once, so it cannot copy one. `Option`, `Result`, and the standard containers SHALL be declared this way.

## 7. Resource Cleanup & `panic`
- **[MODE-23]** *Withdrawn with `linear`.*
- **[MODE-24]** *Withdrawn with `linear`.*
- **[MODE-25]** **Scoped resource helpers:** Libraries that expose resources needing cleanup (e.g., database transactions, file handles) SHOULD provide a scoped helper that passes the resource as a `local` value, so it cannot outlive the helper, and releases it with `defer` per `[EXP-32]`:
  ```ml
  fn transaction[T, E](body: local once fn(local Tx) -> T / E) -> T / {Db | E} {
    let tx = Db.begin()
    defer tx.rollback_if_open()
    let result = body(tx)
    tx.commit()
    result
  }
  ```
- **[MODE-26]** **`panic`:** A `panic` signals a bug and cannot be caught. A panic in any task ends the whole program, per `[PRG-05]`. Pending `defer` expressions are NOT guaranteed to run.

## 8. Concurrency & Target Semantics
- **[MODE-27]** Values sent across a `Channel[T]` SHALL be `global` and either immutable (`aliased`) or transferred by `unique` ownership; a `once` function is transferred the same way; sending a `local` value across a channel is a compile-time error.
- **[MODE-28]** On the JS target, `local`, `unique`, and `once` are statically enforced identically to native targets, then erased to standard JS values at codegen (preserving identical compile-time guarantees across both targets).

## 9. Reference Cycles & Graph Representation
- **[MODE-29]** **No Reference Cycles:** Values are immutable or have a single owner, and closures that share a `mut` variable cannot be stored beyond its block (`[MODE-20]`), so values SHALL NOT form reference cycles on the heap. Channels are the one exception, since a channel can be sent through itself; emptying them when their scope exits (`[EFF-23]`) breaks such cycles.
- **[MODE-30]** **Closure Acyclicity:** Top-level `fn` definitions compile to static code pointers and cannot form closure cycles; local mutually recursive closures are NOT permitted in v1 (closures SHALL NOT form strong reference cycles).
- **[MODE-31]** **Cyclic Graphs:** Cyclic graph structures SHALL be represented via arena/index-based patterns (e.g., `unique Array[Node]` with an opaque `NodeId`) or adjacency maps rather than cyclic pointers.
