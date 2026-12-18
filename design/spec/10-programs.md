# 10 — Programs & System Effects

## 1. The `main` Function
- **[PRG-01]** A program starts at the function `main` in the module `main` (`src/main.ast`). A package without that module is a library.
  ```ml
  import std/console.{Console}

  fn main() -> Unit does Console {
    Console.print_line("Hello!")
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
  - If the operating system asks the program to stop (Ctrl-C or `SIGTERM`), `main` is stopped and pending `defer` expressions run per `[EXP-33]`. A second request ends the program immediately.
  - There is no function that exits the program directly, because it would skip pending `defer` expressions.

## 3. System Effects
- **[PRG-06]** System effects are the standard effects whose real implementation comes from the runtime:

  | Effect | Purpose |
  |---|---|
  | `Console` | Standard input and output |
  | `Clock` | Current time |
  | `Random` | Secure random numbers |
  | `Env` | Arguments and environment variables |
  | `Files` | File system |
  | `Net` | Network connections |
  | `IO` | Calls to foreign code |

  They are imported from the standard library, e.g. `import std/net.{Net}`.
- **[PRG-07]** System effects other than `IO` are ordinary effects: any part of a program, such as a test, MAY handle them itself instead of using the real implementation. The program's own handler takes priority per `[EFF-30]`.
- **[PRG-08]** `IO` has no operations, so it cannot be handled. It marks code that reaches the outside world through `extern`, and it stays visible in every caller's row up to `main`.

## 4. Connecting Application Effects
- **[PRG-09]** An application effect such as `Db` or `Orders` is connected to the real world by a **handler function**: a function that takes a body using the effect and handles it, using system effects to do so. `main` combines handler functions.
  ```ml
  // in an adapter module
  pub fn with_postgres[T, E](url: String, body: fn() -> T does (Db, E))
    -> T does Net, Fail[DbError], E {
    let pool = Pool.open(url)     // can fail: no database, no program
    defer pool.close()
    handle body() {
      Db.query(query) => resume(try pool.run(query))
    }
  }

  // in main.ast
  fn main() -> Unit does Env, Net, Fail[StartupError], Fail[DbError] {
    let config = load_config()
    postgres.with_postgres(config.db_url, || {
      server.run(config.port, orders.handle_request)
    })
  }
  ```
  A failing query is reported where it was made (`[EFF-44]`), so it does not end the program. A test calls the same code with a different handler function, for example one that keeps its data in memory.

## 5. What the System Effects Can Do
Each effect is in the module of the standard library with its name, such as `std/files`. The functions that are listed after an effect are ordinary functions of that module, which use the effect.

- **[PRG-11]** **`Console`:**
  ```ml
  pub effect Console {
    fn print(text: String) -> Unit
    fn print_line(text: String) -> Unit
    fn read_line() -> Option[String]
    fn read_all() -> String
  }
  ```
  - `print` writes the text to the standard output. `print_line` writes a line end after it. Where output can only be written in whole lines, as in a browser, the text of `print` is written with the next line end, or when the program ends.
  - `read_line` returns the next line of the standard input without its line end, which is `\n` or `\r\n`. At the end of the input, it returns `None`. `read_all` returns the rest of the input.
  - Input that is not UTF-8 is read with U+FFFD in the place of each wrong part. Where there is no input, as in a browser, the input is empty.
- **[PRG-12]** **`Env`:**
  ```ml
  pub effect Env {
    fn args() -> Array[String]
    fn var(name: String) -> String does Fail[EnvError]
  }

  pub type EnvError = | Missing(String)
  ```
  - `args` returns the arguments of the program, without the name of the program itself.
  - `var` returns the value of an environment variable. If there is none with this name, it fails with `Missing(name)`. `EnvError` implements `Display`.
- **[PRG-14]** **`Clock`:**
  ```ml
  pub effect Clock {
    fn now() -> Time
  }

  pub opaque type Time = i64
  ```
  A `Time` is a moment: the milliseconds since the start of 1970 in UTC, which the function `unix_millis(time)` returns as an `i64`. `from_unix_millis(millis)` makes a `Time`, so that a test can handle `Clock`. `Time` implements `Eq`, `Ord`, and `Debug`. The clock of the system can be set, so a later call of `now` can return an earlier time.
- **[PRG-15]** **`Random`:**
  ```ml
  pub effect Random {
    fn bytes(count: usize) -> Array[u8]
  }
  ```

  | Function | Type |
  |---|---|
  | `between` | `fn(i32, i32) -> i32 does Random` |
  | `float` | `fn() -> f64 does Random` |
  | `pick[T]` | `fn(Array[T]) -> Option[T] does Random` |
  | `text` | `fn(usize, String) -> String does Random` |

  - `bytes` returns bytes from the secure source of the system. Each byte has every value with the same chance.
  - `between(low, high)` returns a number from `low` to `high`, both included, each with the same chance. It panics if `low` is larger than `high`.
  - `float` returns a number that is at least 0 and less than 1.
  - `pick(items)` returns one of the elements, or `None` for an empty array.
  - `text(length, characters)` returns `length` characters, each one picked from `characters`. It panics if `characters` is empty.
