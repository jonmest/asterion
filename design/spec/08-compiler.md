# 08 — What the Compiler Promises

How the compiler is built is explained in `docs/2-compiler.md`. These are the promises that users of the language can rely on.

- **[ARC-02]** **All errors at once:** The compiler SHALL continue after an error and report all independent errors. Code that could not be understood is marked, so that it does not cause further messages.
  - Such a mark can only be made together with a reported error, so a program that contains one never runs.
- **[ARC-28]** **Order of checks:** If a function has type or effect errors, its modes are not checked, to avoid misleading messages. Errors in one function SHALL NOT prevent checking of others.
- **[ARC-04]** Every message names the rule behind it, such as `[MOD-05]`, where there is one.
- **[ARC-22]** **Messages:** Every message SHALL say what is wrong in plain words, point to the place, and suggest a fix where one is known. `asterion explain MOD-05` prints the rule behind it.
- **[ARC-21]** **Errors and warnings:** Anything this specification forbids is an error. Warnings are for code that is valid but probably wrong, such as unreachable match arms, and unused variables and imports. `--deny-warnings` turns them into errors. There is no way to turn a warning off globally; a single one is silenced where it occurs, by rewriting the code (for example `let _ = x`). A variable that the code only gives values to with `=` is unused too. The parameters of a function at the top level of a module are variables as well, unless the program uses the function as a value, because its type asks for them there; those of functions in traits, implementations, and `extern` blocks are not warned about. A name that starts with `_` is never warned about.
- **[ARC-05]** The syntax tree SHALL contain the whole text of a file, including spaces and comments.
- **[ARC-06]** Parsing a file SHALL NOT depend on any other file.
- **[ARC-20]** **Limits:** The compiler SHALL NOT crash or run forever, whatever the program looks like. Nesting, the size of types, and checking of patterns have fixed limits, which are the same on every machine. Reaching one is reported as an error. Lowering one is a breaking change.
- **[ARC-25]** **Reproducible builds:** The same source, lock file, and compiler version SHALL give byte-for-byte the same output, on every machine and in every directory. The output contains no time, no name of a machine or a user, and no path outside of the program.
- **[ARC-24]** **Formatting:** `asterion fmt` has one style and no options. Formatting SHALL NOT change the meaning of a program or lose comments, and formatting twice gives the same result as once.
- **[ARC-18]** **Targets:** A target is what a program is turned into: JavaScript or machine code. The same program SHALL give the same results on every target.
