# 0104 — Where a Dot Looks

**Date:** 2026-12-30

**Status:** Decided. It is in `[EXP-39]`, `[EXP-40]`, `[EXP-64]`, `[MOD-45]`, `[TYP-104]`, and `[TYP-105]`. It takes the place of `[MOD-41]` and `[TYP-83]`, and changes parts of [0064](0064-a-folder-is-a-module-with-an-index.md), [0073](0073-calls-default-values-and-several-failures.md), and [0074](0074-what-the-library-stands-on.md).

## Context
`value.name()` was the most common call of the language and the one that was hardest to explain. It looked in up to six places, in this order: the file of the type, its index, a module with the name of the type in the same folder, the functions beside a trait, the traits themselves, and for `Array`, `String`, and numbers a list of modules that only the compiler had. A function that takes something else was passed over in each of them, so the answer to "why does it call this one?" was often a name in a file that nobody had thought of.

## Choice
Five sentences:

1. Every type has one module: the one that others import it from.
2. `value.name(..)` calls the function `name` that this module has for the type: one from the file of the type, which comes with the type as its fields do, or one that the module declares or passes on by name.
3. If it has none, it is a function of a trait that the type implements and that the file can name.
4. Nothing else is looked at, and a function `name` there that is for something else is a mistake.
5. The library follows the same rule, also for the types that are built into the language.

`Type.name(..)` and `Effect.name(..)` look in the same place.

## The cases that the rule was tried on
| Case | What happens |
|---|---|
| A type and its functions in one file | The file is the module |
| A type whose functions are in several files with an index, as in `yaml` and `http` | The index passes on the functions of the other files by name. A program and a file of the package find the same ones |
| Two types in one module, as `Time` and `Duration`, both with `parse` | Each file brings its own, so `Time.parse` and `Duration.parse` are two functions. The index cannot add a second one to either: that is an error at its line |
| `Option`, `Array`, `String`, numbers | `std/core/option`, `std/core/array`, and so on. The prelude is imported by nobody, so it is the module of nothing but its own types |
| `sum`, `max`, `sorted` for every type with a trait | They are functions of the trait |
| `Files.read_text`, `Database.query`, and what `deriving (Remote)` writes | The operations, what was written for the effect, and then the functions of its module that have the effect |
| Another name for a type | It is the type, with the same module |
| A function of a program for a type of somebody else | It has no dot: `shout(name)`, or `name \|> shout` |

## Why the file of the type is a part of it
The first idea was that the index lists every function. Then `calendar` could not have `Day.parse` and `Hour.parse`, because a list of names holds `parse` once. It also names forty functions of a type twice, and a forgotten one is a function that nobody can call.

The opposite, only the file of the type, does not work either. A function for `Day` in another file imports `Day`, so the file of `Day` cannot pass it on without a circle. The index is the only file that sees both.

There is no order between the two. If both have a function for the type under one name, the index is wrong (`[MOD-45]`). A dot cannot tell two functions apart if both take the type first, or if both give it. One that takes the type and one that gives it can share a name.

## A function for something else is a mistake
Before, `response.text()` passed over `http.text(status, text)` and called the `text` of a trait. Now it is an error that says what `text` takes and how the trait is called: `HasText.text(response)`.

**What it costs.** `std/observe/log` has `debug(message)`, so `field.debug()` is an error for `Field` and `LogEntry`, although `Debug` gives every type a `debug`. Code writes `Debug.debug(field)`. No call in the library, the packages, or the examples broke, but ten files of tests had this one. It also means that a package that adds a function with the name of a trait's function can break a call in another package. The comparison of versions does not see that yet. The other way, to go on to the trait, would break no call, and would again make a reader look in two places to know what a call is. It is one branch in `Checker::method`, if this turns out to be the wrong side.

## Everything of a trait is in the trait
"Functions beside a trait" were there because a function of a trait could not ask for more than the trait does. `sum` needs an `Item` that can be added, and `Iter` does not. Now a function of a trait can say so (`[TYP-104]`), and it can have default values:

```ml
fn sum[Self.Item: Zero](local self) -> Self.Item
```

It is the bound that everybody knows, with `Self` in front of it. Rust and Swift say the same in a `where` at the function. So the second way to give a function to all types with a trait is gone.

**Names that changed.** `Ord` and `Iter` both have `max` and `min`, so `Set` and `Map` have two of each now. A set and a map know their ends without a search, and call them `first()` and `last()`. The message for `set.min()` names `first`. `Array` and `List` have a `max` and a `min` of their own, which are those of `Iter`. In `std/net/grpc`, the `answer` of a `Service`, which only the library calls, is `answer_call`.

## Built-in types are declared in the library
The compiler had a list of the types that every module knows, with the module of each. Now the library says it where it declares what else is built in:

```ml
extern "intrinsic" {
  pub(pkg) type Array[T]
}
```

The prelude passes them on, so they are types of `std/core/array` as `Option` is one of `std/core/option`. `asterion doc` shows them with their comments, and its page of the prelude has their functions.

## One place in the compiler
`asterion-resolve/src/modules/of_types.rs` answers what a module has for a type. The checker, the messages, completion, the warning about a `pub` that nobody can reach, and the comparison of versions ask there. Before, each of them had its own version, and completion did not offer `Console.input`, which could be called. `asterion check` takes as long as it did, within three percent, for `log_report`, `orders_api`, `notes_api`, and the library.

`asterion doc` reads the text of the modules and not the result of the compiler, so that it also shows a program that does not compile. It goes by the same files, but finds the type of a function by the words of its declaration. It is the one place that is not shared.

The comparison of versions names a function that comes with a type after the type, `calendar.Day.next`, and no longer after its file. So the files of a package can be arranged in another way without a new version.

## What we did not choose
- **A new form for the index**, such as `pub import calendar/day (Day.at)`. It would say which type each function is for, but the declaration says that already.
- **Declaring functions as `fn Day.parse(..)`.** Then two types could be in one file with a `parse` each. It is a second way to write every function, for something that two files do.
- **A trait has a module as well**, with functions for all of its types. It is what "beside a trait" was, and a second rule for the same question.
- **Traits of their own for `sum` and `max`**, which are implemented for all types with `Iter`. Whoever reads `sum` in a message would have to know a trait that is there for one function.
- **`largest` and `smallest`** in place of `max` and `min` of `Iter`. Everybody knows `max`.
- **Functions for the types of others with a dot**, by an import, as Kotlin and C# have them. A reader could not find a function without the imports of the file, and two files could mean two functions by one call.

## Elsewhere
- **Rust** looks in all `impl` blocks of the crate of a type and in the traits in scope. What belongs to a type can be in any file, and the documentation collects it.
- **Swift, Kotlin, and C#** add functions to every type from everywhere.
- **Go** wants all methods in the package of the type, which can have many files. An index is our package in this sense, but it lists what it takes from other files.
- **Gleam and Elm** have no dot for values: a function always has its module in front. This rule gives their answer, the module of the type, without the need to write it.
