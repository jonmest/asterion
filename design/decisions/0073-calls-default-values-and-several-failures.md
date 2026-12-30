# 0073 — Calls, Default Values, and Several Failures

**Date:** 2026-12-23

**Changed later:** a first argument needs its name like every other one if its parameter has a default value (0101).

**Status:** Accepted. It adds to decisions 0071 and 0024.

The new form of the library needs a few things from the language: functions of a module that do not get in the way after a dot, default values such as five seconds, and routes that can fail in several ways. Decision 0071 left one place that nobody could read at first sight.

## 1. Looking at one of several failures
`orders.place` fails with an `OrderError`, which the service answers, or with a `DatabaseError`, which is a 500. We tried these forms on `examples/orders_database`, `examples/projects_board`, and the four such places in the library.

**A. A block of `attempt`,** as it was. `attempt` catches one failure, and the `?` after it is for the others. Nobody saw this without an explanation, and the two `?` mean different things.
```ml
let placed: Result[i64, OrderError] = attempt { orders.place(customer, order)? }?
resume(attempt { sign_up(name, password)? }?)
```

**B. `?` passes on what the place does not ask for.** Chosen (`[EFF-50]`).
```ml
let placed: Result[i64, OrderError] = orders.place(customer, order)?
resume(sign_up(name, password)?)
```

**C. A `handle` that names the failure.** It works today and says everything. It is longer, the program needs `Fail[...].raise`, which most never write otherwise, and the value cannot be used as a `Result`. It is right where every failure gets an answer of its own, as in `std/http/route`.
```ml
let id = handle orders.place(customer, order)? { Fail[OrderError].raise(problem) => http.refuse(409, text(problem)) }
```

**D. The function gives the expected failure as a value:** `fn place(...) -> Result[i64, OrderError] does Fail[DatabaseError]`. Then `orders.place(customer, order)?` is form B without a new rule. But `place` runs in a transaction, which is undone only if a failure leaves it, and `[EFF-40]` would have to say which failures belong where. A caller who passes both on would write `??`.

**What others do.** Rust has form D: `let placed: Result<i64, OrderError> = place(order)?;` is what a person writes there for a nested `Result`, so B is a line that they can already read. Its usual way, one `enum` with `From` for each part, hides a conversion in every `?`, which 0071 did not want. In Zig, errors of all functions are one set, and `catch |err| switch (err) { error.NoLines => ..., else => |e| return e }` is short because an error has no fields. Swift has one typed error or `any Error`, and with the second the compiler no longer says which. Gleam makes one type by hand with `map_error`. In Roc and with the polymorphic variants of OCaml, the errors add up to one open type, and a `when` takes some of them and leaves the rest. That is the nicest of all to use, but it needs types without a declaration, and here every sum type has a name.

**Why B.** The type of what one wants to look at is there already in every real place: for the `let` one wrote it before, and in `resume` the operation says it. The `?` keeps its one meaning: something may leave here. The call before it ends with the failure as it always did, so a transaction is undone.

**Its cost.** What `f()?` gives depends on the type that is needed there. This never happens in silence: without the type, the value is no `Result`, and what follows does not compile. The messages lead to the form: `match place(order)`, `place(order)?.map_err(...)`, and a missing `Fail` in the signature each show the line to write.

## 2. A function that takes several failures
The first idea was: failures that nothing tells apart go to the type parameters in their order. A row has no order (`[EFF-07]`), and the one of a closure is not even written, so nobody could say which failure is `X`. If it mattered, a new line in a route would exchange them.

**If nothing in the signature tells the type parameters apart, it does not matter, and nobody is asked** (`[EFF-51]`). If something does, as in `-> Result[Result[T, X], Y]`, it stays an error. The functions of `std/http/route` take three kinds besides `Refusal`. We did not look for a way to take any number of them: that needs a bound on a row, such as "every failure in `E` has a `Display`", and three are enough for a route that uses files, a database, and another service. More are an error at the route, which says so.

## 3. Default values
Every default value that the new signatures of the library need is one word or one text: `None`, `[]`, `20`, `Lax`, `duration"30s"`. **So this is the rule** (`[EXP-65]`), and a signature stays readable by itself. Everything else gets a name with a top-level `let`, which may be any pure code, and the name is the default value.

- *Any pure expression* would have been the shortest rule, because a top-level `let` can be one. Then a signature could have a record of five lines in it, and the documentation, the messages, and the editor would show it everywhere.
- A default value of a tag is a call where a caller leaves the parameter out. It costs what the tag costs in any other line.
- `duration"5s"` is new in `std/duration`, and the compiler checks its text as it does for `date"..."`.

**The first argument needs no name** (`[EXP-66]`), so `files.in_memory([("a.txt", "old")])` and `files.in_memory` both work. Python gives all arguments to the parameters in their order, so `connect(url, 20)` compiles there, and a reader has to look up what the 20 is. Only the first one is what the function is about. It goes there only if it is one more than the parameters without a default value need, so no call that compiled means something else now, and `files.in_memory(contents, main)` stays right although `contents` got a default value.

## 4. After a dot, only functions for this value count
`response.text()` found `http.text(status, text)`, and said that arguments are missing. A function that takes something else first is not one for the value, so it is passed over, and a trait or an index can have the name (`[EXP-64]`). Comparing also what is in the brackets, as in `Array[String]`, would hide functions for a small mistake, whose message is better if the function is found. ([0104](0104-where-a-dot-looks.md) says the same in other words: a function belongs to the type of its first parameter.)

## 5. A task alone
`start` and `spawn` differed only in that the compiler let the first one stand alone. A task that gives nothing loses nothing (`[EXP-63]`), so one of them is enough. `start` goes when `std/async` gets its new form. So that `spawn` can take its place everywhere, each branch of an `if` or `match` that stands alone is a statement (`[EXP-45]`): `match event { Saved(note) => tasks.spawn { ... }, Closed => () }`. The message about any other value that is not used names the branch, too, and no longer the whole `match`.

## 6. A `Result` in a `Result`
`shown(within(limit) { send(mail) })` printed "it worked" for a mail that was not sent, because the `?` after `send(mail)` was missing. In this repository, a test of `examples/notes_api` had the same mistake: `assert(added.is_ok())` was about the connection, and not about the note.

A warning for every nested `Result` was wrong for comparisons, for values that go on as a whole, and for all who write the type. **It is a warning where the code shows that nobody sees the inner one** (`[EFF-52]`). A name for it is no such place: what counts is how the name is used, so `let found = within(limit) { send(mail) }` and a `match` with `Ok(Err(problem))` after it are fine. Over the library, the 44 packages in `examples`, and all test programs, it was right each time. It is no error, because a program that means it is a valid one.

## 7. No variants in imports
`import core/org (On, Off)` stays an error. In the examples and the library, a file writes the longest list of variants with their types 20 times, for `Json.Text`, and there the type says what `Text` is. Elsewhere it is mostly fewer than ten times, because a variant is written alone where its type is known (`[TYP-40]`), also in tests that compare: `assert(state == On)`. A second way to write a variant would need rules for two types with the same variant, and saves four letters.

## 8. `ok_or(error)?` and `map_err(change)?`
Both made a `Result`, gave it to a function, which made another one, and took that apart. Now the code fails with the new error where the first failure is caught. A handler runs before the `defer` expressions of the code that failed, so this is only done for an error that is the same at every moment: one that is put together from literals, fields, and variables that never change, as in `map_err(Broke)` and `map_err(fn(error) Broke { path, why: error })`. If the function of `map_err` calls something, it runs after the call has ended, as the two lines `let found = load(id)` and `found.map_err(change)?` do, and only the second `Result` is left out. An error of `ok_or` that needs a call is made before, as it was. A loop over calls takes 27 % less time with `ok_or` and 36 % less with `map_err` than before, and as long as the same with `handle`.

## Reconsider if
- People write a type at a `let` only to keep a failure, and find that a burden. Then the names of the variants in `match place(order)? { Err(NoLines) => ... }` could say it.
- Routes need more than three kinds of failure.
- The warning of `[EFF-52]` is wrong in a real program.
