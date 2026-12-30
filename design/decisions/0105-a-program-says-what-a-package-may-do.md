# 0105 — A Program Says What a Package May Do

**Date:** 2026-12-30

**Status:** Decided. The owner agreed to `titles = { version = "1.0", allows = [] }`. How it works is decided here. It takes the place of the list `foreign` under `[trust]`. Rules: `[PKG-11]`, `[PKG-12]`, `[PKG-17]`.

## Context
The types of a package say everything that it does, but nobody reads the types of a package again after each update. A package that turns text into titles has no reason to open a connection. When a new version does, because its author was robbed of their account, `main` has `Http` in its row already in most programs, and nothing looks different. Only foreign code was asked about: a program listed the packages whose JavaScript it runs.

## Choice
**Without `allows`, a package may only calculate.** The other way was to allow everything and to show it in `asterion audit`. But then the line that needs the most care, the one that somebody copied from a README, would say nothing, and what it allows would be written down nowhere. A list that is empty and a list that is missing would also mean opposite things. Now both mean the same, and what a package does can be read where it is named. The price is one more change of `asterion.toml` for a package that does something. The message has the whole line, ready to copy. In this repository, 6 of 17 packages with dependencies needed it.

**One list for both, and `IO` is the word for foreign code.** `foreign = ["ui"]` under `[trust]` is gone. `IO` marks calls to foreign code already (`[PRG-08]`), so there is no new word, and no second place to look at. A foreign function with `does ()` or a private one needs `IO` as well, because only its author says that it does no more. Whoever allows `IO` allows everything, and the message says so.

**What counts is what this program reaches,** as before for foreign code, and not everything that the package has. A package for spreadsheets that can also load one from an address may be `allows = []` in a program that never calls that function, which is the truth about this program. The costs: a call that is added can ask for more. That is a good moment to ask. The alternative, everything public in the package, would make people allow what they do not use, and then the list protects less.

**What a function gives counts, and not what it gets.** Until now, `asterion audit` counted every effect in a signature. By that, a package with a handler for tests, `fn fake(body: fn() -> i32 does Files) -> i32`, uses `Files`, and it is the one function that cannot. So types are read by their side: what is in a result, or what a callback of the caller is called with, can run code of the package. The compiler looks through records, sum types, names for types, and the operations of effects, and into type arguments by how the type uses them. It does not look into an `opaque` type, because only functions of its module can call what is inside, and those have the effect in their own row. There a type argument counts, whatever it is for: that can ask for an effect that is only passed on, and never misses one.

**A line speaks for what comes with it.** A package that needs another one has the effects of that in its own types, or it handles them, and then nothing happens outside. For foreign code, the line of the package that brings it needs `IO`. Until now the program had to name the inner package, which it does not know, and whose name in `[trust]` said nothing about who brought it. Two dependencies that need the same package are judged apart: one can use its connections, and the other only its types.

**No exception for packages of the same workspace.** They are written by the same people, so there is less to fear. But a rule with an exception has to be remembered, and for own packages the line says something else that is worth it: that the package with the prices only calculates. In `examples/`, most lines stayed as they were.

**`asterion update` refuses.** It looks at the program with the new versions before it writes anything. If a line does not allow what a new version does, nothing is updated, as with a change that a version does not say. There is no `--accept` for it: whoever wants it changes the line, and it stays there to be read. Otherwise the update would go through, and the next build would stop, perhaps on another machine.

**An effect that is allowed too much is an error if the package cannot have it at all,** because it would be there for a later version. If only this program does not need it, `asterion audit` says so and nothing stops, because a build and a test of one program reach different code.

**A package without `main` starts at everything public in it.** Before, every dependency with foreign code counted for it, reached or not, while `asterion audit` said that nothing reaches it.

**An implementation leads to all of its functions,** as the rule said. The compiler left out those that nothing calls, which needs the code of the standard library. Now `asterion check` need not look at that code to answer, and says the same as `asterion build`.

## What we did not choose
- **Rights while the program runs,** as in Deno. They hold for the whole process, and not for a package. The types know it before, for each package.
- **Finer rights,** such as `Files` for one folder or `Http` for one address. A handler around the call does that today, with code that everybody can read: it answers `Files` for the package and refuses other paths. A list of patterns in `asterion.toml` would be a small language of its own.
- **Allowing by function.** It would name functions of a package that move in each version.

## Costs
- A package that asks for `Async` or `Clock` has these in its line as well. They do no harm, but leaving them out would be an exception that somebody has to know.
- The check knows what types say. A package can still calculate something wrong on purpose, use up the memory, or give back a text that the program then runs. `allows = []` does not make a package good, it makes it unable to do anything itself.
- The editor does not show these errors, as it shows no others of `asterion.toml`.
