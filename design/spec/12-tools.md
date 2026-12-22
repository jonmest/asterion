# 12 — Tools

Commands for everyday work. Those that make, build, and publish packages are in `11-packages.md`, tests are in `02-modules.md`, and formatting is in `08-compiler.md`.

- **[CMD-01]** **Checking:** `asterion check [<path>]` shows the errors and warnings of a program and of its tests, and builds nothing. `<path>` is the directory of a package, a workspace, whose packages are all checked, or a file. A file in `src/` or `tests/` of a package is checked as a part of it, and only the problems of this file are shown.
  - The messages go to the standard error, each one once, and after them a line that counts them, such as `1 error and 2 warnings in 12 files`. The exit code is 1 if there is an error, and with `--deny-warnings` also if there is a warning.
  - `--json` writes each problem to the standard output instead, as one line with a JSON object. Its `severity` is `error` or `warning`, `rule` is the ID of the rule or `null`, `message` is the text, and `location` has the `path`, the `line` and the `column`, which both count from 1, and the `start` and `end` in bytes. `labels`, `notes`, and `hints` are the other parts of the message.
