# 12 — Tools

Commands for everyday work. Those that make, build, and publish packages are in `11-packages.md`, tests are in `02-modules.md`, and formatting is in `08-compiler.md`.

- **[CMD-01]** **Checking:** `asterion check [<path>]` shows the errors and warnings of a program and of its tests, and builds nothing. `<path>` is a directory or a file (`[PKG-32]`). All packages of a workspace are checked. A file of a package is checked as a part of it, and only the problems of this file are shown. A file of the standard library is checked as a part of the library in its folder (`[PKG-24]`), and that folder as the whole library.
  - The messages go to the standard error, each one once, and after them a line that counts them, such as `1 error and 2 warnings in 12 files`. The exit code is 1 if there is an error, and with `--deny-warnings` also if there is a warning.
  - `--json` writes each problem to the standard output instead, as one line with a JSON object. Its `severity` is `error` or `warning`, `rule` is the ID of the rule or `null`, `message` is the text, and `location` has the `path`, the `line` and the `column`, which both count from 1, and the `start` and `end` in bytes. `labels`, `notes`, and `hints` are the other parts of the message.
- **[CMD-02]** **Again after each change:** With `--watch`, `asterion check` and `asterion test` go on, and do the same again after each change of a file: of `asterion.toml` and of what is in `src/` and `tests/`, of the package and of the packages that it uses by path, or of each package of a workspace. The command starts once the files stay the same for a moment, which is a second if one of them is empty now, because whoever writes a file often empties it first. It clears the terminal, if it writes to one, and first says which file changed.
  - What still runs is ended first, and by force after 5 seconds. Ctrl-C ends the command and what runs in the same way.
  - `--watch` is for commands that answer a question and end. A program or a page that a person uses while the code changes has `asterion dev` (`[CMD-08]`), so `asterion run` has no `--watch`, and says so.
  - A test runs again if it did not pass, or if its code or other code that it can reach is not the same as when it passed. A line says how many tests were left out. After a failure, all tests of that run go again, also those that passed. A file that a test reads while it runs is not looked at.
- **[CMD-08]** **Working on a program:** `asterion dev [<path>] [-- <arguments>]` builds a native program and runs it as `asterion run` does, and starts it again after each change of a file that `[CMD-02]` names. `<path>` is a directory or a file (`[PKG-32]`). A page is served instead (`[PKG-22]`), also if its `main` is for both targets, and for an app both happen (`[PKG-30]`).
  ```text
  $ asterion dev shop -- --port 8082
  built in 0.31 s
  shop is at http://127.0.0.1:8082

  changed: shop/src/cart.ast
  built in 0.12 s, started again
  shop is at http://127.0.0.1:8082
  ```
  - The program that runs goes on until the next one is built. Then it is asked to end, as by `SIGTERM` (`[PRG-05]`), so that its `defer` expressions run, and is ended by force after 5 seconds. The next one starts when it is gone, so that it can listen at the same port.
  - A build that fails shows its messages, and the program from before goes on. A build that gives the same program does not start it again. Files that change while a build runs are built before anything starts.
  - A program that ends by itself, or fails, does not end the command: its exit code is shown, and the next change starts it again, whatever changed.
  - The lines of the command go to the standard error, and nothing changes or clears what the program writes. Nothing is written into `dist`.
  - The program reads the keyboard if the command was started in a terminal. Otherwise its standard input is empty.
  - Ctrl-C, `SIGTERM`, or closing the terminal ends the program first, in the way that is said above, and then the command by the same signal. If the command is ended in any other way, the program gets `SIGTERM` too.
  - `--port` and `--api` are for a page, and an error for a native program, as arguments are for a page. With `run`, `dev`, and `debug`, all that comes after `<path>` is for the program, also without `--`. After `--`, it is also without `<path>`, which is then the current directory.
- **[CMD-03]** **What tests reach:** `asterion test --coverage` runs the tests of a native program, and then shows on the standard output, for each file of the package that is not a test file, how many of its lines the tests reached, and which lines they missed, such as `4, 9-12`:
  ```text
  src/cart.ast   91%  30 of 33  missed: 12, 40-41
  src/main.ast    0%  0 of 6  missed: 9-14
  all files      76%  30 of 39
  ```
  - The lines that count are those where a statement starts, the value of a block, an arm of a `match`, a side of an `if`, or the body of a function, a closure, a loop, or a clause of a handler. A line is reached if one of these on it was. The code of tests does not count, and neither does that of other packages.
  - The same is written into `dist/lcov.info`, in the format of lcov, which editors and services read.
  - Without `--coverage`, the program has no code for it. The tests of a page run as JavaScript and have no coverage, which the command says.
- **[CMD-04]** **Trying a few lines:** `asterion run -` runs what the standard input has: a file, or lines that no `main` is around. Lines are imports and other declarations, and then statements, which are the body of a `main` that leaves out its effects (`[PRG-78]`).
  ```text
  $ asterion run - <<'END'
  import std/system/files (Files)
  print_line(files.read_text("name.txt")?.trim())
  END
  ```
  - Everything else is as in a file. Nothing is imported that the lines do not import, and the value of the last line is not printed, so lines that work here work in a program as well.
  - Inside of a package (`[PKG-32]`), the lines take the place of its `main`, so they can import its modules and dependencies.
- **[CMD-05]** **Examples in comments:** A block of code marked `ml` in a documentation comment (`[LEX-05]`) of the program is an **example**. It is written as lines are (`[CMD-04]`): imports and other declarations, and then statements.
  ```ml
  /// The sum of the prices.
  ///
  /// ```ml
  /// import cart
  ///
  /// assert(cart.total([1, 2]) == 3)
  /// ```
  pub fn total(prices: Array[i32]) -> i32 = prices.fold(0, fn(sum, price) sum + price)
  ```
  - An example is a file of its own, so it has the imports that a reader needs. It can import the modules of its package as test files do, and also as other packages do, with the name of the package before them.
  - `asterion test` runs the statements of each example as a test of the module, called `example of` and the name of what the comment is about, such as ``ok cart: example of `total` ``. An example without statements is compiled and not run. That is the way to show code that needs the network, for example: in a function. `asterion check` reports the mistakes in examples, at their lines in the comment.
  - Blocks with another mark, or without one, are text. The examples of dependencies are not run.
- **[CMD-06]** **Reading the documentation:** `asterion doc [<name>]` shows the public declarations of the package or of the packages of the workspace that the current directory is in (`[PKG-32]`), of their dependencies, and of the standard library, with the comments above them.
  - Without a name, it lists the modules, each with the first paragraph of its comment. Modules have the paths that other packages import them by. A module that other packages cannot import is not there (`[MOD-34]`).
  - An index (`[MOD-33]`) shows what it passes on with the comments of the declarations, in the order of the index, and then its own declarations. A comment above an import that passes on names is the heading of a group, which goes on until the next one.
  - A page shows, after these groups, the functions that are called with the name of the module, the operations of its effects, the functions of each type, and then the types, effects, traits, and values. Each function has the name before it that code writes: its module, as in `json.encode` and `files.read_text`, or its type, as in `Array.sort` and `Date.parse` (`[EXP-39]`). An operation has its effect, as in `Files.remove` (`[EXP-40]`).
  - A line such as `/// handlers: View` in the comment of a declaration says that only a handler of these effects needs it (`[EFF-11]`). A page only names it, in its last line. If the line of an effect has its own name, as in `/// handlers: Tcp` above `effect Tcp`, all of its operations are for its handler, and they are not on the page of the module; neither are the operations of any effect that take or give something that only a handler needs. All of them are found by their names. The line is no part of the text, as `/// also:` is none (`[MOD-32]`), and no other sentence of a comment has this meaning.
  - A name is a module, such as `std/net/http`, a folder with modules, such as `std/net`, which lists them, or something in a module, such as `list.reverse`, `std/core/list.reverse`, `reverse`, `Option`, or `Files.read`. If nothing is called so, the name of a variant, such as `NoSpace` or `FileError.NoSpace`, shows its type, and then another name counts as well (`[MOD-32]`), such as `Array.drop` for `Array.skip`. If there is one thing with this name, all of its documentation is shown, and if there are several, a list of them.
  - If there is nothing, it can be what somebody wants to do, in any number of words, such as `asterion doc read a file` or `asterion doc send mail`. `stdlib/tasks.txt` lists such words with the names that do it, or with a sentence that says that the library has nothing for it and what to do then. The words count without their ends and without those that say nothing, such as `a`. What has all of the words in another package than the library comes first.
  - Otherwise the words are searched for in all names and comments. What has all of them is listed, with the best ones first, and if there is none, what has most of them and one in its name. The answer says which of the two it is. The exit code is 1 if there is nothing.
  - The ID of a rule, such as `EFF-06`, shows the rule of this specification that a message names (`[ARC-22]`), after a wrong and a right program if `docs/9-mistakes.md` has them.
  - `--html` writes all of it into `dist/doc` instead, as a website that needs no server and loads nothing from elsewhere: a page for each module, links from the types in the code to where they are declared, and a search.
- **[CMD-07]** **Completing commands:** `asterion completions <shell>` prints the commands for `bash`, `zsh`, or `fish` that complete the commands and options of `asterion`, and of its short name `ast`, with the Tab key.
- **[CMD-09]** **A name that does not exist:** For a command or an option that `asterion` does not have, the message says which one is close, if one is, as for a name in code. For some commands that people know from other languages, such as `add`, `init`, and `lint`, it says what does their work here. Nothing runs, and the exit code is 2.
  ```text
  $ asterion test --onli cart
  error: `asterion test` has no option `--onli`: did you mean `--only`?
  `asterion test --help` shows what there is
  ```
