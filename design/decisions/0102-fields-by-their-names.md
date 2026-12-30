# 0102 — Fields by Their Names

**Date:** 2026-12-30

**Status:** Decided. It is in `[EXP-67]`, `[PRG-52]`, `[PRG-66]`, `[PRG-206]`, and `[TYP-56]`. It takes the place of what record 0044 says of fields that are named as text.

## Context
Three parts of the library named a field of a record with a text: `Program.short("loud", 'l')`, `Settings.default("pool.size", 5)`, and `draft.field("title")`. The compiler knows every field, but a wrong name was found only when the program ran. Renaming a field in the editor left the text behind. The type of the value was not checked either: `default("port", "many")` compiled, and so did a checkbox for a title.

## Choice
**`.title` is a value: the field `title` of the record that is meant here.** Its type is `FieldOf[Order, String]`. It has its names, `get`, and `set`, and every function of every package can take one.

- **The type is declared in the library**, in `std/core/record`, as `Range` is for `0..10`. The compiler writes out what `.title` stands for: two functions and the names. No module of the library is treated in another way than a package.
- **The place says which record is meant**, as it does for `None` and `[]`. Code after it counts as well, which `Settings.new().default(.port, 8080)...read()?` needs: only the end says that it is a `Config`.
- **There is no form with the type in it.** Where nothing says the record, a `let` does: `let total: FieldOf[Order, i32] = .total`. That is how the language writes every type that is missing. `Order.total` already means the function `total` of the module of `Order`.
- **A path, `.pool.size`, goes only through records.** Otherwise `get` would give an `Option`, and `set` could do nothing. Settings need paths, and nothing asked for more.
- **It is no function.** Swift turns `\.total` into one where a function is needed. Then one text has two types, and a reader has to look up which one a parameter takes. `fn(order) order.total` is short enough, and a gap makes a function of a field that came as a parameter: `field.get(_)`.
- **A private field stays private.** Outside of its module an `opaque` type has no fields for a dot either, because a `FieldOf` could read and replace them.

**The type is called `FieldOf`** because `std/observe/log` has a `Field`, which many files import, and one library should not have the name twice. `FieldOf[Order, String]` also reads in the right order.

**What other programs see stays a text.** A column, a key in Redis or DynamoDB, a claim of a token, and a header are named by somebody else. `Shape` has the names of the code beside those outside now, so `outside_names(.max_size)` gives `maxSize` to any package. The position of a field would have done it too, but a shape that is written by hand would then give a wrong name without a word.

## What followed in the library
- **`Program[T]` and the options of commands.** `.short(.limit, 'n')` could mean the field of any command before, wherever it was. A field belongs to one record now, so `command` says something about the record of a command: `.command(fn(list: Program[Listing]) list.short(.limit, 'n'))`. We looked at a path through the variant, as `.command.List.limit`: it can be read only if the value is a `List`, so it would be another kind of thing in the same form.
- **A default is a value**: `default(.color, NeverAsk)` and no longer `"never-ask"`. The help shows what a person would write. So a type that is read with `args.value` needs a `Display`.
- **A default for a secret has a name of its own.** `default` takes what can be written, and a `Secret` cannot. Two services had an address with a password for the machine of a developer in their code. `default_secret` says that everybody who has the code knows it. An option of a command gets no such default, because the help would show it.
- **A draft gives three states and not one.** Before, `draft.field("stars")` was a `State` of whatever its user wanted: a text in one place, a number in another, and nothing checked it. A field that people type into holds a text, also when that is no number yet. So `text(.stars)` is a `State[String]`, `field(.color)` a `State[Color]`, and `ticked(.terms)` a `State[Bool]` for a type that does not take `false`. The owner knew the form `draft.field(.title)`. It works for a `String`, but its signature could not have told the truth for a number.

## Other languages
| Language | Form | What we took or left |
|---|---|---|
| Elm | `.total` is a function for every record with such a field | The form. The function cannot replace a value or say its name, and "every record with such a field" needs a kind of type that we do not have |
| Swift | `\Order.total`, `\.total` | The value with a type, and the record from the place. No `\`, because nothing else begins with a dot, and no change into a function |
| Kotlin | `Order::total` | Always with the type, which is long in a chain of calls |
| Haskell | `(.total)`, and `#total` for libraries of lenses | One thing and not two |
| OCaml | Nothing. Libraries write a value for each field with an extension | A reason to have it in the language |

## Costs
- One more form of an expression. A line that begins with `.` still goes on with the line before it, so `.title` can never begin a statement, which it has no reason to.
- A function in which the record is known only at the end is checked twice (`[TYP-41]`). `asterion check` takes 1 ms longer for `examples/log_report`, of 79 ms, and as long as before for `examples/orders_database`.
- At run time, a field is a part of the program that is there from the start, as a text is.
- The fields that a variant has itself, as in `List { limit: u32 }`, have no letter and no default. They need a record of their own.
- What the types do not say is still found when the program runs: a `command` for a record that no command has, a path in a draft, and `ticked` for something that is no `Bool`.

## Reconsider if
- Programs often write `fn(order) order.total` where a function takes only that.
- Forms need fields of records inside of their record.
