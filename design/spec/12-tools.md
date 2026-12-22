# 12 — Tools

Commands for everyday work. Those that make, build, and publish packages are in `11-packages.md`, tests are in `02-modules.md`, and formatting is in `08-compiler.md`.

- **[CMD-01]** **Checking:** `asterion check [<path>]` shows the errors and warnings of a program and of its tests, and builds nothing. `<path>` is the directory of a package, a workspace, whose packages are all checked, or a file. A file in `src/` or `tests/` of a package is checked as a part of it, and only the problems of this file are shown.
  - The messages go to the standard error, each one once, and after them a line that counts them, such as `1 error and 2 warnings in 12 files`. The exit code is 1 if there is an error, and with `--deny-warnings` also if there is a warning.
  - `--json` writes each problem to the standard output instead, as one line with a JSON object. Its `severity` is `error` or `warning`, `rule` is the ID of the rule or `null`, `message` is the text, and `location` has the `path`, the `line` and the `column`, which both count from 1, and the `start` and `end` in bytes. `labels`, `notes`, and `hints` are the other parts of the message.
- **[CMD-02]** **Again after each change:** With `--watch`, `asterion check`, `asterion run`, and `asterion test` go on, and do the same again after each change of a file: of `asterion.toml` and of what is in `src/` and `tests/`, of the package and of the packages that it uses by path, or of each package of a workspace. The command starts once the files stay the same for a moment. It clears the terminal, if it writes to one, and first says which file changed.
  - What still runs is ended first, as `SIGTERM` does (`[PRG-05]`), so that its `defer` expressions run, and by force after 5 seconds. Ctrl-C ends the command and what runs in the same way. A program that is started so has no standard input: it reads its end.
  - A test runs again if it did not pass, or if its code or other code that it can reach is not the same as when it passed. A line says how many tests were left out. After a failure, all tests of that run go again, also those that passed. A file that a test reads while it runs is not looked at.
- **[CMD-04]** **Trying a few lines:** `asterion run -` runs what the standard input has: a file, or lines that no `main` is around. Lines are imports and other declarations, and then statements, which are the body of `main`. The effects of this `main` are the ones that its code has, and are not written.
  ```text
  $ asterion run - <<'END'
  import std/files
  print_line(files.read_text("name.txt").trim())
  END
  ```
  - Everything else is as in a file. Nothing is imported that the lines do not import, and the value of the last line is not printed, so lines that work here work in a program as well.
  - In the directory of a package, the lines take the place of its `main`, so they can import its modules and dependencies.
