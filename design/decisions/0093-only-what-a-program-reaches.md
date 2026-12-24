# 0093 — Of the Standard Library, Only What a Program Reaches Is Checked

**Date:** 2026-12-24

**Status:** Decided. It changes how `asterion` works inside, and nothing that a program or its messages show.

## Context
Every command prepared the modules of the standard library that a program imports, directly or not: it read them, resolved their names, checked them, and turned them into Core. The program itself took less than a millisecond of the time. A tiny program has 21 modules with 609 functions, and calls 80 of them, also through others. A first service calls 466 of 1,579 in 106 modules, and a first page 627 of 2,042 in 136.

Where the time went, of 100 parts for a first page with `std/web/page` (a sampling profile of the release build):

| Step on the library | Part |
|---|---|
| Checking the code of functions | 25 |
| Reading text into trees | 11 |
| Collecting the places of all nodes, for messages | 12 |
| Resolving the code of functions | 12 |
| Turning it into Core | 10 |
| Resolving signatures | 10 |
| Checking signatures | 5 |
| Looking for imports that nothing uses | 4 |
| The steps on the program, with those that look at all code together | 7 |

## Choice
**A declaration of the library goes through a step when something asks for the result.** The names of the modules that a program can reach are read as before. After that, the checker asks for the signatures that the program uses, and turning the program into Core follows its calls into the library, one function after another (`Program::reach_of`). What was made is kept for the next program with the same `Library`.
- **What comes out is the same.** The steps on a function of the library see only the library, never the program that asks. One thing in a program can change what the checker finds out about the library, an implementation that is not allowed, and then all of it is still checked again. A function in a trait of the program with a name that the library uses as well did the same before, for no reason: code only calls functions of traits that its module can name (`[EXP-39]`), and the library names none of a program.
- **Mistakes in the library are found where the library is changed.** `asterion check stdlib/src`, the language server for a file of the library, and the tests look at everything. A program that is built and reaches a broken function still gets its message.
- **`asterion check` and the language server need even less**, because nobody runs the program. For the messages about the program, the signatures of the library are enough, with one exception: whether a change of an array in a loop or a clause copies it (`[EXP-07]`) depends on the code of the functions that are called there. So only what such loops and clauses reach goes through the steps. If a dependency has foreign code, everything that the program reaches does, because the check says whether that code is among it (`[PKG-11]`).
- **Types that grow without end** (`[TYP-32]`) were looked for in the library together with the program. A circle can only go through the library if the program writes a function with type parameters of its own in an implementation of a trait of the library, such as `map` of `Iter`. Only then are the declarations of the library looked at too.
- **The programs of one `Library` share its table of names.** Each compilation had a copy before, to which a name that the library needs later could not be added with the same number. The table only grows, and no output depends on the numbers.

## What it gave
Processor time of the release build, the best of 12 runs on the same machine, and the memory of the language server with a first page open:

| Command | Before | Now |
|---|---|---|
| `asterion check` of a tiny program | 98 ms | 18 ms |
| ... of a first service with `std/net/http` | 326 ms | 51 ms |
| ... of a first page with `std/web/page` | 464 ms | 68 ms |
| ... of a new app, three packages | 610 ms | 133 ms |
| `asterion build` of the page | 495 ms | 182 ms |
| Language server, until the first answer | 1.8 s | 0.2 s |
| ... after each change of the text | 63 ms | 5 ms |
| ... memory after 50 changes | 261 MB | 63 MB |

All messages, Core, JavaScript, and MIR of 745 programs, those of `examples/`, `design/examples/`, and `tests/conformance/`, stayed the same. A test counts the functions of the library that go through the steps for a tiny program, so that it does not depend on the machine.

Of the time that is left for a check, two thirds go into reading text into trees. Of a build, a third does, and half goes into the functions that the program reaches, spread evenly over the checker.

## What we did not choose
- **The library after all steps inside of the executable**, made when the compiler is built. A build script that makes it needs the whole compiler before the compiler, so every build would compile the checker twice. As a file in the repository, it would be some megabytes that change with each line of the library, in every branch at once. It would also need a form for the types of four crates, which every change of one of them changes. Most of what it would save is saved by not doing the work.
- **A file in the folder for caches.** It can be old, broken, or not writable, and the first command after an installation would be as slow as before.
- **Reading the code of functions only when a program reaches it.** We estimate that it saves less than a tenth of a build, and perhaps a quarter of a check, which is fast enough now. Trees with holes would have to be filled later with the right numbers.
- **One store of tokens for all files.** It saved 2 MB and no time.
- **Several cores.** The processor would do the same work, and the parts of a tree cannot be shared between threads.
