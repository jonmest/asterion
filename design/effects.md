# Effects: What Works and What Is Missing

The rules are in `spec/04-effects.md` and `spec/10-programs.md`. This page lists every part and says how far it is. It changes together with the code.

| Status | Meaning |
|---|---|
| **done** | Works in JavaScript, and has tests |
| **partial** | Works, but something is missing |
| **planned** | Has a rule in `spec/`, but does not work yet |
| **deferred** | Comes later. The last column says what it waits for |
| **open** | Only an idea. There is no rule, and it needs a decision first |

## 1. Effects in the Language
| Part | Rules | Status | What is missing, or what it waits for |
|---|---|---|---|
| Declaring effects, also with type parameters | `EFF-01`, `EFF-02` | partial | Operations with their own type parameters |
| Calling operations | `EFF-03` | done | |
| Operations that can fail | `EFF-44` | done | |
| Effects in function types, pure functions | `EFF-04` to `EFF-07` | done | |
| "And whatever else": `{Log \| E}` | `EFF-08` to `EFF-10` | done | |
| Effects that cannot fail: `E: NoFail` | `EFF-45` | done | |
| A name for several effects: `effect App = {Db, Log}` | `EFF-37` | planned | |
| Types with effects as parameters: `Job[{Net}]` | `EFF-38` | planned | |
| `handle` and which handler is used | `EFF-11`, `EFF-16`, `EFF-30`, `EFF-39` | done | |
| `resume` | `EFF-12`, `EFF-14` | partial | `resume` inside of a `try` or another `handle` in a clause |
| Stopping code from a handler | `EFF-13` | done | |
| Saving `resume` for later | `EFF-27`, `EFF-28` | deferred | Tasks (`later/tasks.md`) |
| `Fail`, `try`, `?` | `EFF-17` to `EFF-19`, `EFF-40` | partial | `option.or_fail(error)` |
| `defer` | `EXP-32` to `EXP-36` | done | |

## 2. Programs
| Part | Rules | Status | What is missing, or what it waits for |
|---|---|---|---|
| `asterion run`, starting at `main` | `PRG-01` | done | |
| What `main` returns | `PRG-02` | partial | `ExitCode`, which no rule defines yet |
| Effects of `main` | `PRG-03` | partial | `Fail[X]` works only for whole numbers, `Bool`, `String`, and `Unit`. Other types wait for the trait `Display` |
| Exit codes after a failure or a panic | `PRG-05` | done | |
| Running `defer` after Ctrl-C | `PRG-05` | deferred | Tasks. Until then, the program ends at once, because Node cannot interrupt running code |
| Own handlers for system effects, as in tests | `PRG-07` | done | |

## 3. System Effects
The system handles these effects when a program runs. "Yes" means that the effect is meant to exist there.

| Effect | Purpose | Server-side JS | Browser | Machine code | Status | Waits for |
|---|---|---|---|---|---|---|
| `Console` | Standard input and output | yes | output only | yes | partial | A program that reads input |
| `Env` | Arguments and environment variables | yes | no | yes | deferred | A program that needs it |
| `Clock` | Current time | yes | yes | yes | deferred | A type for times, and a program that needs it |
| `Random` | Secure random numbers | yes | yes | yes | deferred | A program that needs it |
| `Files` | File system | yes | no | yes | deferred | Arrays, for content that is not text, and a program that needs it |
| `Net` | Network connections | yes | HTTP and WebSocket only | yes | deferred | `Async`, because an answer takes time (`decisions/0014-handlers-in-javascript.md`) |
| `Process` | Starting other programs | yes | no | yes | deferred | `Async` |
| `Async` | Tasks, channels, and timers | yes | yes | yes | deferred | `later/tasks.md` |
| `IO` | Calls to foreign code | yes | yes | yes | deferred | `later/foreign-code.md` |

`PRG-06` lists all of them except `Async` and `Process`, which are only in `later/`.

## 4. What Each System Effect Can Do
"Source" says where an operation comes from. Without one, it is only an idea.

| Effect | What it can do | Operation | Source | Status | Waits for |
|---|---|---|---|---|---|
| `Console` | Write a line | `print(text)` | `PRG-01` | done | |
| | Write a line to the standard error | | | open | |
| | Write without a new line | | | open | |
| | Read a line | | `PRG-06` | deferred | Another way to give Node the program, which now takes the place of the input |
| | Read the whole input | | `PRG-06` | deferred | The same |
| | Colors, size of the window, single keys | | | open | |
| `Env` | Arguments of the program | `args()` | `PRG-02` | deferred | A program that needs it |
| | Read a variable, or fail | `read(name)` | `examples/shop_backend` | deferred | The same |
| | Read a variable that may be missing | | | open | |
| | Current folder | | | open | |
| | Change variables | | | open | Probably never, because other tasks would see the change |
| `Clock` | Current time | | `PRG-06` | deferred | A type for times |
| | Measure how long something takes | | | open | The current time can jump, so this needs its own operation |
| | Time zone of the system | | | open | |
| `Random` | Random text | `text(length)` | `examples/shop_backend` | deferred | A program that needs it |
| | Random number in a range | | | open | |
| | Random bytes | | | open | Arrays |
| | The same numbers again, from a start value | | | open | An own handler can do this, so the system does not have to |
| `Files` | Read and write a whole text file | | `PRG-06` | deferred | A type for errors |
| | Read and write bytes | | `PRG-06` | deferred | Arrays |
| | List, create, rename, and delete files and folders | | `PRG-06` | deferred | A type for paths |
| | Size and date of a file | | | open | A type for times |
| | Large files in parts | | | open | Closing the file reliably |
| | Temporary files | | | open | |
| | Notice changes to files | | | open | `Async` |
| `Net` | Connect and listen (TCP) | | `PRG-06` | deferred | `Async`, arrays |
| | Encrypted connections (TLS) | | | open | The same |
| | Single messages (UDP) | | | open | The same |
| | Look up the address of a name | | | open | The same |
| | HTTP and WebSocket | | `later/backends.md` | deferred | The same. Server and client are a library on top of `Net` |
| `Process` | Start a program, and wait for its exit code | | `later/backends.md` | deferred | `Async` |
| | Its input and output | | | open | The same |
| | Stop it | | | open | The same |
| `Async` | Tasks that belong to a scope | `scope`, `spawn`, `start`, `wait` | `EFF-20` to `EFF-22` | deferred | `later/tasks.md` |
| | Wait, and time limits | `sleep`, `timeout` | `EFF-41` | deferred | The same |
| | Channels and replies | `channel`, `send`, `receive`, `close`, `reply` | `EFF-23`, `EFF-42` | deferred | The same |
| | Cancel long calculations | `check` | `EFF-36` | deferred | The same |
| `IO` | Mark calls to C and JavaScript | none (`PRG-08`) | `FFI-01` to `FFI-04` | deferred | `later/foreign-code.md` |

## 5. Other Effects of the Standard Library
These are ordinary effects. A handler function connects them to a system effect (`PRG-09`).

| Effect | Purpose | Source | Status | Waits for |
|---|---|---|---|---|
| `Fail` | Failures | `EFF-17` | done | |
| `Log` | Messages about what a program does | `examples/shop_backend` | deferred | Text with `${...}`, and a decision on levels and fields |

## 6. Open Questions
1. **One `Console`, or two effects for reading and writing?** A handler needs a clause for every operation (`EFF-39`). Each new operation therefore changes all tests that handle `Console`, and a browser has no input.
2. **Which operations that are "open" above are worth having?** An operation is added when a program needs it.
3. **Can a function be limited to a part of an effect,** such as only reading files? Today, it needs its own smaller effect, and a handler that uses `Files`.
4. **Does `Files` wait for `Async`?** Without it, a program can use files earlier, but a large file holds up everything else.
