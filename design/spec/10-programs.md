# 10 — Programs & System Effects

## 1. The `main` Function
- **[PRG-01]** A program starts at the function `main` in the module `main` (`src/main.ast`). A package without that module is a library.
  ```ml
  import std/console.{Console}

  fn main() -> Unit / {Console} {
    Console.print("Hello!")
  }
  ```
- **[PRG-02]** `main` SHALL have no parameters and no type parameters, and SHALL return `Unit` or `ExitCode`. Command-line arguments are read with `Env.args()`.
- **[PRG-03]** The effect row of `main` MAY contain only system effects (`[PRG-06]`) and `Fail[X]`, where `X` implements `Display`. Every other effect SHALL be handled inside the program. The row of `main` therefore lists everything the program can do to the outside world.
- **[PRG-10]** Library code SHALL NOT assume which handlers `main` installs. Its signatures name the effects it needs, and nothing else is available to it.

## 2. Startup & Exit
- **[PRG-04]** Top-level `let` values SHALL be pure. They are evaluated before `main`, each one after the values it uses, regardless of their order in the file. Values that depend on themselves, directly or through other values and functions, are a compile-time error, even if such a function is not called.
- **[PRG-05]** The program ends when `main` ends:
  - If `main` returns `Unit`, the exit code is 0. If it returns an `ExitCode`, that code is used.
  - If a `Fail` reaches the end of `main`, the error is written to standard error and the exit code is 1.
  - If the program panics, the message is written to standard error and the exit code is 101.
  - If the operating system asks the program to stop (Ctrl-C or `SIGTERM`), `main` is cancelled and pending `defer` expressions run per `[EXP-33]`. A second request ends the program immediately.
  - In a browser, there is no exit code, and errors are written to the browser console.
  - There is no function that exits the program directly, because it would skip pending `defer` expressions.

## 3. System Effects
- **[PRG-06]** System effects are the standard effects whose real implementation comes from the runtime. Using one on a target that does not provide it is a compile-time error.

  | Effect | Purpose | Native | Browser | Server-side JS |
  |---|---|---|---|---|
  | `Async` | Tasks, channels, and timers | yes | yes | yes |
  | `Console` | Standard input and output | yes | output only | yes |
  | `Clock` | Current time | yes | yes | yes |
  | `Random` | Secure random numbers | yes | yes | yes |
  | `Env` | Arguments and environment variables | yes | no | yes |
  | `Files` | File system | yes | no | yes |
  | `Process` | Starting other programs | yes | no | yes |
  | `Net` | Network connections | yes | HTTP and WebSocket only | yes |
  | `IO` | Calls to foreign code | yes | yes | yes |

  They are imported from the standard library, e.g. `import std/net.{Net}`, `import std/async.{Async}`, and `import std/foreign.{IO}`.
- **[PRG-07]** System effects other than `IO` are ordinary effects: any part of a program, such as a test, MAY handle them itself instead of using the real implementation. The program's own handler takes priority per `[EFF-30]`.
- **[PRG-08]** `IO` has no operations, so it cannot be handled. It marks code that reaches the outside world through `extern`, and it stays visible in every caller's row up to `main`.

## 4. Connecting Application Effects
- **[PRG-09]** An application effect such as `Db` or `Orders` is connected to the real world by a **handler function**: a function that takes a body using the effect and handles it, using system effects to do so. `main` combines handler functions.
  ```ml
  // in an adapter module
  pub fn with_postgres[T, E](url: String, body: local once fn() -> T / {Db | E})
    -> T / {Net, Async, Fail[DbError] | E} {
    let pool = Pool.open(url)     // can fail: no database, no program
    defer pool.close()
    handle body() {
      Db.query(query) => resume(Result.catch(|| pool.run(query)))
    }
  }

  // in main.ast
  fn main() -> Unit / {Env, Net, Async, Fail[StartupError], Fail[DbError]} {
    let config = load_config()
    postgres.with_postgres(config.db_url, || {
      server.run(config.port, orders.handle_request)
    })
  }
  ```
  A failing query is reported where it was made (`[EFF-44]`), so it does not end the program. A test calls the same code with a different handler function, for example one that keeps its data in memory.
