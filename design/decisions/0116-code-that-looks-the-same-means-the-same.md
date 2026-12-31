# 0116 — Code That Looks the Same Means the Same

**Date:** 2026-12-30

**Status:** Decided. It is in `[EFF-60]`, `[EXP-39]`, `[EXP-40]`, `[GRM-17]`, and `[MOD-45]`. It changes [0104](0104-where-a-dot-looks.md): nothing but an operation is called after an effect.

## Context
Somebody who did not know the language read the documents and wrote programs with them. In a few places the compiler took a program that did something else than its author meant, and said nothing. All of them are changed before the first release, because each change makes programs that were right before mean something else, or an error.

## Choice
### A closure that is only a call needs its `?`
`orders.map(save)` stops at the first failure. `orders.map(fn(order) save(order))` went on, and gave an array with a `Result` for each order. In every other language with closures the two are the same, and nobody sees a failure in the second one.

Now the second one is an error that asks for one of two forms: `orders.map(save)?`, or `orders.map(fn(order) attempt { save(order)? })` for a `Result` of each.

**Only closures that get a value.** A closure without parameters mostly wants the `Result`: `async.timeout(limit, fn() ask(address))` answers whether something came in time, and what came is another question. The library, the packages, and the examples do this in 11 places, and all of them are right. In closures with a parameter they never do. Ten places in tests did, and one program of the benchmarks, all on purpose. The mistake comes from going through many values, and not from one piece of work.

**Only if the function puts the value into something else.** `transaction(fn(tx) save(tx))` gives back what the closure gives, so its `Result` is as visible as that of `save(tx)`.

**Also at the end of a block.** `fn(order) { log.info("saving"); save(order) }` loses a failure in the same way. This stops one more place, in a test.

### A type and a trait with the same function
A program has a trait `Priced` with a function `total`, and implements it for the `Order` of a package. `order.total()` calls it. Then a new version of the package gives `Order` a function `total` of its own. Before, the same line called that one from then on, and nothing said so if the types fit.

Now this is an error that shows both calls, as it is for two traits (`[EXP-39]`). There is none if the package of the type implements the trait itself, because then the same people wrote both. The library needs that: `items.max()` is the function of `Array`, and arrays are `Ord`, whose function `max` is about two values.

### A minus before a number with a dot
`-5.0.max(0.0)` was the negative of `5.0.max(0.0)`, so -5, and whoever writes it wants the larger one of -5 and 0. Rust has the same trap and warns about it for some functions.

Giving the `-` to the number would only move the trap: `-2.abs()` and `-x.abs()` would then mean different things. So the form is an error that shows both ways to write it, `(-5.0).max(0.0)` and `-(5.0.max(0.0))` (`[GRM-17]`). `-x.abs()` stays as it is, as in other languages and in mathematics.

### A capital letter before the dot is an operation
`Files.remove(path)` was an operation, `Files.read_text(path)` a function that uses `Files`, `files.in_memory(..)` a function without the effect, and `log.info(..)` and `Log.info(..)` were the same. Which name stands before the dot followed from the type of a function, which nobody sees at the call.

Now a capital letter says that a handler answers this call. Everything else is a function, and is called after its module: `files.read_text`, `database.query`, `http.serve`, `console.print_error`, `async.sleep_about`. There is no exception (`[EXP-40]`), and the rule about functions that only give something with an effect is gone.

**What it costs.** An operation that becomes a function, or the other way, changes how it is called. That was a change of the first number before as well, because a handler has to know its operations.

**What it gives.** A test that answers an effect itself can read off the code which calls it has to answer. A file imports the effect only for a type or an operation: 16 imports in the examples became shorter, and 3 files import `std/system/console`, which they did not need before.

**Nothing comes with an effect any more.** The functions in the file of an effect could be called with its name although the index did not pass them on. Now an index passes them on by name, as every other function (`[MOD-45]`). `std/system/console` is the module of `Console`: it has what `std/core/output` declares, which only the library imports. So `console.ask`, `console.styled`, and `console.collected` are in one place.

**`deriving (Remote)`** still writes `Notes.through` and `Notes.serve`, because two effects of one module would both have a `through`. Calls between programs are designed anew, and the names go with it.

### `?` passes all failures on
`?` after a call that can fail in several ways kept one of them wherever a `Result` with that error was needed: for a parameter, for the result of a function, and in `resume(sign_up(name)?)`. The reader could only know which one by looking up a type somewhere else, and a change there changed which failures went on.

Now only a `let` with a written type keeps one, so the line itself says which (`[EFF-50]`). Of 58 places in the library, the packages, the examples, and the tests, 51 were such a `let` already. The others are a line longer.

### A name after `deriving` is a name
`deriving (Codec)` needed no import, and `[T: Codec]` two lines below did. Nine traits had this exception, and a reader who looked for `Codec` in the imports did not find it. Now a name after `deriving` is imported like every other one, and `Eq`, `Ord`, and `Debug` are known everywhere because the prelude has them (`[TYP-24]`). The message for a missing one shows the import, and the editor adds it. `Remote` after an effect is no trait and stays as it is.

### A calculation with numbers of the code that does not fit
A number is an `i32` if nothing says otherwise, so `1000 * 60 * 60 * 24 * 30` stops the program when it runs, although the compiler has all it needs to see it. It gives a warning now, as for `x / 0` (`[TYP-106]`). `i32` stays the type of a number: another one would be a much larger change, and lengths and positions would still need a conversion.

### One way to leave code for later
`?price` and `todo()` both stood for code that is not written yet, both warned, and a build refused both. `?` also passes a failure on, so one sign had two meanings that have nothing to do with each other. `todo()` stays. Its warning now says what that of `?price` said: the type that is needed, the variables, and the effects (`[PRG-77]`). The message for `?price` names `todo()`.

### The effects of a call say nothing about a variant
With `fn on_click[M](message: M) -> Unit does Page[M]`, `on_click(Save)` found that `Save` is a `Msg` in the effects of the function around the call. Without this rule, one test in the repository did not compile: its own. So the variant is written with its type there. An operation still finds the type, because `Fail.raise(Empty)` is everywhere (`[TYP-40]`).

Two rules that looked as unused stay. Without the one for several failures that are treated alike (`[EFF-51]`), 25 places in the library alone do not compile, in routes and in `async.retry`. And the grammar keeps `unique` and `once`, because the ideas in `design/later/` are read by the parser as all other programs in the documents are.
