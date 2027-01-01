# The Compiler

What happens to your code, step by step. Each step is its own small library, which Rust calls a **crate**, in `compiler/crates/`.

Every crate has a `README.md` that explains its own purpose, main parts, and tests, so you can
start with one crate without reading this whole guide. Keep it up to date when a change alters
those. The native runtime library has one too:
[`compiler/runtime/README.md`](../compiler/runtime/README.md).

```text
your text
   │  1. Read it           asterion-syntax
   ▼
syntax tree ───────────►   asterion-fmt: prints it again, neatly
   │  2. Find the names    asterion-resolve
   ▼
code with known names
   │  3. Find the types    asterion-check
   ▼
checked code
   │  4. Simplify it       asterion-compile
   ▼
Core ──────────────────►   asterion-js: turns it into JavaScript

messages from every step ►  asterion-render: shows them in the terminal
```

`asterion run` runs all steps, and then the program. `asterion test` runs its tests instead. `asterion build` writes the program into the folder `dist`. What comes out is an executable, or JavaScript if the package is for the browser (`[PKG-03]`): then a page can load it, a file `build.json` says what went into the build and what the program can do, and Node runs it for `asterion run` and `asterion test`. `asterion dev` runs a program and starts it again after each change, or builds a page, serves it, and builds it again. `asterion lsp` is the language server, which shows the messages, types, and declarations in an editor, and offers names while code is typed. `asterion new` makes a new package. `asterion fmt` formats code, `asterion audit` lists what the dependencies of a program can do and whether the program reaches their foreign code, `asterion publish` and `asterion update` compare versions of a package before they make or use a new one, and `asterion api write` writes the file that connects both sides of an API beside its effect, and what another program sees of the API into `api.lock`, which `asterion api check` compares with both. The commands for packages are in `asterion-cli`, which also reads `asterion.toml` and fetches dependencies.

We will follow this line through the steps:

```ml
fn double(x: i32) -> i32 { x * 2 }
```

## Step 1: Read the Text
**Crate:** `asterion-syntax`. **In:** text. **Out:** a syntax tree.

First, the **lexer** cuts the text into small pieces, called tokens: `fn`, `double`, `(`, `x`, `:`, and so on.

Then the **parser** puts them into a tree that shows what belongs together. For `x * 2`, it looks like this:

```text
BinaryExpr
  NameExpr  "x"
  Star      "*"
  Literal   "2"
```

This step does not know what `x` is. It also accepts `x * "hello"`, because that is written correctly, even if it makes no sense.

The tree contains everything, including spaces and comments. The formatter needs that, because it must not lose your comments. If something is missing, the parser reports it, skips a little, and goes on, so that you see all mistakes at once.

**Start reading at:** `lexer/lex.rs`, then `grammar/expressions.rs`. Every function there reads one thing, such as a call.

## Step 2: Find the Names
**Crate:** `asterion-resolve`. **In:** the trees of all files. **Out:** the same code, but every name points to what it means.

A name can mean many things. This step decides:

| In the text | What it is |
|---|---|
| `x` | variable number 0 of this function |
| `double` | the function `double` in this file |
| `i32` | the built-in number type |

It works in three rounds:
1. **What does each file declare?** A list of functions and types, without looking inside (`modules/item_tree.rs`).
2. **What does each declaration look like from outside?** Parameters and result (`signature.rs`).
3. **What is inside?** The code itself (`code/body.rs`, `code/expressions.rs`).

Looking at the outside first means that functions can be in any order. It also means that a change inside of one function never affects the others.

Mistakes found here:

```text
[MOD-24] there is no name called `sidee` here (did you mean `side`?)
```

**Start reading at:** `modules/names.rs`. It answers the question "what does this name mean here?".

## Step 3: Find the Types
**Crate:** `asterion-check`. **In:** code with known names. **Out:** the type of every part, or messages.

For `x * 2`, it notes:

| Part | Type | Why |
|---|---|---|
| `x` | `i32` | the parameter says so |
| `2` | `i32` | both sides of `*` need the same type |
| `x * 2` | `i32` | the result of `*` has the type of its sides |

The result has to be an `i32`, and it is. Done.

You rarely have to write types inside of functions, because the checker finds them out. If it does not know one yet, it writes down a question mark and goes on. In `let a = None`, it knows only "an `Option` of something". Later code answers the question, or the checker asks you to write the type. If code needs the answer before that, as in `match a { Some(user) => user.name, ... }` in a loop that sets `a` further down, the checker reads the function to its end first, and then once more with what it learned.

This step also checks that a `match` covers every case:

```text
[EXP-15] this `match` does not cover `Square(_)`
```

| Folder | What is in it |
|---|---|
| `code/` | How each kind of code is checked, such as calls and operators |
| `types/` | Types, and how they are compared, read, and shown |
| `matches/` | Whether a `match` covers every case |
| `traits/` | Which types implement a trait, and how |
| `program/` | What can only be seen by looking at all declarations together |

**Start reading at:** `code/expressions.rs`. There is one function for each kind of code. `types/unify.rs` is the part with the question marks, and `matches/usefulness.rs` finds forgotten cases. Those two are the hardest files in the project.

## Step 4: Turn It Into Core
**Crate:** `asterion-compile`. **In:** checked code. **Out:** the program in Core.

**Core** is a smaller form of Asterion, defined in `asterion-core`. Several ways to write something become one. Our function looks like this:

```text
fn double(#0 x: i32) i32.multiply(#0, 2i32)
```

An `if` becomes a `match` with the cases `true` and `false`, and so do `&&` and `||`. Every calculation says which type of number it uses.

A function with a body in a trait, such as `max` of `Ord` or `fold` of `Iter`, is written once for all types. A call that knows the type gets a copy for it, in which `<` on two numbers is `<` and not a question to the evidence, and a loop over an array is that loop (`asterion-core/src/copies.rs`, `[TYP-70]`). There is one copy for each implementation, whatever is in the array, and only of what is called.

A function with a bound for numbers, such as `fn mean[N: Numeric](numbers: Array[N])`, gets a copy for each type of number that a call has, and one with `I: Iter` a copy for each type that it goes through (`copies/numbers.rs`, `[TYP-84]`). What the traits for numbers leave open, such as how a number is compared with the ends of another type, is a `BuiltIn::OfNumber`, and `copies/of_number.rs` puts the steps for the type in its place. Functions of the library that nobody copied do not reach a target.

A function that calls a function which it gets costs no more in a native program than the loop that a person would write (`[TYP-84]`). A call that says which function it gets is put in its place before MIR (`asterion-core/src/copies/closures/`), and the simplifier of MIR puts the smaller functions there that remain (see [The path of a program](#the-path-of-a-program)). For all targets, `fold` with a closure at the call comes there earlier, before the step that changes arrays in place, if its state can have an array or text in it (`asterion-core/src/copies/closures/states.rs`). The parameter of the closure is then the variable of the loop itself, and `all.push(item)` is a change of it. A state of another kind, such as a number, stays a call in a page, which keeps the page small.

Before a target gets the program, everything that it never uses is removed (`asterion-core/src/whole/used.rs`). Otherwise, every program would contain the whole prelude. Changes of arrays that only one variable can reach, directly, in a field of its record, in its array, or in a field of a record in its array, are marked, so that a target can make them in place (`asterion-core/src/in_place.rs`, [decision 0022](../design/decisions/0022-arrays-changed-in-place.md)).

This crate also runs all the steps before it. Code that cannot become Core yet is reported in `code/scans/unsupported.rs`.

Most programs use little of the standard library, so little of it goes through these steps (decision [0093](../design/decisions/0093-only-what-a-program-reaches.md)). A `Library`, which each compilation gets (`library/parts.rs`), reads the modules that the program can reach. The type of a function of the library is read when somebody asks for it, and its code is checked and turned into Core when the program reaches it. All of it is kept, so a test that compiles many programs shares one `Library`, and only the code of the program goes through the steps each time: `asterion dev` builds again in a fraction of the time. A mistake in the library itself is found by its own check, `asterion check stdlib/src`, which looks at everything. If a message about the program names a module that it does not import, that one is read as well. One thing in a program can change what the checker finds out about the standard library: an implementation of a trait of the standard library for a type that is not the program's own, which is an error anyway. The standard library is then checked again together with the program (`project/library/reuse.rs`), so that the result is always the one that compiling everything at once gives.

**Start reading at:** `asterion-core/src/tree.rs`, then `code/expressions.rs`.

## Step 5: Turn It Into JavaScript
**Crate:** `asterion-js`. **In:** Core. **Out:** JavaScript.

```js
function $double(x) {
  return $.i32(x * 2);
}
```

`$.i32` checks that the result fits the type. It is one of the functions of the **runtime**, `runtime.js`. The runtime is in parts, such as `numbers`, `arrays`, and `tasks`, and each starts with a line `// part: <name> needs: <parts>`. A program gets only the parts whose names it uses as `$.name`, with the parts that they need, and without the comments (`PKG-23`). A test checks that each part names every part whose names it uses.

A function with effects gets the **handlers** for them as a last parameter. A handler is an object with one function for each operation:

```js
function $check(number, $handlers) {
  if (number < 0) {
    return $handlers["Fail[i32]"].raise(number);
  } else {
    return number;
  }
}
```

A `handle` creates handlers, and so does a call whose failure becomes a `Result`. With `?` directly after it, a call creates none: the failure goes to the handler that is there already. This is `handle code() { Ask.ask(x) => x * 10 }`:

```js
$.handle(
  ($stop, $pause) => [
    {
      ask: (x) => {
        return $.i32(x * 10);
      },
    },
  ],
  (handler) => code({ "Ask": handler }),
)
```

What a clause returns is the answer. `stop` in a clause becomes a call of `$stop`, which leaves the code in the `handle`. A clause that does something after `resume` is written with `$pause`. It becomes a **generator**, and continues when the code in the `handle` is done.

The handlers for the effects of `main` are part of `runtime.js`. The last line of a program passes them on, so `print_line("hello")` ends up in `console.log`:

```js
$.start(($fail) => $main({ "Console": $.system.Console }));
```

`$.start` also sets the exit code. A failure that reaches the end of `main` goes to `$fail`.

If the code stops, JavaScript must still run what `defer` prepared. A block with `defer` keeps a list of functions, and calls them in `finally`. This is `{ defer close(); read() }`:

```js
const deferred = [];
try {
  deferred.push(() => $close());
  return $read();
} finally {
  $.cleanUp(deferred);
}
```

Code that waits is compiled to a **generator**, a JavaScript function that can stop in the middle and go on later.
A function whose effects include `Async` becomes a generator, and the runtime continues it; every other function remains an ordinary function.
A function with a row variable, such as `map`, is compiled both ways, and each call uses the version that fits.
A `handle`, or a call whose failure becomes a `Result`, around code that waits is a generator too, and `defer` becomes `finally`, so a task that is cancelled from outside still runs it.
Decision [0021](../design/decisions/0021-functions-that-wait-in-javascript.md) says why.

The system effects that wait, such as `Http`, `HttpServer`, `Tcp`, and `Async.sleep`, are handlers in `runtime.js` as well.
An operation of theirs is a generator that gives the runtime a **promise** of the platform, such as the one that `fetch` returns. The scheduler of the runtime runs other tasks meanwhile, and continues the task when the promise is done. Cancelling the task stops what the promise waits for.
The last line of a program builds the handlers from the effects of `main`, and uses `$.startWaiting` instead of `$.start` when `main` waits.
`Http`, `HttpServer`, and `Tcp` always get the handlers that wait. `Files` and reading from `Console` get them only when `main` also has `Async`; otherwise they use functions of the platform that block until they are done.
The work under these handlers, such as HTTP itself, is the platform's: decision [0020](../design/decisions/0020-borrowed-code-under-the-library.md) says why.

A foreign function whose row has `Async` returns a promise in JavaScript, and becomes a generator in the same way (`[FFI-12]`). It hands its promise to the scheduler, which runs other tasks until the promise is settled, and then checks its value as any result of foreign code. So a page can wake the task that waits for the next click:

```ml
extern "js" from "./page.js" {
  fn next_click() -> i32 does IO, Async
}
```

An implementation of a **trait** becomes an object with its functions. A function with a bound, such as `fn print[T: Display](x: T)`, gets this object from its caller:

```js
const $impl_Display_for_Bool = {
  display: $impl_Display_for_Bool_display,
};

function $print($T$Display, x) {
  return $T$Display.display(x);
}
```

In Core, what the caller passes on is called **evidence**. The checker has already found it.

Decisions [0013](../design/decisions/0013-failures-in-javascript.md) and [0014](../design/decisions/0014-handlers-in-javascript.md) say why, and [0015](../design/decisions/0015-traits-in-javascript.md) is about traits.

This crate sees only Core. The native target starts from Core as well, so all steps before it are the same. [Decision 0011](../design/decisions/0011-core-and-javascript.md) says more.

**Start reading at:** `code.rs`, then the files in `effects/`. `traits.rs` is about implementations.

## The Native Target
A program can also be built for Linux, on x86-64 or arm64, as one executable that needs no other file. [Decision 0027](../design/decisions/0027-the-native-target.md) says why the target exists, and [decision 0029](../design/decisions/0029-the-native-spine.md) says how its crates, its runtime library, and its image fit together. [Decision 0031](../design/decisions/0031-native-programs-for-arm64.md) is about arm64.

### Build and run
The compiler and its runtime library are built from the root of the repository:

```sh
cd compiler && cargo build -p asterion-cli && cd ..
just runtime
```

`just runtime` builds two start programs from `compiler/runtime/` for this machine (`x86_64-unknown-linux-musl`, or `aarch64-unknown-linux-musl` on arm64) and copies them into `compiler/target/debug` and `compiler/target/release`, next to `asterion`: `asterion-start` with TLS, HTTP/2, the client of Postgres, SQLite, and compression, and `asterion-start-plain` without them, for a program that needs none of them. `just install` installs `asterion` and both. Building it needs the C compiler of the system, `cc`, for the cryptography of TLS (`ring` and mlkem-native) and for SQLite. The headers of musl that they need are in the repository. The commands of the target are:

A program that connects to Kafka needs a third start program, `asterion-start-kafka`, which `just runtime-kafka` builds. It has everything that `asterion-start` has, and is apart because it compiles `librdkafka` and OpenSSL, which takes minutes, and because that needs `clang`, `curl`, `ar`, `tar`, `xz`, `perl`, `make`, and `patch`. The headers of the C library musl come from `snapshot.debian.org` the first time. `just runtime-kafka linux-arm64` builds it for the other machine, and `just runtime-kafka "" ~/.cargo/bin` puts it next to an installed `asterion`. Without it, such a program is the error `this program connects to Kafka, and the runtime library with the client of Kafka is not installed`. [Decision 0036](../design/decisions/0036-kafka.md) has the reasons.

| Command | What it does | What it prints |
|---|---|---|
| `asterion build <folder>` | compiles `main` and writes the executable to `<folder>/dist/<package name>` | `wrote <path>`; it exits with 0, or shows the errors and exits with 1 |
| `asterion build --image <folder>` | compiles `main` for each installed machine, or for the one of `--target`, and writes a container image to `<folder>/dist/<package name>.tar` ([decision 0038](../design/decisions/0038-container-images.md)) | `wrote <path>`, the name of the image, and how to load and start it |
| `asterion run <folder> [-- arguments]` | becomes the program, which runs from memory with the arguments | what the program prints, and its exit code |
| `asterion dev <folder> [-- arguments]` | runs the program as its child, and builds it again and starts it again after each change | which file changed, how long the build took, and what the program prints |
| `asterion test <folder>` | does the same for the tests, each in a child process of its own | `ok <module>: <name>` for each test that passes, then `<passed> of <total> tests passed`; exit 0 when all pass |

`--target linux-x64` and `--target linux-arm64` name the machine instead of taking this one. The start programs for the other machine are built by `just runtime-for linux-arm64` (or `linux-x64`), which needs `clang`, and lie next to `asterion` with the name of the machine at the end, as `asterion-start-linux-arm64`. After `just install`, `just runtime-for linux-arm64 ~/.cargo/bin` installs them. `build` then works like for this machine. `run` and `test` need something that runs the program, which `ASTERION_RUN_WITH` names:

```text
$ asterion build --target linux-arm64 hello
wrote hello/dist/hello
$ ASTERION_RUN_WITH=qemu-aarch64-static asterion run --target linux-arm64 hello
Hello!
```

`just native-on linux-arm64 qemu-aarch64-static` runs all programs of `tests/native.txt` that way and compares them with JavaScript.

For a package `hello` with a `main` that prints `Hello!` and a test named `one and one`:

```text
$ asterion build hello
wrote hello/dist/hello
$ asterion run hello
Hello!
$ asterion test hello
ok main: one and one
1 of 1 tests passed
```

### What comes out
`build` writes one static executable. For a hello program on x86-64 it is about 4 MB; `file` calls it an `ELF 64-bit LSB pie executable, x86-64, static-pie linked`, stripped. Almost all of it is `asterion-start-plain`, and the rest is the image of the program and a trailer that says where the image is. A program that sends requests, connects to Postgres, uses SQLite, gRPC, compression, or regular expressions gets `asterion-start`, which is about 12 MB, and one that connects to Kafka gets `asterion-start-kafka`, about 20 MB.

The executable is a copy of `asterion-start` (the runtime library, built once) followed by the image at a page boundary and the trailer. When it starts, the runtime library reads the trailer at the end of its own file (`/proc/self/exe`), maps the image privately, copies the table of runtime functions into it, adds the image base to every listed fixup, and makes the code pages executable. It then runs the values outside functions, and then `main` or the tests. [Decision 0029](../design/decisions/0029-the-native-spine.md) lists what this way of loading costs.

### The path of a program
1. **Core.** `asterion-compile` turns checked code into Core (step 4).
2. **MIR.** `asterion-mir-lower::lower` lowers Core into MIR: every intermediate value has a named local, steps are in a fixed order, and control flow uses only `if`, `switch`, loops, and labeled blocks, with no free jumps. Values outside functions and static objects become statics; `main` and the tests get their own starting functions. The rows of an array that are written out in the program become static objects too (`code/constants.rs`), so a long table is data and not code. Type information, trait evidence, and effect handlers become ordinary MIR locals. A function that ends by calling itself becomes a loop around its code (`[EXP-30]`): the call sets the variables of the next round together and starts it. `Body::tail_calls` of Core finds these calls for both targets. If such a function hands on an array, a map, or text, Core has made the loop already, so that the array changes in place (`whole/rounds.rs`). For the same reason, a tuple in a `mut` variable with an array, a map, or text in it becomes a variable for each part (`whole/parts.rs`). If the call passes other types than the function got, one object holds everything that a round gets. A feature that the lowering cannot express yet gives `Problem::NotYet(Feature)`, which the compiler shows as `error: not yet on the native target: ...`; it never lowers such a feature to something that behaves differently. A contradiction in what the earlier steps produced gives `Problem::Broken`, a mistake in the compiler.
3. **Simpler MIR.** `asterion-mir-simplify::simplify` puts the code of small functions in the place of their calls and takes out what is not needed there: an object that is made and opened at once becomes locals, a closure that is known is called directly, and a handler that is known is not searched for. Its passes go round until nothing changes (decision [0109](../design/decisions/0109-one-simplifier-for-native-code.md)). It never joins, moves, or leaves out a call, because a function without effects in its type can still give something else each time. Loops that hand their elements on in an array, as those of `numbers.map(f).filter(g).sum()`, become one loop, if nobody can see a difference; if one of them would panic, they run again as they were, so the panic is the one of before (decision [0124](../design/decisions/0124-loops-that-hand-on-an-array.md)). After it, `asterion-mir-simplify::in_place` replaces the calls that write into an array with `TrySet` and `TryPush`: these do the common case in place when the count is one, the shape has no part or taken place, the kind matches, and the position or room fits. Otherwise they change nothing and the branch keeps the call of the runtime library. The MIR for a debugger does not go through either step.
4. **Reference counts.** `asterion-mir-counts::add_counts` adds `Dup` where a value gets one more owner and `Drop` where the last one lets go of it, following the rule in `asterion-mir-counts/src/counts.rs`. It goes through each function from its end to its start, so what needs a value last takes its reference over. A function takes over the parameters that it hands on or changes, and borrows the others (decision [0108](../design/decisions/0108-a-function-takes-over-what-nobody-needs-any-more.md)). So `bag = bag.added(item)` changes the array in `bag` in place. `TrySet` and `TryPush` take the array over and give back the changed flag and the array, so a borrowed array gets its own reference first and the call copies it. Every value is one 8-byte word: a number, or the address of an object that starts with its reference count. The runtime library handles shared counts and the last release; compiled code changes the others itself.
5. **The check of MIR.** `asterion-mir-verify::verify` first checks the lowered form (`Stage::Lowered`), and once more after `simplify` and after `in_place`: names, labels, local definitions, and that every local has a value where it is used. After `add_counts` it checks the counted form (`Stage::Counted`), and proves that every reference is owned, handed over, or released exactly once on every way through a function, including branches, loops, returns, and calls that a handler can stop. It also proves that no value is used, or lent to code that runs, after or while the variable that it was read from can get another one: variables that closures and clauses share are in **cells**, objects with one field that any code with the same cell can change. `Ends` says which calls never return, so the count pass and its check agree. A failure here is a mistake in the compiler, not a mistake in the program: it prints `error: the compiler made a mistake: the check of MIR after the lowering found:` or `after adding reference counts`, with each mistake.
6. **Machine code and the image.** `asterion-codegen-native::compile` translates every MIR function with Cranelift for the machine that is asked for. No function needs the machine code of another one, so all processors do this at the same time, and the image has the same bytes with one of them and with many ([decision 0113](../design/decisions/0113-builds-on-all-cores.md)). Steps 4 and 5 share the functions in the same way, but for what each takes over from its callers, which is found for all together. In step 3, a function begins when those that it calls are done. Each MIR function gives back two words: its value and a stop signal. Arithmetic checks overflow and division by zero, arrays check their bounds, and panics go through the runtime library. `Dup` and `Drop` change a count inline while one task owns the object or the object is static, and call the runtime library for a shared object, a freed object, or the last release. The image then holds the header page, the code, the table of runtime functions, values outside functions, static objects, tests, the table of the lines, and a list of fixups. The layout and the list of runtime functions are the contract in `asterion-abi`.
7. **The executable.** `asterion_codegen_native::executable(start, image)` joins a copy of the start program, the image at a page boundary, and the trailer. The compiler reads the start program from the file that `ASTERION_RUNTIME` names, or else from the one next to `asterion` that the program needs: `asterion-start` if code that the program can reach sends requests, opens or takes a connection with TLS, performs an operation of `Postgres`, `Sqlite`, or `Grpc`, or uses a database in memory, compression, or regular expressions, `asterion-start-kafka` if it performs an operation of `KafkaClient`, and `asterion-start-plain` if none of these (`build/native/starts.rs`). `run` and `test` start it from memory. Only on a machine that cannot do that, and for another machine, they write a temporary file and remove it afterwards; `test` also sets `ASTERION_CHECK_OBJECTS=2`.

| Stage | Crate | What goes in | What comes out |
|---|---|---|---|
| Core | `asterion-compile` | checked code | Core `Program` |
| MIR | `asterion-mir-lower` | Core `Program` | MIR `Program`, or a `Problem` |
| Simpler MIR | `asterion-mir-simplify` | a lowered MIR `Program` | a lowered MIR `Program` that does the same |
| Changes in place | `asterion-mir-simplify` | a simpler MIR `Program` | MIR `Program` with `TrySet` and `TryPush` where the common case is in place |
| Reference counts | `asterion-mir-counts` | a lowered MIR `Program` | MIR `Program` with `Dup` and `Drop` |
| The check of the counts | `asterion-mir-verify` | MIR `Program`, and `Stage::Lowered` or `Stage::Counted` | the mistakes it finds; none when the MIR is correct |
| Machine code and the image | `asterion-codegen-native` | MIR `Program` with `Dup` and `Drop` | the image, or a `Problem` |
| The executable | `asterion-codegen-native` | the start program and the image | the executable |

The runtime library is the Cargo workspace in `compiler/runtime/`: the start program `asterion-runtime` on top of the crates in `compiler/runtime/crates/`. Each crate may use only the crates below it in the table. The last column says whether it has `unsafe` code. Most of the others forbid it.

| Crate | What it holds | What it may use | `unsafe` |
|---|---|---|---|
| `asterion-runtime` | The start program `asterion-start`: loading the program image, the table of runtime functions, the functions that compiled code calls, the thread that waits for the request to stop the program, the test runner, and the note of what tests reach | `asterion-abi`, the crates below, `libc` | yes |
| `asterion-runtime-grpc` | Calls of gRPC on `h2`: servers, connections of the client that calls share, messages in both directions, time limits, and the status at the end | `asterion-runtime-fibers`, `asterion-runtime-http`, `asterion-runtime-io`, `asterion-runtime-objects`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-values`, `bytes`, `h2`, `http`, `tokio`, `socket2` | no |
| `asterion-runtime-http` | Web servers and the client on hyper: requests that arrive, answers whole or in parts, bodies read and written in parts, and the bytes that a reader of a stream gave back | `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-io`, `http-body-util`, `hyper`, `libc`, `tokio`, `asterion-runtime-compress`, `rustls`, `tokio-rustls` | yes |
| `asterion-runtime-inspect` | Looking into a running program: the text about what every task does, profiles in the format of pprof, and numbers of the runtime library | `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-io`, `flate2`, `tokio` | no |
| `asterion-runtime-postgres` | The client of Postgres on `postgres-protocol`: addresses, the login, the pool of connections, statements and their answers, rows in parts, many rows, notifications, and migrations | `asterion-runtime-database`, `asterion-runtime-objects`, `asterion-runtime-panics`, `asterion-runtime-values`, `asterion-runtime-io`, `bytes`, `fallible-iterator`, `postgres-protocol`, `ring`, `rustls`, `socket2`, `tokio`, `tokio-rustls` | no |
| `asterion-runtime-sqlite` | SQLite on `rusqlite`: a connection that writes and several that read, statements and rows, and strict tables | `asterion-runtime-database`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-io`, `rusqlite`, `tokio` | no |
| `asterion-runtime-database` | What the clients of all databases have in common: values and rows, failures, transactions with savepoints, and the operations of their effects | `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-panics`, `asterion-runtime-io`, `tokio` | no |
| `asterion-runtime-kafka` | The client of Kafka on `rdkafka` and `librdkafka`: sending messages, members of groups with a line of messages for each partition, noting what is done, and saying what goes wrong | `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-io`, `rdkafka`, `tokio` | yes |
| `asterion-runtime-compress` | Making bytes smaller and back, in parts, for programs and for the bodies of answers | `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-panics`, `brotli`, `brotli-decompressor`, `crc32fast`, `flate2`, `ruzstd` | no |
| `asterion-runtime-io` | System effects without HTTP: the reactor, files, connections, addresses, the clock, the environment, standard input, random bytes, cryptography, time zones, and TLS for connections that a program opens | `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-panics`, `asterion-runtime-tasks`, `asterion-runtime-mlkem`, `argon2`, `jiff-tzdb`, `libc`, `ring`, `rustls`, `rustls-native-certs`, `tokio`, `tokio-rustls`, `zeroize` | yes |
| `asterion-runtime-memory` | Copying, filling, and comparing memory: the files of LLVM in C++ for the five functions of C that everything calls | `cc` to build it | yes |
| `asterion-runtime-mlkem` | ML-KEM-768 for the keys of TLS: the files of mlkem-native in C, and the three calls of them | `zeroize`, and `cc` to build it | yes |
| `asterion-runtime-tasks` | Tasks: the table of tasks, schedulers, scopes, channels, publishers, locks, turns, waking, and how work outside the program waits for one | `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`, `asterion-runtime-panics`, `tokio` | no |
| `asterion-runtime-panics` | Panics and failures: how they end the program, the calls that a panic lists, `catch_panic`, and standard output | `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-values`, `asterion-runtime-fibers`, `corosensei`, `libc` | yes |
| `asterion-runtime-fibers` | What clauses have left to do after `resume`, fibers, their stacks and guard areas, the frames of calls, the signal handler that turns a full stack into a panic, the calls into compiled code, and what each thread does now | `asterion-abi`, `asterion-runtime-objects`, `corosensei`, `libc` | yes |
| `asterion-runtime-values` | What objects hold: text, numbers, arrays, lists, records, bytes, and the objects of handlers | `asterion-abi`, `asterion-runtime-objects`, `regex` | yes |
| `asterion-runtime-objects` | The memory of objects: reading and writing words at addresses, their counts, the allocator, the value and stop signal that a function that can stop gives back, and the upward calls | `asterion-abi`, `libc` | yes |

The READMEs of [`asterion-mir`](../compiler/crates/asterion-mir/README.md), [`asterion-mir-lower`](../compiler/crates/asterion-mir-lower/README.md), [`asterion-mir-simplify`](../compiler/crates/asterion-mir-simplify/README.md), [`asterion-mir-counts`](../compiler/crates/asterion-mir-counts/README.md), [`asterion-mir-verify`](../compiler/crates/asterion-mir-verify/README.md), [`asterion-codegen-native`](../compiler/crates/asterion-codegen-native/README.md), [`asterion-abi`](../compiler/crates/asterion-abi/README.md), and [`asterion-runtime`](../compiler/runtime/README.md) describe each step and its checks.

### For a debugger
`asterion debug` (`[PRG-76]`) builds a program that gdb and lldb can read. It goes the same way with these differences:

- `asterion_mir_lower::lower_for_debugger` also gives `Names`: each function with its name, its file, and its variables, and each type with its fields. Each variable has a local of its own, and no value is let go of before the block of its variable ends.
- The counts are added, but the passes that make a program faster do not run, and Cranelift does not optimize. Each variable is stored in the frame of its function, where the debugger reads it.
- `asterion_codegen_native::executable_for_debugger` writes an ELF file whose header names the image as well, so that the system maps it, with the sections of DWARF: names, lines, variables, types, and how each function makes its frame. `readelf` and `objdump` read them.
- The scripts in `asterion-cli/src/build/debug/` show the values, the calls, and the tasks. `asterion_values.py` is for both debuggers.

`ASTERION_FOR_DEBUGGER=1` makes a debug build of `asterion` build every program like this, so `ASTERION_FOR_DEBUGGER=1 asterion build` leaves a file to look at. [Decision 0060](../design/decisions/0060-debuggers.md) says why it is so.

### Releases
`just dist` makes the files of a release in `compiler/target/dist`: an archive for `linux-x64` and one for `linux-arm64`, `install.sh`, the extension for VS Code, `asterion.cdx.json`, which lists what is inside, and `SHA256SUMS`. It needs `clang`, `npm`, `curl`, `perl`, `make`, and `patch`, and works on both kinds of machine. An archive has `asterion`, `ast`, the start programs for both machines, and the licenses of all packages inside.

To make a release, a person sets `version` in `compiler/Cargo.toml` and, with its lock file, in `editors/vscode/package.json`, takes the sentences out of the documents that say that there is no release, and pushes a tag with the same version, such as `v0.1.0`. GitHub then runs all checks, builds the programs of each machine on one of its kind, tries the archives on both, and makes a draft of the release, which a person reads and publishes. `install.sh` finds a release only after that. To try the script before, give it the folder:

```text
$ sh install.sh --from "file://$PWD/compiler/target/dist" --to /tmp/asterion
installed asterion 0.1.0 (fce2cbd18495 2026-12-22) in /tmp/asterion
```

Who wants to know that a file comes from this repository, and from which commit, asks GitHub: `gh attestation verify asterion-linux-x64.tar.gz --repo jonmest/asterion`.

[Decision 0040](../design/decisions/0040-releases.md) says why it is so, and which parts of a release come out the same when they are built again.

### What costs nothing, and what does
Clean code should cost what the same thing costs by hand. `tests/abstractions/` compares both, in instructions and objects for one element, and `costs.txt` there has all numbers (decision [0137](../design/decisions/0137-the-clean-form-costs-what-it-costs-by-hand.md)). Much depends on whether a function is put in the place of its call, as small ones are. One that is long or calls itself is not.

Each line there has the numbers of two programs: one without a server, and one with one, where a panic ends only the request and each call can be stopped. The table is about the first.

| | Costs nothing | Costs something |
|---|---|---|
| Arrays | `map`, `filter`, `fold`, `any`, `find`, `enumerate`, and `zip`, against a loop, also several of them in a chain | |
| Effects | A clause that answers, one with a state, and one that leaves | A little, if the function with the effect is not put in place |
| `Option`, `Result`, `Fail` | `map`, `unwrap_or`, and a failure, in a function that is put in place | An `Option` that comes back from a function that is not put in place, a little. A failure there has to find who takes it, and its `Result` is an object |
| Records | Changing one in a loop, taking it apart, passing it on, and a pair as the result of a function | |
| Others | Traits, opaque types, closures, `with`, `defer`, default values, a text with values in it | A loop over a `Map`, against one over an array. A `Stream`, against a loop. A format that gets one part after the other |

`just costs-write` writes the numbers of today.

### Switches for people who work on the compiler
| Variable | What it does |
|---|---|
| `ASTERION_RUNTIME` | The file of the start program for every program, instead of `asterion-start` or `asterion-start-plain` next to `asterion`. If it cannot be read, the compiler prints `error: cannot read the runtime library of the native target at <path>: <reason>` and tells you where it comes from; it exits with 1. A file that was built for another version of `asterion` is refused as well: a start program has a mark with a number that is made from the list of the functions of the runtime library and the form of the image. |
| `ASTERION_RUN_WITH` | The program that `asterion run` and `asterion test` start for an executable that is for another machine, with the executable and its arguments after it, such as `qemu-aarch64-static`. Without it they start the executable itself, which works only if the system knows how to run it. For a program for this machine it has no effect. |
| `ASTERION_PARENT` | `asterion` sets it to the number of its own process when it waits for a program, such as the tests of one package in a workspace. The program then ends when `asterion` ends, however that happens |
| `ASTERION_PASSED_TESTS` | `asterion test --watch` sets it for the `asterion test` that it starts: a file with a number for each test that passed. A test that would get the same number again, because nothing that it can reach is different, is left out |
| `ASTERION_COVERAGE` | `asterion test --coverage` sets it for the program that runs the tests: a file in memory with a byte for each place in `Program::points`, which the runtime library sets to 1 when the program comes there. The code calls it only when it was compiled for this |
| `ASTERION_SPARE_THREADS` | How many spare threads a program has beside those for its tasks, in place of 2 to 8. `asterion debug` sets it to 0, because a thread that a person stopped looks as if it was held up |
| `ASTERION_CHECK_OBJECTS` | When it is set to anything other than `0`, the runtime library checks at the end whether any object is still alive: an object left alive means that a reference count is wrong, and `main` then exits with code 3 after printing `objects still alive: <alive> of <made>`. The value `2` also marks every object before it and poisons it when it is freed, so that a count changed after the free stops the program at once with `the compiler made a mistake: the reference count of an object changed after it was freed, so a count was one too low before`. For this, the memory of the last 262,144 freed objects is not used again, or of fewer if they have more than 64 MiB together. `asterion test` sets `ASTERION_CHECK_OBJECTS=2` for the tests; `build` and `run` do not set it. When the value is `1` and no object is left alive, `main` writes `objects made: <made>, with <bytes> bytes` to standard error before it ends, and in a second line `blocks made: <made>, with <bytes> bytes` for the memory that the runtime library took for itself. A program that copies all it has at each step shows there, however fast the machine is. A program that does not get the 64 GiB of addresses for its allocator, as after `ulimit -v`, ends with an error then |
| `ASTERION_COUNT_TEXTS` | The path of a file to which each native program and each native test adds a line at its end while objects are checked: how many of its texts had at most 7 bytes, 8 to 16, 17 to 32, and more. Texts that are written in the program are not counted. |
| `ASTERION_WITHOUT` | Only for native programs on x86-64: the name of something that compiled code needs of a processor, such as `avx2`. The program then does what it does on a processor without it: it says so and exits with 70. The names are in `X64_NEEDS` of `asterion-abi` |
| `ASTERION_DEBUG_CORE` | If it is set, even to `0`, the compiler prints Core to the error stream before lowering it to MIR. |
| `ASTERION_DEBUG_MIR` | If it is set, even to `0`, the compiler prints MIR with its reference counts and the number of each statement to the error stream. On a failure of the check of MIR, this is shown instead of the hint to set it. |
| `ASTERION_DEBUG_SIZE` | If it is set, even to `0`, a native build prints how many blocks and instructions the code has when the code generator gives it to Cranelift, and how many bytes the image has, to the error stream. |
| `ASTERION_DEBUG_TIME` | If it is set, even to `0`, a native build prints how long each of its steps took to the error stream: for `build`, `run`, `dev`, and `test`. |
| `ASTERION_DEBUG_CLIF` | If it is set, even to `0`, a native build prints to the error stream, for each function, the Cranelift IR after Cranelift has optimized it and the instructions it chose before the registers are named. It is long: use it on a small program. |
| `ASTERION_CHECK_MIR` | The check of MIR runs after lowering and after adding reference counts unless this variable is exactly `0`. |

A debug build of `asterion` also reads `ASTERION_COUNT_SLIP` to break reference counts on purpose in tests of the checks, and `ASTERION_FOR_DEBUGGER` to build every program as `asterion debug` does; release builds ignore both.

### What is not there yet
The `Feature` enum in `compiler/crates/asterion-mir-lower/src/problem.rs` lists what the native target refuses. The compiler shows the message after `not yet on the native target:` and writes no executable. Two of its entries are not in the table, because every program with them runs: code after `resume`, and closures that change a variable. They stand for a mistake of the compiler.

| What the program uses | Message |
|---|---|
| An effect of the system, or an operation of one, without a function in the runtime library | `the effect \`<effect>.<operation>\`` |
| A built-in function that the lowering does not have | `the built-in function \`<name>\`` |
| Operations with more than eight parameters in a `handle` whose clauses go on after `resume` | `operations with more than eight parameters in a \`handle\` whose clauses go on after \`resume\`` |
| A `handle` around calls whose effects have a row variable (listed in the enum) | `\`handle\` around calls whose effects have a row variable` |
| Effects whose type depends on a type parameter | `effects whose type depends on a type parameter` |
| Types that implementations choose | `types that implementations choose` |
| More than 32 type parameters in the same code, with those of the code around it and the types that implementations choose for them | `\`<name>\` uses <count> type parameters at the same time, and 32 is the most` |
| Billions of functions, fields, or other parts | `programs with billions of parts` |
| Traits that other traits require | `traits that other traits require` |
| Foreign code | `foreign code` |
| This kind of program | `this kind of program` |

An operation of a system effect for which the runtime library has no function has the message `not yet on the native target: <operation>` in `asterion-mir-lower/src/statics.rs`.

### Tasks and processor cores
`std/async` runs in the runtime library. Each task runs on a fiber, a stack of its own: 8 MiB of address space, of which only the used pages take memory. In `main`, the tasks of a scope are handed to the threads of Tokio: by default one thread for each processor core, so tasks can run at the same time on different cores. A task that waits puts its fiber aside; when it is ready again, the thread that made it ready goes on with it, once its own task waits, and nobody is woken for that. One more thread watches all of them. If a task runs for longer than about a tenth of a millisecond, what waits behind it goes to another thread, which also looks after connections and timers from then on. While all goes well, the watcher looks less often, at least once in a millisecond. If as many tasks calculate as there are threads, it calls a spare thread that rested until then; there are 2 to 8 of them, so more long calculations than that still hold up the others. The work of the runtime library for connections and databases waits in the same lines as the tasks, so a task that calculates holds up none of it. It is started with `reactor::begin`, and never by Tokio itself (decision 0114). Values that one task hands to another (the closure and handlers of a task, a value sent on a channel or published, the result of a task, or a value stored in a handler that tasks share) are marked shared, so from then on their reference counts change in atomic steps. In a test, or under `async.simulated`, there is one thread and a fixed order: tasks take turns one after another in the order they were started, with a simulated clock.

On JavaScript, tasks take turns on one thread: a task runs until it waits, and then another one runs. A task that waits on a channel, a lock, a timer, or another task lets the others go on, but two tasks never run at the same moment. `[EFF-32]` says that a program shall not rely on either order, on either target, so a program that works on one works on the other. `async.simulated` has the same fixed order on both targets.

A program can see these differences between the targets, which [decision 0029](../design/decisions/0029-the-native-spine.md) lists:
- **The time of tasks.** On the native target tasks run at the same time on several cores; on JavaScript they take turns. `[EFF-32]` forbids a program from relying on either.
- **A handler around a scope.** A task cannot use an operation of a `handle` around its scope whose clauses go on after `resume`, because what such a clause has left to do waits until the code of the `handle` ends, on the thread that runs it. This is an error on every target (`[EFF-58]`). `Program::unreachable_handlers` of `asterion-core` finds it: it goes from each effect out through the code around it to its handler, and every function has a summary of the effects that its tasks use, so calls are followed. Where it could miss something, the native target still panics with a message that says so.
- **What waits after `resume`.** A clause that does something after `resume` is two functions natively, and a generator in JavaScript. What it has left to do waits in a list of its `handle` on both, and at most 5 million clauses of one `handle` can wait there (decision [0125](../design/decisions/0125-effects-and-tasks-cost-what-they-do.md)). Natively, a `handle` runs its code on a fiber instead if a clause calls `resume` inside of another `handle`; then an endless loop ends when the stack is full.
- **Panics that end less than the program.** Only a test can catch a panic, with `assert_panics`, and a panic in a request of `http.serve` ends that request (`[PRG-100]`, decision `0068`). On the native target, most panics leave the code with a stop signal and let every function release what it owns. A panic that cannot give back its message, such as running out of stack, running out of memory, or a panic inside the runtime library, throws away the code and its stack, so what that code owned leaks. In a request, such a panic ends the program. In a test, the runtime library counts these panics; if any happened and objects are still alive, the check of objects at the end prints `note: <N> caught panics threw their code away, so <M> objects that it left are not counted` instead of failing. JavaScript frees those values with its collector.
- **The calls of a panic.** Both targets list the calls that have not ended (`[MODE-42]`). Core keeps the line and the function of each expression beside a body (`Places`), and the lowering to MIR gives them to the locals that the expression computes, also when the inliner copies a function. On the native target, the image has a sorted table with the place of all its code (`lines.rs` of `asterion-abi`, which describes its format), and a panic goes through the frame pointers on the stack (`frames.rs` of `asterion-runtime-fibers`) and looks up the address that each call comes back to. The table says which places a panic lists: those of calls, and of what can panic. In JavaScript, the table has the line and column of each call in the file, and a panic asks V8 for the calls. The two print the same text.
- **What a task does now** (`[PRG-55]`, `[PRG-56]`). A signal asks each thread, and the same table says where it was. In the runtime library the frame pointer is not reliable, because the libraries of Rust and C use its register for something else. So the program calls each runtime function through a short piece of code that notes the call for the thread (`entries.rs` of `asterion-runtime-objects`), and the list starts there (`interrupted.rs` of `asterion-runtime-fibers`).
- **More names for profiles** (`[PRG-56]`, `[PRG-57]`). If the program reaches `processor` or `memory` of `Inspect`, the lowering gives each new object a place named `new` and its type (`Sites::making`), and the table also names the functions of the standard library. Any other program has neither.
- **The message of a panic in a task.** The other tasks run their `defer` code before the program ends, for at most 5 seconds (`[EFF-35]`). A native program writes the message of the panic before that, and JavaScript after it.
- **Running out of stack.** Both targets stop with the panic `the program ran out of stack: ...` (`[EXP-48]`); only the amount of memory used to reach it differs.

**The public test suites.** `tests/suites/` has what others collected for the formats and protocols of the library, such as `yaml-test-suite` and Project Wycheproof, and `tests/suites/README.md` says how they run. The ratchet `failing cases of public test suites` counts what is wrong today, and only goes down.

**The list of programs.** `tests/native.txt` names the conformance programs that the native target runs, with no value left alive. The test `native_programs_do_what_javascript_does` runs each of them on both targets, which have to give the same output and the same exit code. The programs in `tests/conformance/native/` use what a browser does not have, such as files and `std/crypto`: they run only natively, and a test checks that the compiler refuses them for the browser. The ratchet `conformance files not on the native target` in `compiler/ratchet.toml` counts the files that are not in the list yet. It only goes down: add a file to the list when it works, then run `cargo xtask ratchet`.

**Two recipes.**
- `just random-native seed count` makes random programs, runs them on both targets, and compares what they print and how they end. This is differential testing. There are six kinds: programs about loops that hand their elements on in an array, programs about steps that change something inside of a variable, programs that calculate with numbers with a point, programs about values and calculations, programs about what happens when, with handlers, code after `resume`, `defer`, failures, loops and functions that are left early, streams, tasks, and traits whose implementations choose types, and programs in which closures, clauses, and deferred code change a variable while a function still reads its value. The native ones run with `ASTERION_CHECK_OBJECTS=2`. The same test runs in `just check` with 40 programs. A program that the native target refuses is counted as skipped.
- `just native-memory` runs the programs of `tests/native.txt` under valgrind. It stops with a message if valgrind is not installed.

## The Small Crates
| Crate | Job |
|---|---|
| [`asterion-span`](../compiler/crates/asterion-span/README.md) | Basics that all others share: numbers for files, names, and places |
| [`asterion-spec`](../compiler/crates/asterion-spec/README.md) | The text of every rule, generated from `design/spec/`. `asterion doc` prints it |
| [`asterion-diag`](../compiler/crates/asterion-diag/README.md) | What a message consists of: a rule, a place, a text, and hints |
| [`asterion-render`](../compiler/crates/asterion-render/README.md) | Shows messages in color, or as data for other programs |
| [`asterion-fmt`](../compiler/crates/asterion-fmt/README.md) | The formatter |
| [`asterion-doc`](../compiler/crates/asterion-doc/README.md) | The documentation of packages, in the terminal, as a website, and as `4-library.md`, and the examples in comments |
| [`asterion-proto`](../compiler/crates/asterion-proto/README.md) | Code from `.proto` files, for `asterion proto`: a record for each message, and an effect for each service |
| [`asterion-lsp`](../compiler/crates/asterion-lsp/README.md) | The language server. It speaks the Language Server Protocol over the streams that `asterion lsp` gives it, and gets the files from there as well. After a change, it compiles the package again with `asterion_compile::analyze`, which also makes an `Index`: the type and the declaration at each place of the code, and what the program declares, which `Compilation::members`, `names`, and `variants` turn into the candidates of completion. Completion reads the text in the editor to find out what is asked, such as what can follow a dot, and answers from the latest analysis even if the text changed since, because a place before the change is the same place in both texts. Code before a dot that the analysis could not check, as in `model.title.`, where the dot has no name after it, is found in the analysis before, or in an analysis of the text without the dot. Names that need an import come from `Compilation::importable`, which looks through all modules that the file can use. Signature help finds the function of a call among the same candidates. A rename is compiled before it is given to the editor, and refused if code would mean something else. The sources of the standard library are written into the cache folder by `asterion-cli`, so that a jump to a declaration of the library lands in a file ([decision 0025](../design/decisions/0025-a-language-server.md)) |
| [`asterion-cli`](../compiler/crates/asterion-cli/README.md) | The `asterion` command |
| [`asterion-rename`](../compiler/crates/asterion-rename/README.md) | Writes programs anew after names of the standard library changed. It is not part of the compiler |
| [`xtask`](../compiler/crates/xtask/README.md) | Our own checks of the repository. It is not part of the compiler |

## Three Habits You Will See Everywhere
**Numbers instead of links.** A tree is stored as a list, and its parts refer to each other by their position in the list. `ExprId` is such a number. This is fast, and easy in Rust.

**Keep going after a mistake.** Code that cannot be understood is marked as an error, and the other steps ignore it. One mistake should give one message.

**No surprises.** The steps never read files, look at the clock, or keep hidden state. The same input always gives the same output.

## If You Have Half an Hour
Read these files, in this order:
1. `asterion-syntax/src/lexer/lex.rs`
2. `asterion-syntax/src/grammar/control.rs`: `if`, `match`, and loops
3. `asterion-resolve/src/code/tree.rs`: what code looks like after step 2
4. `asterion-resolve/src/modules/names.rs`
5. `asterion-check/src/code/operators.rs`: how `+` and `==` are checked
6. `asterion-check/tests/cases/*.txt`: wrong programs. The message for each is in `tests/it/snapshots/`
