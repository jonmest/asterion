# 05 — Modes: `local`

A `local` value may be used, but not kept. Ordinary code does not need this word.

## 1. Basics
- **[MODE-01]** **The two modes:** A value is either ordinary or `local`. A mode does not change what a value is; it only restricts what may be done with it.
- **[MODE-02]** Without an annotation, a value is ordinary. Functions passed as arguments are the exception: they are `local` (`[MODE-41]`).
- **[MODE-03]** Modes are checked when the program is compiled. They cost nothing at run time.
- **[MODE-36]** **Where modes are written:** `local` is written only on parameters, such as `tx: local Tx` or `local self`. The variables and closures that hold a `local` value need no annotation.

## 2. `local`: May Not Be Kept
- **[MODE-04]** A `local` value SHALL NOT be used after the block it belongs to has ended. For a parameter, that is the body of the function.
- **[MODE-05]** A `local` value MAY be used, put into a variable of the same block or one inside it, and passed to a parameter that is `local`. It SHALL NOT be:
  - returned, raised as an error, given to `resume` or `stop`, or the answer of an operation
  - put into a record, variant, tuple, list, or any other value
  - used where an ordinary value is expected, such as for a parameter of type `T`

  Comparing a `local` value, putting it into a text with `${...}`, and calculating with a `local` number only read it: `count + 1` and `"${count}"` are fine for `count: local i32`. The functions of the prelude traits `Eq`, `Ord`, `Display`, and `Debug` take their arguments `local`, so `Eq.eq(a, b)`, `a.compare(b)`, and `a.debug()` read them too. Arithmetic of another type is a call of a function that could give the value back, so `a + b` is an error for a `local` value of such a type.

  A tuple written directly as the value of `match`, or as the value of a `let` whose pattern is a tuple pattern, is not built: each of its parts is matched with its part of the pattern on its own, and a variable for a whole part that is `local` is `local` too. So `match (self, other) { ... }` and `let (Money(a), Money(b)) = (self, other)` are fine for `local` values. A pattern for the whole tuple, as `pair` in `match (a, b) { pair => ... }`, builds it, and so do passing the tuple, putting it into a variable first, and a tuple inside the tuple, as `(a, b)` in `match ((a, b), c)`: each of these is an error for a `local` part.

  A value of a number type (`i8`, `i16`, `i32`, `i64`, `u8`, `u16`, `u32`, `u64`, `usize`, `f32`, or `f64`), `Bool`, `Char`, or `Unit` is copied when it is passed or stored, so `local` says nothing about it: a `local` value of such a type can be passed, returned, stored, and captured like any other, and writing `local` on a parameter of such a type has no meaning. No other type is like this: a type parameter does not count, a `String` does not count, a record or variant does not count even if all of its fields have such types, and an `opaque` type such as `Duration` does not count, because its content is not the caller's business. A type alias counts as the type that it stands for, so an alias of one of these types is copied in the same way.
  A `for` loop MAY go through a `local` value when the type of the items is one of the collections that the library gives `Iter`: `Array`, `List`, `Queue`, `Map`, `Set`, `SortedMap`, `SortedSet`, or `Range`. In `for pat in items`, if `items` is `local` and its type is one of these, each variable that `pat` binds is `local` in the body, except for a variable of one of the copied types above. The body therefore cannot keep such an element, for example in a variable outside the loop, in a returned value, in a closure, or in another array or collection. An element that is itself a collection is `local` too, so a `for` loop over it follows the same rule for its elements. A `local` value of any other type that implements `Iter` MAY be the items as well: `start` and `next` do not keep it, and the elements are ordinary, because they are the results of calls (`[MODE-06]`). Only the items of a `for` that finds the next value with effects, a `Stream` or a `Channel` (`[EXP-60]`), SHALL NOT be `local`.
- **[MODE-06]** Because nothing contains a `local` value, anything read out of one is ordinary, and so is the result of every call. To protect what is inside, make the type `opaque` (`[MOD-14]`).
  ```ml
  // fn transaction[T, E](body: fn(local Tx) -> T does E) -> T does Db, E
  let order = transaction(fn(tx) tx.load(id))   // fine: the order is an ordinary value
  let saved = transaction(fn(tx) tx)            // error: tx would outlive the transaction
  let saved = transaction(fn(tx) Some(tx))      // error: an Option cannot hold it either
  ```
- **[MODE-41]** **Functions as arguments:** A parameter whose type is a function type is `local` without saying so. A function that keeps its argument writes `kept`:
  ```ml
  fn map[A, B, E](items: List[A], change: fn(A) -> B does E) -> List[B] does E
  fn button(text: String, on_click: kept fn() -> Unit) -> Button
  ```
  - This holds for the parameters of functions, effect operations, trait functions, and function types. An alias of a function type counts as a function type.
  - An alias MAY write `kept` before its function type, as in `type Handler[T] = kept fn(T) -> Unit does Action`. A parameter of the type of such an alias keeps its argument without the word, so a library gives a name to a function that is kept, and the signatures that use it read `on_added: Handler[NoteView]`. Elsewhere, as in a field or a result, the alias is the function type, and `kept` means nothing there. No other mode can be written in an alias, and `kept` only before a function type.
  - Function types elsewhere, such as in a field, a result, or `List[fn() -> Unit]`, are ordinary.
  - `kept` is written only before the function type of a parameter, and `local` never is.

## 3. What Fits Where
- **[MODE-17]** The less restricted value fits where the more restricted one is expected:
  - An ordinary value MAY be passed where a `local` one is expected.
  - A function that does not keep its argument MAY be passed where one that keeps it is expected.
  - None of these works the other way around.
  - A function of an implementation stands where the function of the trait is expected, so it SHALL NOT keep an argument that the trait does not keep. A parameter for which the implementation writes no mode has the mode of the same parameter in the trait: with `fn display(local self) -> String` in `Display`, `fn display(self) -> String` in an implementation has a `local` `self`, and its body is checked as such. Writing the same mode is allowed, and writing `kept` where the trait has a `local` parameter is an error.

## 4. Closures
- **[MODE-20]** A closure that uses a `local` value from outside is itself `local`, for as long as that value. A closure that uses a `mut` variable from outside shares that variable rather than copying it, so it is also `local` to the variable's block, and if the variable changes, the closure has an effect (`[EFF-59]`). To keep the current value instead, copy it first: `let now = total`.
- **[MODE-30]** Closures SHALL NOT refer to themselves or to each other in a circle. Top-level functions can.

## 5. Cleanup and `panic`
- **[MODE-25]** **Scoped helpers:** A library that offers something that needs cleanup, such as a database transaction, SHOULD offer a function that passes it as a `local` value, so it cannot be kept, and releases it with `defer` (`[EXP-32]`):
  ```ml
  fn transaction[T, E](body: fn(local Tx) -> T does E) -> T does Db, E {
    let tx = Db.begin()
    defer tx.rollback_if_open()
    let result = body(tx)
    tx.commit()
    result
  }
  ```
- **[MODE-26]** **`panic`:** A `panic` signals a bug and cannot be caught. It ends the whole program, per `[PRG-05]`, or, in the function that answers a request of `http.serve`, that request (`[PRG-100]`). No code of a program sees that other code of it panicked. Only a test can expect a panic, with `assert_panics` (`[MOD-30]`). When the program ends, pending `defer` expressions of the code that panics, and of the code that waits for it, do NOT run; those of other tasks do, per `[EFF-35]`. When only a request ends, all of its pending `defer` expressions run. When code outside of the standard library calls `panic(message)`, the message of the panic is followed by a line with the path of the file in its package and the line of the call. The same line follows the message of a panic that the program itself causes, with the place of the expression: an index that is not in the array, a division or a remainder by zero, and a result of a calculation that does not fit its type. And a function of the standard library that stops the program on behalf of its caller, such as `expect` of `Option` and `Result`, `slice`, `split`, `split_once`, and `replace` of text, and `between` and `text` of `std/system/random`, gives the line of the call in the code of the program. Code of the standard library gives no place, because its lines say nothing to the person who wrote the program.
- **[MODE-42]** **The calls of a panic:** When a panic ends the program (`[PRG-05]`) or a test (`[MOD-23]`), the message is followed by the calls that have not ended, the innermost first, so the person sees how the program got there:
  ```text
  panic: there is no element at position 4 in an array with 3 elements
    src/orders.ast:8 in a function in orders.total
    src/orders.ast:8 in orders.total
    src/orders.ast:4 in orders.each
    src/main.ast:20 in main
  ```
  - Each line has the path of a file in its package and a line in it, and then the function that the line is in: with the last part of the name of its module as others import it (`[MOD-34]`), `orders.total`, or with the name of the package for the module `lib`; `orders.Order.show` for a function of an implementation for the type `Order`; the name alone in the module `main`; and `test "it adds"` for a test. Code in a function without a name is `a function in orders.total`, and code in a clause of a `handle` is `a handler in orders.total`. The first line stands for the line of the place that `[MODE-26]` asks for.
  - Functions of the standard library are not in the list, for the reason in `[MODE-26]`. The function that calls them is, and so is a function of the program that they call.
  - The list of a panic in a task goes from the function of the task on to the call that waits for the task, such as `async.scope`, and to the calls around that one.
  - If the same calls, up to 8 of them, come three times or more directly after each other, they are listed once, and a line after them says how many times more they come: `... the same call 20 more times`, or `... the same 2 calls 19 more times`. A list with more than 60 lines has the first 40 and the last 20, and between them how many calls are left out. If the program ran out of stack (`[EXP-48]`), these numbers are `many`, because they only say how large the stack is.
  - A function that calls itself in tail position (`[EXP-30]`) does not come again for each call. A target MAY leave out calls that it cannot know: JavaScript lists them only on V8, which Node and Chrome use, and only as long as no other tool changes the file that the compiler wrote.
  - A panic that no code of the program causes has no list. If every task waits, the message has the calls of each task instead (`[EFF-43]`). `assert_panics` gives the message with its place and without the list (`[MOD-30]`).
  - Looking for the calls costs nothing before the panic. The program contains a table of the places of its code, which only a panic and `Inspect` (`[PRG-55]`) read.
