# 0074 — What the New Library Stands On

**Date:** 2026-12-23

**Status:** decided. The owner accepted a new design of the standard library: folders by subject, one place for each function, and nothing written twice. This is what the compiler needs for it.

## One table of what the compiler knows of the library
84 files of the compiler named a module of the library, such as `"std/http"`. Moving one meant finding all of them, and a forgotten one was no error: a loop was only slower, or a warning did not come.

- `asterion-spec` has the table (`[WS-16]`), because every crate that needs it can use that one already, and because it has the other data that the compiler shares. `asterion-lsp`, `asterion-mir-lower`, `asterion-proto`, and `xtask` may use it now as well. It has no behavior: paths, names, and lists of them.
- A path is a constant and not a text, so a mistyped one does not compile. A test looks for each module and name in the library, also behind an index, so one that moved is an error.
- Code that `deriving` writes finds declarations only through the table.
- The targets do not look for names or files. Core has the declarations that they treat in a special way (`Program::known`), and the step that makes Core finds them with the table.

Sentences name modules as well: messages, comments, documents, and the specification. `cargo xtask check` looks for each of them, so a sentence about a module that moved is an error.

A few names are still outside of the table: those of the operations that the runtime library does, in `asterion-mir-lower` and in `runtime.js`. A test compares the first list with the library, and every program for a page needs the second.

## Folders whose parts nobody can import
`std/net/http` has several files, and the first design let others import each of them. Then a file cannot be divided without a change for everybody.

- A module from which an index passes something on is a **part** (`[MOD-40]`). Other packages cannot import it, and the message names the index. A module with a `pub import` of its own is an index and no part, so an index can take names from another one.
- `pub fn` in a part is found by the dot, as every function in the file of a type (`[MOD-45]`). The index lists types, effects, and functions that stand alone, and not the forty functions of a type. We looked at an index that lists all of them: it says each name twice, and a forgotten one is a function that nobody can call.
- The prelude is an index too. Its declarations are in `std/core/...`, and the compiler finds the functions of a built-in type there.
- `stdlib/moved.txt` says where the names of the library before the move are now (`[MOD-42]`). The compiler reads it only for a message. No program is written for the old library, so there is no second way to import.

The list of the files of the library is made by `cargo xtask codegen`. It was written by hand in three files, and every new module changed them.

## What a trait gives a type is written once
`max`, `min`, and `clamp` were there 11 times, and functions of `Array` again for `List`, `Range`, `Map`, and `Set`. A trait function could have a body (`[TYP-36]`), but such a call asked the evidence for each comparison, so nobody used it for the library.

- **A copy for each implementation, in Core (`[TYP-70]`).** The checker sees one function, so a program is checked as fast as before. Core gets the copy when a call knows the implementation. We looked at three others: a copy for each type (as Rust does) makes ten copies of `Array.map`, and the rest of the compiler does not need them; inlining does not help a loop; and a macro would be a second language.
- **Except for numbers.** `Range[T]` counts with the evidence of its number type. A loop over it was a hundred times slower than `for i in 0..n`. So an implementation with needs gets one copy for each type of number.
- **`for` can go through a `local` value of every type with `Iter` (`[MODE-05]`).** The functions of `Iter` take `local self`, so a call still promises to keep nothing.
- **An `opaque` type can derive `Ord` (`[MOD-17]`).** Its rule refuses a trait whose functions give out a `Self`, because they could make values that skip the checks of the module. A function with a body does not count, but only because it is not forwarded: the type inside could have a `max` of its own that gives something else. The opaque type gets the body of the trait. That one does not know what `Self` is, so it can only give out a value that it got, or one from a function of a required trait, which the module writes itself.
- **`None` comes before `Some` (`[TYP-71]`).** `Option` had no order, because deriving it would put `Some` first.
- **`sum` stays with `Array`.** It needs `Self.Item: Zero`, and a function of a trait cannot ask for that. A bound on an associated type in a function would be the way, and no other program needed it yet.
- **The module of a type comes first.** `Set.filter` gives a `Set`, and `Iter.filter` an `Array`.

## Principles that a machine checks
`cargo xtask library` checks what the code of the library shows: that a setting is a parameter, that a subject has one type of failure, that no name is there twice, and that a folder needs only those before it. What is not repaired yet is in `stdlib/not_yet.txt`, with its number in `ratchet.toml`. It began with 673 lines.

No two modules end with the same word, with one exception by name: a module `observed` stands beside each part of the library that shows what it does, such as `std/net/http/observed` and `std/database/observed`. They say the same about another subject, and a program with one of them reads best with the word that all others have. A program that imports two gives one another name with `as`, and the message says so.

**A stream leaves room for more effects (added 2026-12-25).** `Files.lines` gave a `Stream[String, (Files, Fail[FileError])]`, which has exactly these effects. So it did not go before the rows of a table, and `grpc.messages`, which is for streams with `Database`, took none of `Database.query_stream`. Now each has a type parameter at the end of its row (`[PRG-120]`), as `channel.stream()` had already. We looked at letting the compiler take a stream with fewer effects where more are allowed: it would have to know for each type whether its row is only read, which is a rule of the language that nothing else needs yet.

## A tool that knows what a name stands for
2,382 names change. `asterion-rename` is a crate of its own, which only developers use:

- It compiles each program with the library that it was written for, and takes the declaration of each name from the compiler, as an editor does for a new name. So a variable `path` is no module. Replacing words in the text would have changed `text.trim` of a program's own type too.
- It also changes the code in documents, comments, test data, and texts of Rust tests, because each letter of such a piece has its place in the file.
- What it cannot decide gets a line `// RENAME: why` and is listed.
- `xtask` uses it only with a feature: `cargo xtask codegen` has to run when the compiler does not compile.

## One word for one thing
Added on 2026-12-25, after a list of all public functions with their parameters and fields. Before the first release, a name costs nothing to change:

- **Words are written out:** `Env.variable`, `Env.variables`, and `Env.arguments`, because `Command.new`, `args.parse`, and `Program.variable` said it so already. Modules keep short names, such as `env`, `args`, and `json`, because they stand in front of each call.
- **What opens, runs a block with what it opened, and closes is `connect`,** as in `with connection = tcp.connect(address)?`. `open` is for something that `close` ends. What handles an effect is named after what it gives ([0112](0112-names-after-with.md)).
- **`strict` is whether a name that the type does not have is a mistake.** It is off for JSON, YAML, TOML, and CSV, and on for the JSON of protobuf, as its makers want it.
- **`roots` is a PEM file with the certificates to trust,** for HTTP and Kafka, and for servers that ask for certificates. It was a text called `certificates` for Kafka.
- **`content_type` is the kind of some bytes,** and `kind` stays for types of the program. **`expires`** is when a token is no longer good, and **`lives`** for how long something is good or kept.
- **AWS takes the service before the region** everywhere. Both are texts, so nobody notices when they are the wrong way round.
- A setting that is a `Bool` has no `is_` in front (`executable: true`). A field and a function that say how something is have it.

An old name is known as an other name (`[MOD-32]`), so the message leads to the new one.
