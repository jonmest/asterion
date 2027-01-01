# 10 — Programs & System Effects

## 1. The `main` Function
- **[PRG-01]** A program starts at the function `main` in the module `main` (`src/main.ast`). A package without that module is a library. A single file that is no module of a package (`[PKG-32]`) is the module `main` for `asterion run` and `asterion build`, whatever its name.
  ```ml
  fn main() {
    print_line("Hello!")
  }
  ```
- **[PRG-78]** **What `main` can leave out:** `main` MAY leave out its result, which is then `Unit`, and its effects, which are then those that its code has. This is for `main` alone, because nothing calls it: every other function, and a `main` that is `pub`, says what it gives and does (`[TYP-16]`, `[EFF-05]`).
  ```ml
  fn main() { print_line("Hello!") }                         // the code says `Console`
  fn main() -> ExitCode { exit_code(3) }                     // the same with an exit code
  fn main() -> Unit does Console { print_line("Hello!") }    // any other effect is an error
  ```
  - Effects that are written are checked, as those of every function, so `main` can also state all that a program may ever do.
  - An effect of the system needs no import for this. An effect that only a handler of the program can handle, and a failure whose type does not implement `Display`, are errors as in `[PRG-03]`, at the place where the code has them.
  - `asterion audit` and `asterion build` list the effects of `main`, and an editor shows them after `main()`.
  - Nothing can call a `main` that leaves out its effects, or use it as a value: that is an error at the call.
- **[PRG-02]** `main` SHALL have no parameters and no type parameters, and SHALL return `Unit` or `ExitCode`. Command-line arguments are read with `Env.arguments()`.
- **[PRG-42]** `ExitCode` is an opaque type of the prelude around a whole number from 0 to 255. `exit_code(number)` makes one from such a number, and panics for another; `exit_number(exit_code)` gives its number. Values of `ExitCode` are equal when their numbers are equal, and `Debug` writes them as `exit_code(3)`.
- **[PRG-03]** The effect row of `main` MAY contain only system effects (`[PRG-06]`) and `Fail[X]`, where `X` implements `Display`. Every other effect SHALL be handled inside the program. The row of `main`, written or found out (`[PRG-78]`), therefore lists everything the program can do to the outside world.
- **[PRG-77]** **Code that is being worked on:** Two functions of the prelude are for the time before a program is finished:
  ```ml
  fn echo[T: Debug](value: T) -> T
  fn todo() -> Never
  ```
  - `echo(value)` writes one line to the standard error and gives the value back: the path of the file in its package, the line, the code of the value, and its `Debug` text, as in `src/cart.ast:12: price * count = 36`. In a browser it is a line of the console. It can stand around any part of an expression, and as a statement of its own, also at the end of a block without a value, where its value may be left alone (`[EXP-45]`).
  - `echo` works in every function and in every test, also in a pure one, and is no effect: a look at a value would otherwise change the type of every function up to `main`. How often and in which order pure code writes is not specified (`[EFF-06]`).
  - `todo()` stands for code that is still to be written, whatever its type is. It is a panic with the place of the call (`[MODE-26]`).
  - Every use gets a warning. That of `todo()` says which type the code in its place should have, if the code around it says one, which variables it can use, and which effects it can have. `asterion build` and `asterion publish` refuse a program or package that has one of them outside of its tests, so nothing that others get writes what its types do not say. `asterion run`, `asterion test`, and `asterion dev` allow all of them.
- **[PRG-10]** Library code SHALL NOT assume which handlers `main` installs. Its signatures name the effects it needs, and nothing else is available to it.

## 2. Startup & Exit
- **[PRG-04]** Top-level `let` values SHALL be pure. They are evaluated before `main`, each one after the values it uses, regardless of their order in the file. Values that depend on themselves, directly or through other values and functions, are a compile-time error, even if such a function is not called.
- **[PRG-05]** The program ends when `main` ends:
  - If `main` returns `Unit`, the exit code is 0. If it returns an `ExitCode`, that code is used.
  - If a `Fail` reaches the end of `main`, the error is written to standard error and the exit code is 1.
  - If the program panics, the message and the calls that led there (`[MODE-42]`) are written to standard error and the exit code is 101.
  - If the program is about to end while `main`, or a task of it, still waits, because nothing is left that could wake it, such as a foreign function whose promise is never settled (`[FFI-12]`), that is a panic, not a success: the message says what was waited for if the runtime knows, as in ``the program ended while `main` waited for the foreign function `never` ``, and the exit code is 101. A browser has no such moment, and the page just goes on waiting.
  - If the operating system asks the program to stop (Ctrl-C, `SIGTERM`, or a terminal that is closed), `main` is stopped and pending `defer` expressions run per `[EXP-33]`. The program then ends by the same signal. Before that, its web servers let the requests that run come to their end (`[PRG-18]`), its servers of gRPC the calls (`[PRG-237]`), and its members of groups of Kafka the messages that they work on (`[PRG-131]`). A second request ends the program immediately. This is for native programs: nobody asks a page to stop, and Ctrl-C ends `asterion run --target browser` at once.
    - `main` stops where it waits, with or without a scope around it, and otherwise at its next operation that waits, or that writes to the standard output or the standard error. Its tasks stop per `[EFF-36]`, and at the same operations.
    - Then the program waits for up to a second until servers of Postgres were told to stop what they do for it (`[PRG-127]`), and until the files of SQLite are closed (`[PRG-70]`), so nothing that it began goes on or is kept after it. The same holds for every other end but a second request.
    - Code that only calculates has no such place. If it goes on for 2 seconds after the request, the program ends at once, and pending `defer` expressions do not run. `defer` expressions that run already have no time limit.
  - There is no function that exits the program directly, because it would skip pending `defer` expressions.

## 3. System Effects
- **[PRG-06]** System effects are the standard effects whose real implementation comes from the runtime:

  | Effect | Purpose |
  |---|---|
  | `Console` | Standard input, standard output, and standard error (`[PRG-11]`) |
  | `Inspect` | Looking into the running program (`[PRG-55]`) |
  | `Clock` | The present time, a clock for measuring, and the time zone |
  | `Random` | Secure random values |
  | `Env` | Arguments and environment variables |
  | `Files` | Files and folders (`[PRG-13]`, `[PRG-53]`) |
  | `Processes` | Other programs (`[PRG-60]`) |
  | `Tcp` | Network connections (`[PRG-17]`) |
  | `Http` | Requests to web servers (`[PRG-16]`) |
  | `HttpServer` | A web server that listens (`[PRG-18]`) |
  | `HttpStream` | A request and its answer in parts (`[PRG-19]`) |
  | `Postgres` | Connections to a Postgres database |
  | `Sqlite` | Files of a SQLite database |
  | `KafkaClient` | Connections to servers of Kafka (`[PRG-31]`) |
  | `Grpc` | Servers and calls of gRPC (`[PRG-75]`) |
  | `Browser` | The window of a browser with a page in it (`[PRG-200]`) |
  | `Async` | Waiting |
  | `IO` | Calls to foreign code |

  They are imported from the standard library, e.g. `import std/net/tcp (Tcp)`, except `Console`, which is in the prelude (`[MOD-20]`). `[PKG-03]` says which targets have each of them.
- **[PRG-07]** System effects other than `IO` are ordinary effects: any part of a program, such as a test, MAY handle them itself instead of using the real implementation. The program's own handler takes priority per `[EFF-30]`.
- **[PRG-08]** `IO` has no operations, so it cannot be handled. It marks code that reaches the outside world through `extern`, and it stays visible in every caller's row up to `main`.

## 4. Connecting Application Effects
- **[PRG-09]** An application effect such as `Db` or `Orders` is connected to the real world by a **handler function**: a function that takes a body using the effect and handles it, using system effects to do so. `main` combines handler functions.
  ```ml
  // in an adapter module
  pub fn database[T, E](url: String, body: fn() -> T does (Db, E))
    -> T does Net, Fail[DbError], E {
    let pool = Pool.open(url)?    // can fail: no database, no program
    defer pool.close()
    handle body() {
      Db.query(query) => resume(pool.run(query))
    }
  }

  // in main.ast
  fn main() {
    let config = load_config()?
    postgres.database(config.db_url, fn() {
      server.run(config.port, orders.handle_request)?
    })?
  }
  ```
  A failing query is reported where it was made (`[EFF-44]`), so it does not end the program. A test calls the same code with a different handler function, for example one that keeps its data in memory.

## 5. What the System Effects Can Do
Each effect is in the module of the standard library with its name, such as `std/system/files`; `Console` is in the prelude (`[MOD-19]`). The functions that are listed after an effect are ordinary functions of that module, which use the effect.

- **[PRG-11]** **`Console`:** The standard output, the standard error, and the standard input. Every module knows `Console`, `print`, and `print_line` without an import.
  ```ml
  pub effect Console {
    fn write(text: String) -> Unit
    fn write_bytes(bytes: Array[u8]) -> Unit
    fn write_error(text: String) -> Unit
    fn read_line() -> Option[String]
    fn read_bytes(count: usize) -> Array[u8]
    fn read_secret() -> Option[String]
    fn terminal(part: ConsolePart) -> Option[Terminal]
  }

  pub type ConsolePart = Input | Output | Errors
  pub type Terminal = { columns: usize, has_colors: Bool }
  ```

  | Function | Type |
  |---|---|
  | `print[T: Display]`, `print_line[T: Display]`, `console.print_error[T: Display]` | `fn(local T) -> Unit does Console` |
  | `console.read_all` | `fn() -> String does Console` |
  | `console.input`, `console.output` | `fn() -> Stream[Array[u8], Console]`, `fn() -> Writer[Console]` |
  | `console.styled` | `fn(String, TextStyle, part: ConsolePart = Output) -> String does Console` |
  | `console.ask`, `console.ask_secret` | `fn(String) -> Option[String] does Console` |
  | `console.collected[T, E]` of `std/system/console` | For tests: `fn(input: String = "", columns: Option[usize] = None, fn() -> T does (Console, E)) -> (T, Written) does E` |

  - `print` writes the `Display` text of any value to the standard output, and `print_line` a line end after it: `print_line(12)` writes `12`. A handler of `Console` catches them, because they use `write`. A value whose type has only `Debug`, such as an array, is written with `print_line(items.debug())` (`[TYP-50]`). Where output can only be written in whole lines, as in a browser, text without a line end is written with the next one, or when the program ends.
  - **The standard error** is for what is about the work of a program and not its result, such as a log. `write_error` writes text there at once, and `console.print_error(value)` a line in one piece, so that lines of several tasks do not mix.
  - `read_line` returns the next line of the standard input without its line end, which is `\n` or `\r\n`. At the end of the input, it returns `None`. `read_bytes` returns the next bytes, at most `count` and at least one, and an empty array at the end. `read_all` returns the rest of the input as text, and `input` gives it as a stream, so that a program can stand in a pipe of any length.
  - Input that is read as text and is not UTF-8 has U+FFFD in the place of each wrong part. Where there is no input, as in a browser, the input is empty.
  - **A person at a terminal:** `terminal(part)` says how wide the terminal is that a part leads to, and whether it shows colors, or `None` if it leads to a file or another program, as in a browser. It has no colors if the variable `NO_COLOR` is set and not empty, or if `TERM` is `dumb`. `styled(text, Red)` gives the text with the signs for a color or for `Bold` and `Dim` if they are shown, and else only the text, so no file gets them. `ask(question)` writes the question to the standard error, so that the output has only the result, and reads a line. `ask_secret` does the same while the terminal does not show what is typed (`read_secret`); the terminal shows it again also if the program ends meanwhile. A program for the browser that runs in Node at a terminal cannot hide it, and panics.
  - **Only the task that reads or prints waits:** for input that does not come, and for a reader of the output or of the standard error that is slow or stopped. All other tasks go on, also if many wait. A task that stops waiting for a line takes nothing of what comes later.
  - **A write that fails** stops the program, because its output would be missing and nobody would know. `main` is stopped as by Ctrl-C (`[PRG-05]`), so pending `defer` expressions run. If nobody reads the output any more, as after `head` has its lines, the program says nothing and ends by the signal `SIGPIPE`, as other commands do. For any other reason, such as a full disk, it writes one line such as `error: cannot write to the standard output: no space left on device` to the standard error, and the exit code is 1. A write to the standard error that fails changes nothing. In a browser, a write never fails.
  - The real `Console` handler waits for input only when `main` names both `Async` and `Console`; otherwise it reads without waiting.
  - `collected` runs a function and gives its result and what it wrote: `pub type Written = { output: String, errors: String }`, with all line ends. The function reads `input` as its standard input. Nothing leads to a terminal, or with `columns` all of it to one of this width with colors.
- **[PRG-12]** **`Env`:**
  ```ml
  pub effect Env {
    fn arguments() -> Array[String]
    fn variable(name: String) -> String does Fail[EnvError]
    fn variables() -> Array[(String, String)]
  }

  pub type EnvError = | Missing(String)
  ```
  - `arguments` returns the arguments of the program, without the name of the program itself.
  - `variable` returns the value of an environment variable. If there is none with this name, it fails with `Missing(name)`. `EnvError` implements `Display`. `variables` returns the names and values of all of them, in the order of the names.
  - **Bytes that are not UTF-8** in an argument or a variable are written as in a path of `Files` (`[PRG-113]`). So the name of a file from there is that of the same file for `Files`, and for a program that gets it (`[PRG-60]`).
  - `env.in_memory(variables: [("PORT", "80")], arguments: ["-l"]) { .. }` runs a function with these variables and arguments and no others, for a test.
- **[PRG-52]** **Options of a command:** `std/system/args` reads the arguments of a program into a record of the program, and writes its help. `deriving (Arguments)` writes how for a record or a sum type that is not `opaque`:
  ```ml
import std/system/args (Arguments)

  import std/system/args (Program)
  import std/system/env (Env)

  /// Greets people.
  type Options = {
    /// Writes in capital letters.
    loud: Bool,
    /// How often to greet.
    times: u32,
    /// Who to greet.
    names: Array[String],
  } deriving (Arguments)

  fn main() -> ExitCode does Env, Console {
    let program = Program.new("greet").short(.loud, 'l').default(.times, 1).positional(.names)
    with options: Options = args.run(program)
    for name in options.names { greet(name, options) }
  }
  ```

  | Function | Type |
  |---|---|
  | `Program.new[T]` | `fn(String) -> Program[T]`, with the name that the help shows. The options `T` follow from what `run` or `parse` gives |
  | `version` | `fn[T](Program[T], String) -> Program[T]`: adds the options `--version` and `-V` |
  | `completions` | `fn[T](Program[T]) -> Program[T]`: adds the option `--completions` (`[PRG-166]`) |
  | `short` | `fn[T, V](Program[T], FieldOf[T, V], Char) -> Program[T]`: a letter for a field (`[EXP-67]`), as in `-l` |
  | `default` | `fn[T, V: Arguments](Program[T], FieldOf[T, V], V) -> Program[T]`: the value of a field if nothing is given |
  | `variable` | `fn[T, V](Program[T], FieldOf[T, V], String) -> Program[T]`: an environment variable for a field |
  | `positional` | `fn[T, V](Program[T], FieldOf[T, V]) -> Program[T]`: a field that is given without a name |
  | `command` | `fn[T, R: Arguments](Program[T], fn(Program[R]) -> Program[R]) -> Program[T]`: says the same about the options `R` of a command |
  | `args.run[T: Arguments, R: ToExitCode, E]` | `fn(Program[T], fn(T) -> R does E) -> ExitCode does (Env, Console, E)`, where `R` is `Unit` or `ExitCode` |
  | `args.parse[T: Arguments]` | `fn(Program[T], Array[String], variables: Array[(String, String)] = []) -> T does Fail[Stop]` |
  | `args.value[T: Display, X: Display]` | `fn(kept fn(String) -> T does Fail[X]) -> Reader[T]`, for `impl Arguments` of a type that is read from one text |

  - **Fields:** A field `dry_run` is the option `--dry-run`, and one with a name for the outside (`[TYP-67]`) the words of that: `kind as "type"` is `--type`. A `Bool` is `true` if the option is there. An `Option[T]` is `None` without it, an `Array[T]` has every value that is given, and any other type has to be given once. Text, a `Char`, numbers, `Decimal`, `Time`, `Duration`, `Date`, `TimeOfDay`, `LocalDateTime`, `Zone`, `Uuid`, a `Secret` of one of these, and a sum type whose variants hold nothing are read from one text: the variant `NeverAsk` from `never-ask`. A message about a `Secret` does not have its text. The fields of a record inside the record are options of the same command.
  - **Commands:** A sum type is a list of commands if a variant holds something, or if it is the type of the whole program. The variant `AddNote` is the command `add-note`, and what it holds is a record, its own named fields, or another list of commands. An option can be given after every command below the one that it belongs to. What a program says about the options of a command, it says in `command`, for the record that the variant holds: `.command(fn(add: Program[NewNote]) add.positional(.words))`. It holds for each command with this record. The fields that a variant has itself get no letter and no default this way, because no record has them.
  - **Writing them:** A value comes after a space or `=`, as in `--port 80` and `--port=80`, and after a letter also directly, as in `-p80`. Letters of options without a value can stand together, as in `-lw`. After `--`, nothing is an option. A value that begins with `-` and is not a number needs the `=`. A field with `positional` takes its values in the order of the fields: each one that has to be given gets one, and an `Array` gets what the others leave.
  - **Sources:** What the arguments say comes first, then the variable, then the default. A default is a value of the type of its field, and the help shows what a person would write for it: `never-ask` for `NeverAsk`, and the `Display` of a type that is read with `args.value`. A `Secret` has none, because the help would show it. A variable of a `Bool` is `true`, `false`, `1`, or `0`.
  - **Help:** `--help` gives the documentation comment of the type or variant, how to write the command, and for each argument, option, and command the first paragraph of its comment, with its default and its variable. `-h` gives only the first paragraph of the comment of the type. A program with commands takes `help` before one of them too, so `greet help add` is `greet add --help`. Lines have at most 100 characters.
  - **`parse`** needs no effect, so a test calls it with an array of texts. `Stop` is `Help(text)`, `Version(text)`, `Completions(text)`, or `Wrong(text)`, which has the one thing that is wrong, and the nearest name if a name is unknown. `run` reads `Env`, writes the first three to the standard output with the exit code 0, and `Wrong` to the standard error with the exit code 2. Otherwise it runs the function, whose `ExitCode` it gives, or 0 for `Unit`.
  - **Mistakes in the description** are a bug of the program, so every call panics, whatever the arguments are: a letter for a field that holds options of its own, a `command` for a record that no command has, two fields or letters that are the same in one command, or a type that a command line cannot have, such as `Option[Array[T]]`.
- **[PRG-166]** **Completing a command with the Tab key:** With `Program.completions`, the option `--completions bash`, `zsh`, or `fish` prints what this shell reads when it starts: `greet --completions bash > ~/.local/share/bash-completion/completions/greet`.
  - The shell then asks the program itself, with the variable `ASTERION_COMPLETE` and the words so far as arguments, so what it offers never differs from what the program takes, also after an update. `args.run` answers and does not run its function. So nothing that takes long or changes something SHOULD stand before `args.run`.
  - It offers the commands, the options that were not given yet, each with what is said about it where the shell shows that, and the values of an option that has only some. For every other value it offers the names of files.
- **[PRG-13]** **`Files`:** The one effect for files and folders is in `std/system/files`. Its operations are called with its name, as `Files.remove(path)`, and the functions that `std/system/files` has beside them with that of the module, as `files.read_text(path)` (`[EXP-40]`). What one does with an open file stands behind its dot, as `file.read(4096)`. `std/system/paths` changes paths as text (`[PRG-113]`).
  ```ml
  pub effect Files {
    // An open file. A program uses the functions of `File`.
    fn open_file(path: String, mode: FileMode) -> OpenFile does Fail[FileError]
    fn replace_file(path: String, private: Bool) -> OpenFile does Fail[FileError]
    fn read_part(file: local OpenFile, count: usize) -> Array[u8] does Fail[FileError]
    fn next_line(file: local OpenFile) -> Option[String] does Fail[FileError]
    fn read_part_at(file: local OpenFile, position: u64, count: usize) -> Array[u8] does Fail[FileError]
    fn write_part(file: local OpenFile, bytes: Array[u8]) -> Unit does Fail[FileError]
    fn write_part_at(file: local OpenFile, position: u64, bytes: Array[u8]) -> Unit does Fail[FileError]
    fn go_to(file: local OpenFile, position: u64) -> Unit does Fail[FileError]
    fn place_in(file: local OpenFile) -> u64 does Fail[FileError]
    fn resize(file: local OpenFile, size: u64) -> Unit does Fail[FileError]
    fn sync_file(file: local OpenFile) -> Unit does Fail[FileError]
    fn lock_file(file: local OpenFile, kind: LockKind) -> Unit does Fail[FileError]
    fn lock_file_now(file: local OpenFile, kind: LockKind) -> Bool does Fail[FileError]
    fn unlock_file(file: local OpenFile) -> Unit does Fail[FileError]
    fn file_info(file: local OpenFile) -> FileInfo does Fail[FileError]
    fn keep_file(file: local OpenFile, is_lasting: Bool) -> Unit does Fail[FileError]
    fn close_file(file: OpenFile) -> Unit

    // Files, folders, and links by their paths.
    fn info(path: String) -> FileInfo does Fail[FileError]
    fn link_info(path: String) -> FileInfo does Fail[FileError]
    fn entries(path: String) -> Array[FileEntry] does Fail[FileError]
    fn create_folder(path: String) -> Unit does Fail[FileError]
    fn create_link(path: String, to: String) -> Unit does Fail[FileError]
    fn create_hard_link(path: String, to: String) -> Unit does Fail[FileError]
    fn read_link(path: String) -> String does Fail[FileError]
    fn real_path(path: String) -> String does Fail[FileError]
    fn move(from: String, to: String) -> Unit does Fail[FileError]
    fn copy_file(from: String, to: String, keep_dates: Bool) -> Unit does Fail[FileError]
    fn copy_tree(from: String, to: String, links: LinkRule, leave_out: Array[String]) -> Unit does Fail[FileError]
    fn remove(path: String) -> Unit does Fail[FileError]
    fn remove_all(path: String) -> Unit does Fail[FileError]
    fn set_permissions(path: String, permissions: u32) -> Unit does Fail[FileError]
    fn set_owner(path: String, user: u32, group: u32) -> Unit does Fail[FileError]
    fn change_dates(path: String, changed: Option[Time], read: Option[Time]) -> Unit does Fail[FileError]

    // Places, and what goes on for a while.
    fn create_temporary_folder() -> String does Fail[FileError]
    fn folder(place: UserFolder) -> String does Fail[FileError]
    fn space(path: String) -> DiskSpace does Fail[FileError]
    fn start_walk(folder: String, leave_out: Array[String], depth: Option[usize]) -> FileWalk does Fail[FileError]
    fn next_entry(walk: local FileWalk) -> Option[Result[FileEntry, FileError]]
    fn start_watch(path: String, leave_out: Array[String]) -> FileWatch does Fail[FileError]
    fn next_changes(watch: local FileWatch) -> Option[Array[FileChange]] does Fail[FileError]
  }

  pub opaque type File = OpenFile
  pub type FileMode = Read | Write | Append | CreateNew | ReadWrite | Private(FileMode)
  pub type FileError = { path: String, tried: String, problem: FileProblem }
  pub type FileProblem = NotFound | NoFolder | NotAllowed | WrongMode | IsFolder | NotFolder | Exists | NotEmpty | NotText | NoSpace | Other(String)
  ```

  The functions below also have the effects `Files` and `Fail[FileError]`, and those of `body`. `lines` and `parts` have them in the type of their `Stream` (`[PRG-120]`):

  | Function | Type |
  |---|---|
  | `read_text`, `read_bytes` | `fn(String) -> String`, `fn(String) -> Array[u8]` |
  | `lines` | `fn(String) -> Stream[String, (Files, Fail[FileError])]` |
  | `parts` | `fn(String, size: usize = 65536) -> Stream[Array[u8], (Files, Fail[FileError])]` |
  | `write_text`, `write_bytes` | `fn(String, String, private: Bool = false) -> Unit`, and the same with `Array[u8]` |
  | `append_text` | `fn(String, String, private: Bool = false) -> Unit` |
  | `files.write[T, E]` | `fn(String, private: Bool = false, fn(File) -> T does (Files, E)) -> T` |
  | `copy` | `fn(String, String, keep_dates: Bool = false) -> Unit` |
  | `exists`, `is_same` | `fn(String) -> Bool`, `fn(String, String) -> Bool` |

  Those of an open file, which is the first parameter, are called by the dot:

  | Function of `File` | Type of the rest |
  |---|---|
  | `read`, `read_line` | `fn(usize) -> Array[u8]`, `fn() -> Option[String]` |
  | `write`, `write_text` | `fn(Array[u8]) -> Unit`, `fn(String) -> Unit` |
  | `read_at`, `write_at` | `fn(u64, usize) -> Array[u8]`, `fn(u64, Array[u8]) -> Unit` |
  | `writer` | `fn() -> Writer[(Files, Fail[FileError])]` (`[PRG-123]`) |
  | `seek`, `position`, `set_size` | `fn(u64) -> Unit`, `fn() -> u64`, `fn(u64) -> Unit` |
  | `info`, `sync` | `fn() -> FileInfo`, `fn() -> Unit` |
  | `lock`, `lock_now`, `unlock` | `fn(LockKind) -> Unit`, `fn(LockKind) -> Bool`, `fn() -> Unit` |
  | `close` | `fn() -> Unit`, which cannot fail |

  - **Paths** are text. `/` separates folders on every system. A path that does not start at the root starts at the folder that the program was started in. Links are followed, except where a rule says something else.
  - **`open`** takes one of these modes:

    | Mode | If the file is there | If it is not |
    |---|---|---|
    | `Read` | Reads it | Fails with `NotFound` |
    | `Write` | Empties it, and writes | Creates it |
    | `Append` | Writes at its end | Creates it |
    | `CreateNew` | Fails with `Exists` | Creates it |
    | `ReadWrite` | Reads and writes it, and leaves what is in it | Creates it |

    A file that was opened with `Read` cannot be changed, and one that was opened with another mode than `Read` and `ReadWrite` cannot be read: both fail with `WrongMode`. Opening a folder fails with `IsFolder`. A named pipe and a socket are not opened: that fails at once instead of waiting for another program. What is below `/dev` and `/proc` is, such as `/dev/stdin`.
  - **Who may use a new file:** It has the permissions `0o666` without the umask of the process, as the files of every other program. With the umask `0o022`, which is usual, everybody can read it. With the mode `Private(mode)`, and with `private: true` of `write`, `write_text`, `write_bytes`, and `append_text`, only its user can read and write it (`0o600`), from the moment it exists. That is for keys, tokens, and all else that others must not read:
    ```ml
    files.write_text("service.key", key.to_text(), private: true)?
    let log = files.open("sign-ins.log", Private(Append))?
    ```
    A file that is there already becomes private too. `files.write` puts a private file in its place. Everything else goes on with the same file, and takes the permissions from others before it changes anything in it. If the program may not do that, `open` fails, and the file is as before. Whoever had this file open before can still read what is written to it, so a secret SHOULD be written with `write_text`. What is neither a file nor a folder keeps its permissions. `Private(Read)` is the same as `Read`.
  - **`read`** returns the next bytes, at most `count`, and at least one unless the file has ended. At the end, it returns an empty array. **`read_line`** returns the next line without its line end, and `None` at the end. It fails with `NotText` if the line is not UTF-8. Both go on where the last one stopped.
  - **`write`** writes all bytes. The system has them when it returns, so that others see them, except in `files.write`: nobody sees that file before it is kept, so up to 64 KiB of small pieces are written together. **`seek`** sets the place of the next `read` or `write`, counted in bytes from the start of the file, and **`position`** gives it. With `Append`, it is the end.
  - **`read_at`** and **`write_at`** read and write from a position on, and leave the place of the next `read` and `write`. `write_at` fails with `WrongMode` for `Append`. **`set_size`** cuts the file, or makes it longer with zeros.
  - **`sync`** waits until the content of the file is on the disk, and the name of a file that was created: what was written before it is there after a power failure.
  - **`close`** ends the use of the file. Using a file after `close`, or closing it twice, is a panic. A file that is open when `main` ends is closed (`[PRG-05]`). A file is closed as well when the last reference to it goes, so a program that forgets to close files does not run out of them; a file that was closed before stays closed, and nothing else happens. So most programs need no `close`; one that wants to be sure when it happens writes it after `defer`:
    ```ml
    let file = files.open("orders.csv", Read)?
    defer file.close()
    while let Some(line) = file.read_line()? { add(line) }
    ```
  - **Large files:** `lines` and `parts` give the content of a file as a `Stream` (`[PRG-120]`): its lines without their ends, or its bytes in parts of at most `size` bytes. Only a part of the file is in memory. A `for` loop opens the file with the first value and closes it, also after `break` (`[EXP-60]`, `[EXP-61]`). A `size` of 0 is a panic:
    ```ml
    for line in files.lines("server.log")? {
      if line.contains("ERROR") { print_line(line) }
    }
    ```
  - **Replacing a file:** The operation `replace_file` opens a new file, and `keep_file` puts it at its path, in one step: whoever opens the path gets the whole old file or the whole new one, also after a crash of the program. With `is_lasting`, as `files.write` has it, the content is on the disk before that, so after a crash of the whole machine as well it is one of the two, though it can be the old one if the crash comes at once. Until then, and if the file is closed without it, the path is as before, and nothing is left of the new file. After that, or for a file of `open_file`, it fails with `WrongMode`. If there was a file at the path, the new one gets its permissions, unless it is private, and its owner and group as far as the program may give them. Until it is kept, only its user can read the new file, whatever it becomes. If the system does not say in `/proc/self/status` what the umask is, the new file stays private. A link stays, and the file that it leads to is replaced. What is neither a file nor a folder, such as `/dev/null`, is written directly. Until it is kept, the new file has a name of its own in the same folder, which starts with `.asterion-`. Only a crash of the program can leave it there.
  - **`files.write(path) { .. }`** does both around a function that writes the file: it is kept when the function ends. If the function or the writing fails, the old file stays as it was. `files.write_text(path, text)` and `files.write_bytes(path, bytes)` do this with one text, written as UTF-8, or with bytes. Several tasks MAY write to the same path at the same time: the last one that is done stays.
    ```ml
    with file = files.write("report.csv")?
    for row in rows { file.write_text("${row.name},${row.count}\n")? }
    ```
  - **`copy`** copies a file and replaces the one at the second path in one step as `write` does, so copying a file to itself changes nothing. If a file was there, its permissions stay, and otherwise the copy has those of the file at `from`, without the umask. So no copy shows a secret to others, and that of a program can be run. With `keep_dates: true`, it also has its dates.
  - **`move`** gives a file or folder a new path, and replaces a file, or an empty folder by a folder, that has this path. On the same disk that is one step, before which the content of a file is on the disk. On another disk, it copies the file, or the folder with everything in it, with the permissions and the dates, puts the copy at the new path in one step, and then removes the old one. If that fails, the old one is still whole. A link is moved itself, and not what it leads to.
  - **`create_folder`** also creates the folders above it that are missing, and does nothing if the folder exists. **`remove`** deletes a file, a link, or a folder that is empty, and fails with `NotEmpty` for another folder.
  - **`exists`** says whether there is something at a path. It is `false` for a link that leads to nothing, and it fails if the answer cannot be known, as in a folder that the program may not open.
  - **Errors:** `path` is the path that is the reason, as the program wrote it, and `tried` says in words what was done with it. The `Display` text of a `FileError` has all of it: ``cannot open `none/a.txt`: the folder for it does not exist``, ``cannot move `a.txt` to `b`: it is a folder``. `NoFolder` is for something new whose folder is missing. `NotAllowed` is an answer of the system: the program has no permission. `WrongMode` is a mistake of the program. `Other` says in words what is wrong.
  - **Numbers of files** are from 1 to the largest `i32`. After that they start again at 1, without those in use. A number is in use until the last reference to its file goes, so a file that was closed never stands for another one. Walks and watches have such numbers too.
  - **For tests:**

    | Function | Type |
    |---|---|
    | `in_memory[T, E]` | `fn(contents: Array[(String, String)] = [], failing: Array[(String, FileProblem)] = [], body: fn() -> T does (Files, E)) -> T does E` |
    | `checked[T, E]` | `fn(fn(FileUse) -> Result[Unit, FileProblem] does E, fn() -> T does (Files, E)) -> T does (Files, E)` |
    | `only_reading[T, E]` | `fn(fn() -> T does (Files, E)) -> T does (Files, E)` |

    `in_memory(contents)` handles `Files` without a disk. It starts with the files of `contents`, each a path and a text, and with their folders, or with none if `contents` is left out. They behave as those on a disk do, with the same failures, except that permissions are kept but forbid nothing, that a file is open until `close`, and that nothing waits: `lock` fails if another open file has the lock, and a watch ends when nothing changed since the last look. The umask is `0o022`, the program is in `/work`, and the home folder is `/home/user`. There is no clock, so the dates start in 1970, and each change is one second later than the one before. What is done with a path of `failing`, or with something below it, fails with the problem beside it, whether the path is written from the root or from the folder of the program.
  - `checked(check)` asks `check` before each use of a file or folder, a `FileUse` `{ path, writes }`: with `Err(problem)`, the operation fails with this problem, and otherwise it goes on to the files outside, in memory or on the disk. A task that waits in both, as for a lock or for the next change of a watch, SHALL NOT keep another one from its files; only `check` itself runs for one use after the other. `only_reading` refuses every change with `NotAllowed`, which is how a program shows, and makes sure, that it only reads:
    ```ml
    test "the old notes stay when the disk is full" {
      with files.in_memory(contents: [("notes/a.txt", "old")], failing: [("notes/b.txt", NoSpace)])
      assert(add_note("notes/b.txt", "new").is_err())
      assert(files.read_text("notes/a.txt") == Ok("old"))
    }
    ```
- The real `Files` handler waits for every operation only when `main` names both `Async` and `Files`; otherwise it blocks. A task that waits for a lock or for a change can be cancelled. So can one that reads. A task that is cancelled while it changes something, as with `write_text`, `move`, or `remove`, stops after that (`[EFF-36]`): otherwise the change could come after one that the program makes later, and an old text would take the place of a new one. What is not at its place yet stays away, and a copy of a folder ends between two of its files.
- **[PRG-110]** **What is known, and links:**
  ```ml
  pub type FileInfo = {
    kind: FileKind, size: u64,
    changed: Time, read: Time, created: Option[Time],
    permissions: u32, user: u32, group: u32,
    links: u64, id: String,
  }
  pub type FileKind = PlainFile | Folder | Link | Pipe | Socket | Device
  ```
  - **`info`** describes what is at a path, **`link_info`** a link itself, and **`info`** by the dot of an open file that file, whatever is at its path now. `size` is 0 for everything but a file, and `links` is 1 for a folder. `created` is `None` if the disk does not know it. `is_same(a, b)` says whether two paths have the same `id`, which is so for the same file or folder.
  - **`permissions`** are the last nine bits as Unix has them: `0o600` for a file that only its user reads and writes, `0o644` for one that everybody reads, `0o755` for a program or an open folder. `set_permissions` refuses more bits. **`set_dates(path, changed: None, read: None)`** changes when something was changed and read, and keeps a date for `None`. **`set_owner`** takes the numbers of a user and a group, and refuses 4294967295, which means nobody.
  - **`create_link(path, to)`** makes a symbolic link at `path`. `to` is written into it as it is, whether something is there or not, and starts at the folder of the link if it does not start at the root. **`read_link`** gives it back. **`create_hard_link(path, to)`** gives the file at `to` a second path. Both fail with `Exists` if something is at `path`. **`real_path`** gives the path from the root, without links and `..`.
- **[PRG-53]** **Folders:** The functions also have the effects `Files` and `Fail[FileError]`, except those that give a `Stream` (`[PRG-120]`):
  ```ml
  pub type FileEntry = { path: String, kind: FileKind }
  pub type LinkRule = Kept | Followed | LeftOut
  pub type UserFolder = Current | Home | Settings | Data | Caches | Temporary
  pub type DiskSpace = { free: u64, whole: u64 }
  ```

  | Function of `std/system/files` | Type |
  |---|---|
  | `list` | `fn(String) -> Array[String]` |
  | `walk` | `fn(String, leave_out: Array[String] = [], depth: Option[usize] = None) -> Stream[FileEntry, (Files, Fail[FileError])]` |
  | `walk_results` | The same with `Stream[Result[FileEntry, FileError], Files]` |
  | `find` | `fn(String, leave_out: Array[String] = []) -> Array[String]` |
  | `copy_folder` | `fn(String, String, links: LinkRule = Kept, leave_out: Array[String] = []) -> Unit` |
  | `folder_size` | `fn(String) -> u64` |
  | `absolute`, `inside` | `fn(String) -> String`, `fn(String, String) -> Option[String]` |
  | `temporary_folder[T, E]`, `temporary_file[T, E]` | `fn(fn(String) -> T does (Files, E)) -> T` |

  - **`entries`** gives what is directly in a folder, each with the path of the folder before its name, in the order of `Ord` for `String`, and `list` only the names. A link is a `Link`, whatever it leads to.
  - **`walk`** gives everything below a folder, a folder before what is in it, each one as soon as it is found. It never follows a link, also if somebody puts one in the place of a folder meanwhile, so it always ends and stays in the folder. It opens nothing but folders. It fails when it comes to a folder that cannot be read. **`walk_results`** goes on then: it gives the entry of the folder, then its error, and then what comes after it. If the folder of the walk itself cannot be read, its error is all there is. A folder that is removed meanwhile is empty.
    ```ml
    for entry in files.walk(".", leave_out: [".git", "*.tmp"])? { print_line(entry.path) }
    ```
  - **`leave_out`** has patterns for single names (`[PRG-113]`). What fits one is left out with everything in it. `depth: Some(1)` gives only what is directly in the folder.
  - **`find(pattern)`** gives the paths of the files that fit a pattern (`[PRG-113]`), in the order of `walk`, and none if there are none. A link counts if it leads to a file. It reads only folders in which such a file can be.
  - **`copy_folder(from, to)`** copies a folder with everything in it, with permissions, dates, and as far as allowed the owner. If `to` is there already, it gets what is missing, and its files are replaced one by one, each in one step. Links are copied as they are, or with `Followed` what they lead to, or left out. A folder is never written through a link that is in its place. Pipes, sockets, and devices are left out, because they have no content. It fails if `to` is in `from`, and at the first problem; what was copied until then stays.
  - **`remove_all`** removes a file, or a folder with everything in it. It removes a link and not what it leads to, also as `link/` and `link/.`, and if one is put in the place of a folder meanwhile, and does nothing if there is nothing at the path. It fails for `/`, which a path can become by mistake.
  - **`folder_size`** adds the sizes of all files below a folder, one with several paths once.
  - **`folder(which)`** gives a folder that every system has, which may not exist yet: the one that the program was started in, that of the user (`HOME`), those for settings, for what programs keep, and for what they can make again (`XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`, or `.config`, `.local/share`, `.cache` in the home folder), and the one for temporary files (`TMPDIR`, or `/tmp`). **`space`** gives the room on the disk that has a path, and what of it this user can still fill.
  - **`absolute(path)`** is the path from the root on, as text. **`inside(folder, path)`** is `path` in `folder` for a path that comes from outside, such as a name in an archive or a request. It is `None` if the path starts at the root, or leads out of the folder with `..` or through a link, as `paths.inside` is for the text alone (`[PRG-113]`). Somebody who can change the folder at the same time can still do so afterwards.
  - **`temporary_folder`** makes an empty folder that only the user can open, in the folder for temporary files. It passes the path to the function, and removes the folder with everything in it when the function ends, however it ends, also if a folder in it was closed with `set_permissions`. **`temporary_file`** does the same with an empty file.
- **[PRG-111]** **Locks on files:** Programs that change a file together agree with a lock on it. `Shared` is for those that read, and any number of them can have it. `Alone` is for one that writes, and nobody else has a lock then. A lock only holds back programs that ask for one.
  - `file.lock(kind)` waits for it, and `file.lock_now(kind)` gives `false` instead. The lock ends with `unlock`, with `close`, and with the program, also if it is killed. An open file has one lock, and asking again changes its kind. If `lock_now` cannot change it, the file keeps the one that it has. While `lock` waits for the other kind, the file has none, because two files that share a lock would otherwise wait for each other for ever. Two open files of one program hold each other back as those of two programs do.
  - `locked(path) { body }` runs `body` with the lock `Alone` on the file at `path`, which it creates if needed and leaves there. `locked_now` gives `None` if somebody else has it:
    ```ml
    let done = files.locked_now("backup.lock") { back_up()? }?
    if done == None { print_line("another backup runs") }
    ```
- **[PRG-112]** **Watching:** `watch(path, leave_out: [])` gives a `Stream[Array[FileChange], (Files, Fail[FileError])]` of what changes in a folder and everything below it, or in a file. A `FileChange` is `{ path, kind }`, and its `kind` is `Created`, `Changed`, or `Removed`:
  ```ml
  for changes in files.watch("src", leave_out: ["*.tmp"])? {
    for change in changes { print_line(change.path) }
    build()
  }
  ```
  - It begins with the call of `watch` and not with the loop, so that no change in between is lost. If it cannot begin, that is the failure of the first value. Changes that come less than 50 ms after each other are one value, but no value waits for more than half a second. It has each path once, in their order, with what is different from the value before: what was created and removed in between is not in it.
  - New folders are watched too, and what is in them when they are found is `Created`. A new name is `Removed` for the old path and `Created` for the new one. A file that another one takes the place of is `Changed`. Links are not followed. Folders that the program may not read are not watched, and neither are the files of `write` that are not at their path yet (`.asterion-`).
  - The stream ends after the folder was removed, and the watch also when nothing in the program has the stream any more. A file is watched also when it is removed, until its folder is. If another folder takes the place of the one that is watched, or of that of the file, it goes on with that one. If the system lost changes because there were too many, everything is looked at again.
- **[PRG-113]** **Paths and patterns:** `std/system/paths` changes paths as text and looks at no disk. It works on every target.

  | Function of `std/system/paths` | Result |
  |---|---|
  | `join(folder, path)` | `path` below `folder`, also if it starts at the root: `/srv/etc` for `/srv` and `/etc` |
  | `parent(path)` | The path without its last name: `Some("a")` for `a/b`, `None` for `a` and `/` |
  | `name(path)` | The last name: `b.txt` for `a/b.txt`, and `""` for `/` |
  | `stem(path)` | The last name without its extension: `b` for `a/b.txt` |
  | `extension(path)` | What comes after the last `.` of the name: `Some("txt")`. `None` for `a` and `.profile` |
  | `with_name(path, name)`, `with_extension(path, extension)` | The path with another last name, or another extension: `a/b.md`. The extension `""` takes it away |
  | `parts(path)` | The names: `["/", "a", "b"]` for `/a/b` |
  | `is_absolute(path)` | Whether it starts at the root |
  | `normalize(path)` | The path without `.`, `//`, and a `/` at the end, and without `..` where a name comes before it. `.` if nothing is left |
  | `relative(path, folder)` | The way from `folder` to `path`: `../c` for `a/c` from `a/b`. `None` if only one starts at the root, or if `folder` goes up further than `path` |
  | `common(paths)` | The folder that all paths have in common: `/a` for `/a/b` and `/a/c/d`, or `None`. Each path `is_inside` it, and their order does not matter |
  | `is_inside(path, folder)` | Whether `path` is `folder` or in it |
  | `inside(folder, path)` | `Some` with `path` in `folder`, or `None` if it starts at the root or leads out with `..` |
  | `matches(path, pattern)` | Whether the path fits the pattern |
  | `shown(path)` | The path for people |

  - **Paths from outside:** `join` keeps a `..`, so a name that somebody else sends goes through `paths.inside`, or through `files.inside`, which also looks where links lead (`[PRG-53]`). Neither gives a path outside of the folder.
    ```ml
    let Some(file) = files.inside("uploads", request.param("name")?)? else { return http.text("not found", status: 404) }
    ```
  - `normalize`, `relative`, and what uses them only read the text, so they are wrong about a path with a link before `..`.
  - **Patterns:** `*` stands for any characters in one name, `?` for one of them, `[a-z]` and `[!a-z]` for one that is or is not in the set, `**` as a whole name for any number of folders, and `{md,txt}` for one of the texts. A name that starts with a dot fits only a part of a pattern that starts with one, so `**/*` leaves out `.git`. Small and capital letters differ. `[*]` stands for a star. What has no second half, such as `[a`, stands for itself, and a set has no group in it. The time is at most the product of the lengths of the path and the pattern, however many texts the groups stand for.
  - **Names that are not UTF-8**, which old disks can have, are paths like all others. Each byte that does not fit is written as the character `U+0000` and two digits: `r\u{0}e9`. No name can have this character, so a path has one text and the text leads back to it, also from a file or from JSON. A path with it that no name gives fails. `shown`, which the `Display` text of a `FileError` uses, writes `r\xe9`.
- **[PRG-54]** **Files inside the program:** `embed.text(path)` and `embed.bytes(path)` of `std/system/embed` are the content of a file at the time when the program is built, as a `String` or an `Array[u8]`, and `embed.folder(path)` all files of a folder and below it, as an array of their paths from there and their bytes. The program carries them and needs no file when it runs:
  ```ml
  import std/system/embed

  let schema: String = embed.text("schema.sql")
  ```
  - The path starts at the folder of the modules of the package, `src`, whichever module names it. It is a text literal without `${ }`, so that the code says which files the program has. Anything else, and naming the functions without calling them, is a compile-time error.
  - It is a compile-time error if there is no file at the path, if the path or a link leads out of the folder, or if a file for `text` is not UTF-8.
  - A changed file is a changed program: `asterion dev` builds again (`[CMD-08]`, `[PKG-22]`), and `build.json` has another `input` (`[PKG-19]`).
  - A top-level `let` reads the bytes once. In a function, every call of `embed.bytes` or `embed.folder` makes the array again. The files of a folder are in the order of their paths, without those whose name, or that of a folder, begins with a dot.
- **[PRG-60]** **Other programs:** `std/system/processes` has the system effect `Processes`, which runs other programs. Only the native target has it:
  ```ml
  import std/system/processes (Command, ProcessError, Processes)

  fn changes(folder: String) -> String does Processes, Fail[ProcessError] {
    processes.output(Command.new("git", ["status", "--short"], folder: Some(folder)))?
  }
  ```

  | Function | Type |
  |---|---|
  | `processes.run` | `fn(Command) -> Unit does (Processes, Fail[ProcessError])` |
  | `processes.output` | `fn(Command) -> String does (Processes, Fail[ProcessError])` |
  | `processes.finish` | `fn(Command) -> Finished does (Processes, Fail[ProcessError])` |
  | `processes.started[T, E]` | `fn(Command, fn(Process) -> T does (Processes, E)) -> T does (Processes, Fail[ProcessError], E)` |
  | `processes.answered[T, E]` | For tests: `fn(fn(Command) -> Result[Finished, ProcessProblem] does E, fn() -> T does (Processes, E)) -> T does E` |
  | `processes.prints` | `fn(String) -> Finished`: exit code 0 with a text as the output, for `answered` |

  - **No shell:** The arguments are a list, and the program gets each one as it is, with spaces, quotes, `*`, and `$`. A program without a `/` in its name is looked for in the folders of the variable `PATH` that it gets.
  - **A `Command`** is made by `Command.new(program, arguments)`, whose other parameters are:

    | Parameter | Meaning | If it is left out |
    |---|---|---|
    | `folder` | The folder that the program starts in, as `Some(path)` | That of this program |
    | `variables` | Names and values of environment variables that it gets besides those of this program. A name that is empty or has a `=` is a failure, because it would become another variable | None |
    | `only_these_variables` | It gets only `variables`, and none of this program | `false` |
    | `input` | What it reads: `Empty`, `Bytes(bytes)`, or `Terminal` (`[PRG-163]`) | `Empty` |
    | `output`, `errors` | `Kept` for this program to read, `Shown` where this program writes its own, such as a terminal, or `Dropped` | `Kept` |
    | `most_bytes` | How many bytes of each of the two are kept | 16 MiB (16,777,216) |
    | `within` | How long it may run, as `Some(duration)` | Without an end |

  - **`finish`** waits until the program has ended, and gives a `Finished`: how it ended and what it wrote. Every exit code is a result and no failure. With more output than `most_bytes`, or after `within`, it stops the program and fails. **`run`** and **`output`** do the same and fail with `Failed` unless the exit code is 0; `output` gives the output as text.
  - **Nothing stays behind:** `processes.started` stops its program however its function ends, and `finish`, `run`, and `output` when their task is cancelled. Stopping ends a program with everything that it started: it sends `SIGTERM`, sends `SIGKILL` to what is still there after 5 seconds, and returns when nothing is. When the last reference to a process goes, or this program ends, also by a failure, a panic, or Ctrl-C (`[PRG-05]`), it is stopped as well. When a program ends on its own, what it started and left running is stopped in the same way.
    - This reaches every process of the session that the program is started in, which is a new one. Only a process that made a session of its own, as servers do that go to the background, is not found.
    - If this program is ended by `SIGKILL`, or at once by a second Ctrl-C, there is no time for this: the program gets `SIGTERM` or `SIGKILL` from the system, and what it started may stay.
  - **What the program gets:** the two outputs and the input as above, and no other open file or connection of this program. As it has a session of its own, it has no terminal to ask at, even with `Shown`, unless its input is `Terminal` (`[PRG-163]`): a program that asks for a password fails instead of waiting.
  - **Failures:** `ProcessError` is `{ program, problem }` and implements `Display`. No message has the arguments or the variables, which may be secret. A `ProcessProblem` is:

    | Problem | Meaning |
    |---|---|
    | `NotFound` | There is no such program |
    | `NotAllowed` | This program may not run it |
    | `NoFolder(String)` | The folder to start in is not there |
    | `Failed { exit, errors }` | It ended with another exit code than 0, or by a signal, and wrote this to its error output, with `U+FFFD` for bytes that are no UTF-8 |
    | `TooMuchOutput(usize)`, `TimedOut(Duration)` | A limit of the command was reached |
    | `InputEnded` | Something was written after the program closed its input, or after `end_input` |
    | `NotText` | The output is not UTF-8 |
    | `Other(String)` | Another problem, with the message of the system |
  - **Tests:** `answered(answer, body)` runs no program. `answer` gets each command that `body` runs or starts, also each one of a pipe, and says how it ended, or why it does not run. `command.program()`, `command.arguments()`, and `command.folder()` say what is asked. A started program has written all of its output at once, and what is written to it goes nowhere. The limit `most_bytes` and the end of the input hold as for a real program, and what a program of a pipe writes for the next one is not kept.
- **[PRG-162]** **A program that runs:** `processes.started(command)` passes a `Process` to a function while the program runs:

  | Function of `Process` | Type of the rest |
  |---|---|
  | `output_stream`, `error_stream` | `fn() -> Stream[Array[u8], (Processes, Fail[ProcessError])]` |
  | `input` | `fn() -> Writer[(Processes, Fail[ProcessError])]` |
  | `end_input` | `fn() -> Unit does Processes` |
  | `signal` | `fn(ProcessSignal) -> Unit does Processes`, with `Terminate`, `Interrupt`, `HangUp`, `User1`, `User2`, or `Kill` |
  | `wait` | `fn() -> Exit does (Processes, Fail[ProcessError])` |

  ```ml
  with server = processes.started(Command.new("python3", ["-m", "http.server"], errors: Shown))?
  for line in server.output_stream().lines()? { print_line(line) }
  ```
  - What is written to the input comes after the `input` of the command. The program reads its end after `end_input`, for which a program such as `sort` waits. Several tasks can read and write at once. A program waits when it writes more than the system keeps, about 64 KiB, until somebody reads it. If its task is cancelled meanwhile, as by `async.timeout`, the part that went over stays there, and what is written next comes right behind it.
  - **`wait`** ends the input and gives how the program ended, as often as it is asked. It keeps what nobody reads meanwhile, up to `most_bytes`, for a stream that reads it later. So it never waits for a program that waits for a reader. It fails if the program was stopped for a limit, and so do the streams and the input after `within`.
  - `signal` reaches the program and everything that it started.
  - Using a process after its function has ended is a panic.
- **[PRG-163]** **Pipes and the terminal:** `command.pipe(next)` is `next`, which reads what `command` writes, as `command | next` in a shell:
  ```ml
  let words = Command.new("cat", ["letter.txt"]).pipe(Command.new("sort", [])).pipe(Command.new("uniq", ["-c"]))
  print(processes.output(words)?)
  ```
  - The system passes the bytes on, and none of them come through this program. The first program gets its own `input`, the last one says where the output goes, and `most_bytes` and `within` of the last one hold for all. Each one has its own folder and variables.
  - **All programs count:** `run` and `output` fail with the last program that failed, and name it. `finish` gives its `exit`, or that of the last program if none failed, and the errors of all of them. A program before the last one that was ended by `SIGPIPE` did not fail: the next one did not want more, as `head`. If one of them cannot be started, the others are stopped.
  - **`Terminal`** as the `input` lets the other program read what this one would read. If that is a terminal, the other program has it until it ends, as the one that a shell runs: it gets Ctrl-C, can ask for a password, and can fill the screen. Then this program has it again, with its modes if the other one was ended by a signal.
- **[PRG-14]** **Time:** `std/time` has everything about time in one import:
  ```ml
  import std/time (Date, TimeOfDay, Zone, duration, pattern)

  let today = time.today(stockholm)
  let due = today.plus_months(1).last_of_month().at(TimeOfDay.new(9, 0)?).to_time(stockholm)
  let day = today.format(pattern"${Day}.${Month}.${Year}")
  ```

  | Type | What it is |
  |---|---|
  | `Time` | A moment, the same everywhere on earth |
  | `Duration` | A length of time, never negative (`[PRG-136]`) |
  | `Date`, `TimeOfDay`, `LocalDateTime` | A day in a calendar, what a clock shows, and both together, without a zone (`[PRG-58]`) |
  | `Zone` | What the clocks of a region show at each moment (`[PRG-137]`) |
  | `Pattern` | How the text of one of them looks (`[PRG-59]`) |
  | `TimeError` | Why a text or numbers are none of them |

  `Time`, `Duration`, and `TimeOfDay` count microseconds in an `i64`, so they are exact to the millionth of a second, and a `Time` can be 292,277 years before or after 1970. All of the types are compared, and their `Display`, `Debug`, and JSON is their text. A value goes to another type by a function of the type that one has: `time.to_local(zone)`, `date.at(time)`, `shown.to_time(zone)`.

  | Function | Type |
  |---|---|
  | `Clock.now` | `fn() -> Time does Clock`: the moment of the call |
  | `time` | A tag (`[EXP-29]`): `time"2027-01-31T08:30:00Z"` is a `Time`. The compiler checks the text, which has a year of four digits, seconds, up to six digits after them, `Z` or an offset, and no values in it, so it cannot fail. The import of `std/time` brings it, because it has the name of the module, and a variable called `time` does not hide it (`[EXP-29]`) |
  | `Time.parse` | `fn(String) -> Time does Fail[TimeError]` |
  | `Time.parse_as`, `format` | `fn(String, Pattern, Zone, at_change: AtChange = Usual) -> Time does Fail[TimeError]`, and `fn(Time, Pattern, Zone) -> String` |
  | `plus`, `minus` | `fn(Time, Duration) -> Time` |
  | `since` | `fn(Time, Time) -> Duration`, the later one first, and 0 if the second one is later |
  | `to_local` | `fn(Time, Zone) -> LocalDateTime` |
  | `to_unix_seconds`, `to_unix_millis`, `to_unix_micros` | `fn(Time) -> i64`, from the start of 1970 in UTC, rounded down |
  | `Time.from_unix_seconds`, `from_unix_millis`, `from_unix_micros` | `fn(i64) -> Time` |

  - The clock of the system can be set, so a later call of `now` can return an earlier time. How long something takes is measured with `Clock.elapsed` (`[PRG-135]`).
  - The text of a `Time` is RFC 3339 in UTC with six digits after the seconds, such as `2026-12-18T19:31:52.004000Z`. There are always six, so such texts have the order of the moments, as the keys of a table need it. A year before 0 or after 9999 has a sign and at least six digits, such as `+010000-01-01T00:00:00.000000Z`.
  - `Time.parse` reads the text of RFC 3339: the date, `T`, the time with seconds and optionally `.` and fractions of a second, and `Z` or an offset such as `+02:00` or `-05:30`. It also reads `t` and `z`, and a year as `Display` writes it. Digits after the microseconds are dropped, and the second 60 of a leap second is the first second of the next minute.
  - **Failures:** `TimeError` has the `text`, the `form` that was asked for with an example, and the `problem`: `NotRead` for a text in another form, and `OutOfRange` for a part that is too large, such as the month 13, the 30th of February, or the hour 24, for parts that do not fit each other, such as a wrong day of the week, and for what is too far away. All functions of `std/time` that fail do it with this type. Its message is one line, also if the text has line ends.
  - A `Time` has no year and no hour, because these depend on the zone: `time.to_local(zone).date.year()`.
  - `plus` and `minus` are functions and not operators, because both operands of an operator have the same type (`[TYP-23]`). A result that is out of range is a panic, as for `i64` (`[TYP-43]`). `try_plus`, `try_minus`, `Time.try_from_unix_seconds`, and `Time.try_from_unix_millis` give `None` instead, and are for numbers from outside.
- **[PRG-135]** **The clocks of the machine:** The effect `Clock` has three operations, on every target:
  ```ml
  pub effect Clock {
    fn now() -> Time
    fn elapsed() -> Duration
    fn zone() -> Zone does Fail[TimeError]
  }
  ```
  - **Measuring:** `elapsed` is the time since the program started. It never goes back, whatever somebody does to the clock of the system, and it goes on while the machine sleeps: a program on a laptop that was closed does not believe that it still has a lock. So `Clock.elapsed() - start` is how long something took. The library measures everything in this way: locks, caches, limits of how often something happens, and the length of a request. Only a wait, as of `Async.sleep` and `async.timeout`, stands still while the machine sleeps, and ends that much later.
  - **`zone`** returns the time zone of the machine, so that a program shows times as the clock of its user does. It is the one that the variable `TZ` names, as in `Europe/Stockholm` or `:Europe/Stockholm`. If the variable is empty, it is UTC, as for the other programs of the system. Without the variable, it is the one that `/etc/localtime` leads to, or that `/etc/timezone` names if `/etc/localtime` is no link, and UTC if there is neither. It fails with the name if that is not a zone of the database, such as `CET-1CEST`, or with the path `/etc/localtime` if nothing says which zone this file has. In a page, it is the zone of the browser, and it fails if the browser does not know it.
  - **In a page,** `now` and `elapsed` are as exact as the browser allows, which is between 5 microseconds and 1 millisecond.
  - `time.today(zone)` is the date of today there. Nothing else in `std/time` asks for the present time: a program gets it from `Clock` and passes it on.
  - **Tests:** `with time.clock_at(moment)` lets the clock stand still at a moment, with UTC as the zone of the machine, or the one of `zone:`. `with async.simulated(start: moment)` is for code that waits: there, the clock goes on with everything that sleeps (`[EFF-24]`).
- **[PRG-136]** **Lengths of time:** A `Duration` is made with a unit, or read:

  | Function | Type |
  |---|---|
  | `duration` | A tag (`[EXP-29]`): `duration"1h 30m"` is a `Duration`. The compiler checks the text, which has no values in it, so it cannot fail. It can be a default value (`[EXP-65]`) |
  | `Duration.micros`, `millis`, `seconds`, `minutes`, `hours`, `days` | `fn(i64) -> Duration` |
  | `Duration.parse` | `fn(String) -> Duration does Fail[TimeError]`, for the form of ISO 8601 |
  | `Duration.zero` | `fn() -> Duration` |
  | `to_micros`, `to_millis`, `to_seconds`, `to_seconds_f64` | `fn(Duration)` to an `i64` without the rest of the last one, or to an `f64` |
  | `parts` | `fn(Duration) -> DurationParts`, with `days`, `hours`, `minutes`, `seconds`, `millis`, and `micros`, each as large as it can be |
  | `+`, `-`, `times`, `divided_by` | The last two are `fn(Duration, i64) -> Duration`: this many times, and one of so many equal parts, rounded down |
  | `try_add`, `try_sub`, `try_times` | The same with an `Option` |
  | `round` | `fn(Duration, Duration) -> Duration`, the nearest multiple of the second one |
  | `to_iso` | `fn(Duration) -> String`, the same form |

  - **Never negative:** A negative number, a longer length taken from a shorter one, and a result that does not fit are a panic, so a mistake in the direction of time does not go unseen. `try_sub`, `try_add`, and `try_times` give `None` instead: `duration"1s".try_times(count)` is right for a number that somebody sent.
  - **Units:** A minute has 60 seconds, an hour 60 minutes, and a day 24 hours. A day of a calendar can be shorter or longer, and a month has no fixed length: `date.plus_days` and `date.plus_months` count those.
  - **Text:** The text of a `Duration` has every unit that is not zero, so nothing is left out: `1h 30m 5s`, `1.5s`, `250ms`, `7us`, and `0s`. Seconds have up to six digits after a point, and milliseconds, which only a length below one second has, up to three. `round` makes it short for people. This is the text for code and for people. The tag has the units `d`, `h`, `m`, `s`, `ms`, and `us`, the largest first and each at most once, with or without a space between them.
  - **Outside** of the program, in every format, a query, a setting, and an option of a command, a `Duration` is a text of ISO 8601, which other programs know, and nothing else: `PT1H30M`, `PT0.25S`. `Duration.parse` reads weeks, days, hours, minutes, and seconds, as in `P2W`, but no years and months. Seconds can have digits after a point, and those after the microseconds are dropped, as in every text of a time. Other text fails. `to_iso` and `Encode` write hours, minutes, and seconds, as in `PT25H30M`, because a day there can be one of a calendar.
- **[PRG-58]** **Dates and times of day:** They have no time zone. A `Date` is a birthday or the day of an invoice, a `TimeOfDay` is what a clock shows, to the microsecond, and `LocalDateTime = { date, time }` is both, as a calendar on the wall shows them:

  | Function | Type |
  |---|---|
  | `date` | A tag (`[EXP-29]`): `date"2027-01-31"` is a `Date`. The compiler checks the text, which has a year of four digits and no values in it, so it cannot fail |
  | `Date.new`, `Date.from_week`, `Date.parse`, `Date.parse_as` | `fn(i32, i32, i32) -> Date` from a year, a month, and a day, `fn(Week, day: Weekday = Monday) -> Date`, `fn(String) -> Date`, and `fn(String, Pattern) -> Date`, `does Fail[TimeError]` |
  | `year`, `quarter`, `month`, `day`, `weekday`, `week` | `fn(Date)` to an `i32`, a `Weekday`, or a `Week`, which has `year` and `number` |
  | `plus_days`, `plus_months`, `plus_years` | `fn(Date, i64) -> Date`, and the other two with an `i32`. Negative numbers go back |
  | `first_of_week`, `first_of_month`, `last_of_month`, `first_of_quarter` | `fn(Date) -> Date` |
  | `on_or_after`, `on_or_before` | `fn(Date, Weekday) -> Date`, the nearest date with this day of the week |
  | `days_since`, `years_since` | `fn(Date, Date) -> i64`, and an `i32`, the later one first |
  | `at`, `start_of_day` | `fn(Date, TimeOfDay) -> LocalDateTime`, and `fn(Date, Zone) -> Time` |
  | `TimeOfDay.new`, `TimeOfDay.parse` | `fn(i32, i32, second: i32 = 0) -> TimeOfDay` from an hour and a minute, and `fn(String) -> TimeOfDay`, `does Fail[TimeError]` |
  | `TimeOfDay.midnight` | `fn() -> TimeOfDay` |
  | `hour`, `minute`, `second`, `micros` | `fn(TimeOfDay) -> i32` |
  | `to_duration`, `TimeOfDay.from_duration` | `fn(TimeOfDay) -> Duration` from midnight, and `fn(Duration) -> Option[TimeOfDay]` |
  | `LocalDateTime.parse`, `LocalDateTime.parse_as` | `fn(String) -> LocalDateTime`, and `fn(String, Pattern) -> LocalDateTime`, `does Fail[TimeError]` |
  | `format` | `fn(Date, Pattern) -> String`, and the same for a `LocalDateTime` |

  - **Text:** `2026-12-22`, `09:30:00`, and `2026-12-22T09:30:00`, with `.250` or `.250125` after it if there is a part of a second. A year outside of 0 to 9999 is written as for `Time`. `TimeOfDay.parse` and `LocalDateTime.parse` also read a time without seconds, as forms in a page send it. The second 60 is none that a clock on the wall shows, so they fail with `OutOfRange`. The calendar is the Gregorian one, also for the years before it was used, and the year before 1 is 0. The dates are those of the moments that a `Time` can be, up to the year 294247.
  - **Months of different length:** `plus_months` and `plus_years` keep the day of the month, or take the last day of the month if it has no such day. So one month after the 31st of January is the 28th or 29th of February, and one year after the 29th of February is the 28th. Counting from the same first date each time keeps the 31st: `start.plus_months(2)` and not `start.plus_months(1).plus_months(1)`. A result that is out of range is a panic.
  - **Ages:** `years_since` counts birthdays, so who was born on the 29th of February is one year older on the 1st of March of a year without it.
  - **Days of the week:** `month.first_of_month().on_or_after(Monday)` is the first Monday of a month, and `month.last_of_month().on_or_before(Friday)` the last Friday. `Weekday` starts with `Monday`, as ISO 8601 does: `day.number()` is from 1 for Monday to 7 for Sunday, and `Weekday.from_number(number)` gives the day, or `None`.
  - **Weeks** are those of ISO 8601: they start on Monday, and the first one of a year has the first Thursday, so the 1st of January can be in the last week of the year before. The `Display` text of a `Week` is `2026-W52`. `Date.from_week` fails if the year has no such week.
- **[PRG-137]** **Time zones:** `Zone.parse(name)` is a zone of the database of the IANA, with a name as the database writes it, such as `Europe/Stockholm`; another name fails with `NotRead`. `Zone.utc()` is UTC, and `Zone.all()` are the zones that there are, for a list to choose from. `zone.offset_seconds(time)` is how far its clocks are ahead of UTC at a moment. On the native target the database is part of the program, so it needs no files of the system and gives the same answer on every machine. In a page it is the one of the browser. An API or a file SHOULD keep the name of a zone with a time in the future, because a country can still change its clocks.
  - **An hour that is missing or there twice:** `shown.to_times(zone)` gives every moment at which the clocks show something, the earliest first: almost always one, none in the hour that they jump over in spring, and two in the hour that they show twice in autumn. `shown.to_time(zone)` is always a moment. The parameter `at_change` says which, so that it can be seen in the code:

    | `at_change:` | Shown twice | Jumped over: 02:30 |
    |---|---|---|
    | `Usual`, if it is left out | The first time | As much later as the clocks jump: 03:30 |
    | `Earlier` | The first time | As much earlier: 01:30 |
    | `Later` | The second time | As much later: 03:30 |

  - `date.start_of_day(zone)` is midnight, the first one if there are two, or the end of the jump if the clocks jump over midnight. The day ends at `date.plus_days(1).start_of_day(zone)`, which can be 23 or 25 hours later.
- **[PRG-59]** **Patterns for dates and times:** The tag `pattern` (`[EXP-29]`) of `std/time` makes a `Pattern` out of text and parts. The parts are the variants of the type `DatePart`, so a part that does not exist is a compile-time error:
  ```ml
  import std/time (Clock, Date, pattern)

  let long = pattern"${WeekdayName}, ${DayNumber} ${MonthName} ${Year}"
  Clock.now().format(long, stockholm)                             // Tuesday, 22 December 2026
  Date.parse_as("22.12.2026", pattern"${Day}.${Month}.${Year}")?  // 2026-12-22
  ```

  | Part | Text |
  |---|---|
  | `Year` | `2026` |
  | `Month`, `MonthNumber`, `MonthName`, `MonthShort` | `07`, `7`, `July`, `Jul` |
  | `Day`, `DayNumber` | `05`, `5` |
  | `WeekdayName`, `WeekdayShort` | `Sunday`, `Sun` |
  | `WeekOfYear`, `WeekYear` | `27`, `2026`, of ISO 8601 |
  | `Hour`, `HourNumber`, `Hour12`, `AmPm` | `09`, `9`, `9` from 1 to 12, `AM` or `PM` |
  | `Minute`, `Second`, `Millis`, `Micros` | `04`, `09`, `012`, `012345` |
  | `Offset` | `+01:00`, or `Z` for none |

  - The names are English in every place of the world, and the library has no others. Dates in numbers have a pattern for each country, such as `pattern"${Month}/${Day}/${Year}"`. For names in another language, a program has an array of its own.
  - Reading needs a year, a month, and a day in the pattern, and `AmPm` next to `Hour12`; parts of the time of day that are not in it are 0. The whole text has to have the form of the pattern, with the same letters, and otherwise reading fails with `NotRead`. A number that is out of range, or that does not fit the others, as a wrong weekday, fails with `OutOfRange`.
  - `Time.parse_as` takes the offset from the text if the pattern has `Offset`. Otherwise the text is about the clocks of the zone, as for `to_time`, and `at_change` is the same as there.
  - A pattern that cannot do what it is used for is a mistake in the program and a panic: writing a date with a part of the time of day, writing a `LocalDateTime` with `Offset`, or reading without one of the parts above, whatever the text is.
  - `Pattern.rfc3339()` is `2026-12-22T09:30:00+01:00`, with the offset of the zone. `Time.parse` reads it, and every other form of RFC 3339. Before a country had zones, its clocks were ahead by a time with seconds in it, such as `+00:53:28`. RFC 3339 has no such offset, so only `Time.parse_as` reads that text.
- **[PRG-138]** **Dates of HTTP:** `time.to_http_date()` is the form that the headers of HTTP have, `Tue, 22 Dec 2026 08:30:00 GMT`, and `Time.parse_http_date(text)` reads it. It also reads the two older ones that RFC 9110 asks every reader to take: `Tuesday, 22-Dec-26 08:30:00 GMT` and `Tue Dec 22 08:30:00 2026`. A year of two digits is the one of this century, the last, or the next in which the date has this day of the week, so the answer does not depend on the present time. Another day of the week fails with `OutOfRange`.
- **[PRG-15]** **`Random`:** Random values come from the secure source of the system on every target. There is no other generator in the library, so nobody takes one by mistake whose values can be guessed.
  ```ml
  pub effect Random {
    fn bytes(count: usize) -> Array[u8]
  }
  ```

  | Function of `std/system/random` | Type |
  |---|---|
  | `random.number` | `fn() -> u64 does Random` |
  | `random.between[N: Integer]` | `fn(N, N) -> N does Random` |
  | `random.float` | `fn() -> f64 does Random` |
  | `random.pick[T]` | `fn(Array[T]) -> Option[T] does Random` |
  | `random.shuffle[T]` | `fn(Array[T]) -> Array[T] does Random` |
  | `random.text` | `fn(usize, String) -> String does Random` |
  | `random.seeded[T, E]` | For tests: `fn(u64, fn() -> T does (Random, E)) -> T does E` |

  - `bytes` returns bytes, each of which has every value with the same chance. `number` returns 8 of them as a number, of which the first one is the smallest part. Everything else comes from `number`. A program MAY ask the system for more bits than it needs now, and forgets each one when it gives it out.
  - `between(low, high)` returns a number of any type of whole numbers from `low` to `high`, both included, each with the same chance. It panics if `low` is larger than `high`.
  - `float` returns a number that is at least 0 and less than 1.
  - `pick(items)` returns one of the elements, or `None` for an empty array. `shuffle(items)` returns all of them in another order, each order with the same chance.
  - `text(length, characters)` returns `length` characters, each one picked from `characters`. It panics if `characters` is empty.
- **[PRG-160]** **Random values that are the same in every run:** `random.seeded(seed, body)` runs `body` with values that follow from `seed` by SplitMix64, so that a test gets the same ones every time, on every target. Whoever knows the seed knows them all: a key that is made with them is no secret. So it has the effect `Test` (`[MOD-30]`), and only a test can call it. A program that needs the same values again, such as a simulation, handles `Random` itself and says how.
- **[PRG-161]** **`Uuid`:** `Uuid` of `std/system/uuid` is an opaque type of 128 bits. It implements `Eq`, `Ord`, `Display`, `Debug`, `Encode`, and `Decode`. As text it has 32 small letters and digits in groups, as in `0192f3c1-7c4e-7b0a-9d53-0c6a2b1e4f88`, also in JSON, and its order is that of the text.

  | Function | What it gives |
  |---|---|
  | `Uuid.new()` | Version 4 of RFC 9562: 122 random bits. Needs `Random` |
  | `Uuid.v7()` | Version 7: 48 bits for the milliseconds since 1970, and 74 random ones. One of a later millisecond is larger, so new rows of a table lie next to each other. Needs `Clock` and `Random` |
  | `Uuid.nil()` | The one whose bits are all 0 |
  | `Uuid.parse(text)` | The one with this text, of any version, in small or large letters. Any other form fails with a `UuidError` |
  | `id.to_bytes()`, `Uuid.from_bytes(bytes)` | Its 16 bytes, and an `Option` of the one with these bytes |
- **[PRG-30]** **Passwords:** `std/crypto/passwords` makes what a service keeps of a password, so that whoever reads the stored text cannot learn the password from it:

  | Function | Type |
  |---|---|
  | `hash` | `fn(String, method: Option[PasswordMethod] = None) -> String does (Random, Async)` |
  | `matches` | `fn(String, Option[String]) -> Bool does Async`, with the stored text, or `None` for a name that is not known |
  | `needs_new` | `fn(String, method: Option[PasswordMethod] = None) -> Bool`: whether a stored text has less work than `hash` gives it now, or cannot be read |
  | `key` | `fn(String, Array[u8], usize, method: Option[PasswordMethod] = None) -> Array[u8] does Async`: a key of so many bytes from a password and a salt |

  - A `PasswordMethod` is `Argon2id { memory, passes, lanes }` (RFC 9106), with the memory in KiB, or `Pbkdf2 { hash, rounds }` (RFC 8018). Without one it is Argon2id with 19456 KiB, 2 passes, and 1 lane. A later version MAY make it stronger, and SHALL still read what earlier ones made.
  - `hash` gives `$argon2id$v=19$m=19456,t=2,p=1$<salt>$<key>`, with a random salt of 16 bytes and a key of 32 bytes in base64 without `=`. `Pbkdf2` gives `$pbkdf2-sha256$i=<rounds>,l=<length>$<salt>$<key>`. The same password gives another text each time.
  - `matches(password, hash)` reads these texts, also from other systems, and `$pbkdf2-sha256$<rounds>$<salt>$<key>` with `.` in place of `+`. It compares the keys in constant time. For `None` and for any other text it is `false`, and so it is for one with a salt below 8 bytes or a key below 16 bytes; that takes as long as `hash`, so that the time does not tell which names exist. A text with another method takes its own time until it is made again. The library does not read bcrypt and scrypt.
  - `needs_new` compares the memory times the passes for Argon2id, and wants at least 7168 KiB unless the method has less.
  - More than 1 GiB of memory, 4 GiB for all passes together, 255 lanes, or five million rounds, counted again for each digest that the key is long, are refused, so that a stored text costs seconds at most: `matches` is `false`. In the code of a program such a method is a mistake, as is one with too little work: `hash` and `key` panic. So does `key` for no bytes and for more than 1024, and with Argon2id for a salt below 8 bytes and a key below 4 bytes.
  - The work is slow on purpose, so that trying many passwords takes long, and other tasks run meanwhile. Only as many keys are made at once as there are processors. A task that is cancelled while it waits for its turn leaves the queue; work that has begun goes on to its end.
- **[PRG-16]** **Requests to other services:** `std/net/http` has the system effect `Http`. Its operations may change, so code calls `http.get`, `http.post`, `http.send`, or a `Client` (`[PRG-186]`), and a test answers them with `http.answered` (`[PRG-188]`):
  ```ml
  fn title(id: i32) -> String does Http, Fail[HttpError] {
    http.get("https://example.com/books/${id}")?.read_text()?
  }
  ```
  ```ml
  pub type Method = Get | Head | Post | Put | Patch | Delete | Options
  pub type Header = { name: String, value: String }
  pub type Request = {
    method: Method, url: String, headers: Array[Header], body: Array[u8],
    params: Array[(String, String)], route: Option[String], arrival: Option[Arrival],
  }
  pub type Response = { status: u16, headers: Array[Header], body: Array[u8], url: String }

  pub type HttpError = { url: String, problem: HttpProblem, repeatable: Bool }
  pub type HttpProblem =
    | NotConnected(String) | ConnectionLost(String) | TimedOut | Status(Response) | BadUrl
    | TooLarge { most_bytes: usize } | NotText | Unreadable(DecodeError)
    | NotAllowed | InUse | Other(String) | Failed(String)
    | Away { reason: String, retry_after: Option[Duration] }
  ```
  - **One meaning everywhere:** `http.get(url)`, `http.post(url, value)`, `http.send(request)`, and the functions of a `Client` with these names give the whole answer. It has 30 seconds and may have 16 MiB (16,777,216 bytes) after decoding, both of which a `Client` can change. A status from 400 on is the failure `Status` with the whole answer, and `error.status()` is its number. `post` sends JSON. A `Request` comes from `Request.new(method, url)`, with `with_header`, `add_header`, `with_json`, `with_form`, and `with_body`, which takes the kind of the bytes, so no body goes without its `content-type`. A request with `Get` or `Head` that has a body fails with `Other` before it is sent, because servers and browsers leave such a body out.
  - **Reading:** `read_json` reads the body as the type that is asked for, or fails with `Unreadable`; an answer without a body is `null`. `read_text` fails with `NotText` if the body is not UTF-8. `url` of a `Response` is the address that was asked, so each message names it.
  - **Failures:** `NotConnected` says that the server got nothing: nobody listens, there is no such name, or the connection could not be encrypted. `ConnectionLost` and `TimedOut` leave open what the server did. `BadUrl` is an address that cannot be read or has another scheme than `http` and `https`. The rest is `Other` with a message. No message has the value of a header in it, because it can be a secret.
  - **Headers:** Their names are compared without regard to upper and lower case. `header` gives the value of the first one with a name, and `header_values` all of them. `with_header` puts one in place of all with this name, and `add_header` adds one. Both panic for a name or a value that no header can have, such as one with a line end, so nothing from outside adds a header of its own. Spaces and tabs around a value are not sent, because HTTP/2 forbids them. A value with other letters than those of English, such as a name of a person or of a file, goes out and is read as UTF-8 on every target, also in an answer that is written in parts.
  - **URLs** are read as `[PRG-180]` says. The fragment is not sent. In a browser, one without a scheme, such as `/notes`, is relative to the address of the page; elsewhere it fails with `BadUrl`, and the message says that it needs a page.
  - **Answers that point to another address** are followed up to 20 times. To another scheme, host, or port, a request goes on with only those of its headers that say what the program wants and what the body is: `accept`, `accept-charset`, `accept-encoding`, `accept-language`, `cache-control`, the `content-` and `if-` headers, `range`, and `user-agent`. Every other header stays with the server that it was for, because any name can carry a key, such as `x-api-key`, and no certificate of the client is shown there. A letter that no address can have as it is, as in `location: /ä`, is read as the `%` codes of its bytes. A page in a browser does not learn where an answer points to, so a request with a header of another name than these, `authorization`, and `cookie` is not followed there, and fails with `Other`.
  - **What the target adds** unless the request has it: `user-agent: asterion`, `accept: */*`, `accept-language: *`, `host`, and `accept-encoding: gzip, deflate, br, zstd`. It decodes an answer in one of these forms, also in several one after another, which are undone from the last to the first; more than five fail, and so does a body that is broken or ends too soon. A target MAY refuse a body in `zstd` with a window of more than 8 MB (RFC 9659), as the native one does. The headers `content-encoding` and `content-length` of an answer that was decoded are left out, because they are about a body that nobody has any more: a service that passes the answer on would send the wrong length with it. On the native target, a request with `accept-encoding: identity` gets the body and the headers as the server sent them. A status line with headers of more than 16 KB fails, and so does one with more than 1000 headers, or an answer that breaks the rules of HTTP in the middle of its body.
  - The target takes the versions of HTTP and the encryption from the platform or a library that others maintain. Over `https` the native target speaks HTTP/2 if the server does.
  - **Keys that a quantum computer cannot find:** The native target agrees on the keys of every encrypted connection with X25519MLKEM768 (RFC 10024) if the other side knows it and speaks TLS 1.3, as a client and as a server. So whoever records the connection cannot read it later with a quantum computer. Nothing turns this off. A client offers it first and sends a key for X25519 beside it, so that a server without it can answer at once; X25519, P-256, and P-384 are for those that do not know it. A part of a key exchange that is broken ends the connection. In a browser, the browser decides.
  - The operations wait (`[EFF-20]`): other tasks run meanwhile, and a request ends when its task is cancelled. An answer that is open is closed when the last reference to it goes, as files are (`[PRG-13]`).
- **[PRG-17]** **Connections:** `std/net/tcp` has the system effect `Tcp` for a protocol that the library does not have. Its operations may change, so code calls the functions:
  ```ml
  fn main() {
    with log.to_standard_error
    tcp.serve("127.0.0.1:7000", fn(connection) {
      while let Some(line) = connection.read_line()? { connection.write_text("${line}\n")? }
    })?
  }
  ```
  - `serve(address, handler)` runs `handler` for each connection in a task of its own (`[EFF-21]`), and closes the connection when it returns. `connect(address, body)` opens a connection for `body`, and `open(address)` one that `close` ends. With `tls: true`, the certificate of the server has to be for the host in the address and lead to a root certificate of the system, or of the file that `SSL_CERT_FILE` names, and nothing turns this check off. Closing such a connection says good-bye (`close_notify`), so that the other side knows that nobody cut it.
  - An address is a host and a port with `:` between them, as in `127.0.0.1:8080`, `localhost:80`, or `[::1]:80`. Port 0 lets the system choose.
  - A `Connection` has `read(most_bytes)`, which gives at least one byte unless the other side has ended, `read_line`, `write`, `write_text`, and `peer`. Tasks can share it. What was read too far for a line is there for the next `read`, and so is everything that came when the task that reads is cancelled, also the beginning of a line: `async.timeout` around `read` or `read_line` loses nothing. `read` with `most_bytes` of 0 is a panic.
  - Failures are a `TcpError` with the address and one of `BadAddress`, `InUse`, `Refused`, `NotAllowed`, `TimedOut`, `Closed`, `TooLong`, `NotText`, and `Other`. Using a connection after `close` fails with `Closed`, because another task may have closed it, and closing it again does nothing. After the other side has ended its sending, it can still be written to.
  - `peer` of a client with IPv4 is its address with IPv4, also at a server that listens for both kinds.
  - The operations wait (`[EFF-20]`), and cancelling a task ends its wait. What is open when `main` ends is closed (`[PRG-05]`), and also when the last reference to it goes, as files are (`[PRG-13]`).
- **[PRG-18]** **A web server:** `http.serve(address, routes)` listens at `address`, written as for `[PRG-17]`, and answers each request with the route for it (`[PRG-61]`), in a task of its own (`[EFF-21]`). One that calculates for long holds up no other while a processor core is free, also if it waited for something before:
  ```ml
  fn main() {
    with log.to_standard_error
    http.serve("127.0.0.1:8080", [Route.get("/hello", fn(_) http.text("hello"))])?
  }
  ```
  - **Its log:** What a server has to say are entries of `Log` (`[PRG-299]`): `listens` with the field `address` when it takes connections, `listens no more` when it stops to, and the failures of this rule.
  - `HttpServer` is a system effect that only native programs have (`[PKG-03]`). Its operations may change. `serve` ends only by being cancelled or when it cannot listen: `InUse` if the port is taken, `NotAllowed` if the program may not listen there, `BadUrl` if the address cannot be read, and `Other` with a message for the rest.
  - In a `Request` that came in, `url` is the path with the query, as in `/books?id=7`, also if the first line had a whole address. `path` is the part before the `?` as it came, with its `%` codes. `query(name)` is the first value with that name, without `%` codes.
  - **Failures:** If the function of a route fails, the request is answered with status 500 as `application/problem+json`, or with 503 if the failure `is_temporary` (`[PRG-150]`), as when a database is away. A failure with a `retry_after` gives the header `retry-after`, in whole seconds and never less than it says. The answer says nothing about why. An entry `request failed` with the level `Error` has the fields `method`, `path` without the query, `status`, and `failure` with the text of the failure. There is one for each answer from status 500 on that has a cause (`[PRG-61]`), unless `logged` of `std/net/http/observed` had it in its own (`[PRG-174]`). A failure after an answer in parts has begun, which is broken off then, is the entry `answer broken off` without a status, unless the client went away. An answer that cannot be sent, because its status is none or below 200, or because a header has a character that no header can have, is the entry `answer not sent` with the name of the header and not its value, and the client gets a 500. The server goes on, and also after most panics (`[PRG-100]`).
  - **Answers:** `http.json(value)`, `http.text(text)`, `http.html(page)` (`[PRG-101]`), and `http.bytes(content, content_type)` have the status 200, `http.empty()` 204, and `http.redirect(location)` 303, each unless `status` says another one. They set the `content-type`. In `location`, what an address cannot have becomes `%` codes. The server says itself how long a whole answer is, whatever the program has in `content-length` and `transfer-encoding`, so an answer that came from another service can be sent with another body. An answer with status 204, 205, or 304 has no body, whatever the program gives it, because programs of others fail for one. A `content-length` of the program counts only for `Head`, whose answer has no body, and for an answer in parts (`[PRG-19]`), whose connection ends if less comes.
  - **Cookies:** `Cookie.new(name, value)` is for every path of the host until the browser is closed, with `SameSite=Lax`, `Secure`, and `HttpOnly`; `path`, `domain`, `lives`, `same_site`, `https_only`, and `hidden_from_scripts` change this. `SameSite=None` is always sent with `Secure`. The value is written with `%` codes, which `request.cookie(name)` reads, so nothing in it can add an attribute; a name, a path, or a domain that could is a panic. So is what browsers leave out or throw away without a word: a path that does not begin with `/`, a domain with anything but the letters, digits, `.`, `-`, and `_` of a host, a name that begins with `__Host-` or `__Secure-` for a cookie that such a name does not allow, and a name and a value of more than 4096 bytes together, as they are sent. A part of a second in `lives` counts as a whole one, because a browser forgets a cookie that lives for 0 seconds. `response.with_cookie(cookie)` sends one, and `without_cookie(name)` lets the browser forget it, also over `http`, where a browser takes no notice of a cookie with `Secure`: only a name that needs `Secure` has it then.
  - **TLS:** `tls: Some(Tls { certificate, key })` has the paths of two PEM files: the certificate of the server, followed by the certificates that lead from it to a root, and its private key. The server speaks TLS 1.2 and 1.3, and HTTP/2 or HTTP/1.1, whichever the client chooses. A file that cannot be used is a failure of `serve` that names it, before it listens. A connection whose handshake has not ended after 10 seconds is closed, and so is one that does not speak TLS; neither reaches the program.
  - **New keys:** The server looks at both files again when a connection arrives, at most once a second, so that a new certificate needs no restart. If what is in them changed, new connections get the new keys, and open connections go on. A file that changed less than a second ago may not be written to its end, so the server goes on with the keys that it has, and looks again when a later connection arrives. If the new files cannot be used, it goes on with the keys that it has, and an entry with the level `Error` has the reason, once for each change of the files. A program that writes new keys SHOULD write new files and rename them over the old ones.
  - **Certificates of clients:** `clients` without `tls` is a failure of `serve`, here and in `[PRG-75]`: nobody could show a certificate, and everybody would be let in. With `clients: Optional(roots)` or `Required(roots)`, a server asks its clients for a certificate that leads to one in the PEM file `roots`, is valid now, and is meant for clients. With `Required`, a client without one gets no answer. In both cases, a certificate that is not accepted ends the connection. For each client that it refuses, the server writes a warning with the address of the client as `client` and the `reason`, such as `it has expired`, but at most once in a minute for each reason. `request.certificate_name()` is the common name (`CN`) of its subject. It is `None` if there is none, or if the certificate does not have exactly one, or one that is empty, has a character U+0000, or is not written as the rules of certificates say, so that nobody is taken for somebody else.

- **[PRG-100]** **A panic in a request:** If the function of a route panics, only its request ends, and the server goes on. The request is stopped as a task is that is cancelled (`[EFF-36]`):
  - The tasks that the function started are cancelled, and all pending `defer` expressions of the request run, the last one first. A panic in one of them does not keep the others from running. What the request held is free again: its locks (`[EFF-47]`) and turns (`[EFF-33]`), files, connections, and other programs that it started. A transaction that was not committed is taken back. No other code of the request runs, and no `handle` or `attempt` in it sees the panic.
  - The answer has the status 500 and says nothing about why, as after a failure. If the function was answering in parts (`[PRG-19]`), the answer is broken off.
  - It is one entry of the log with the level `Error`: `request panicked`, with the method and the path of the request, but not its query, the message as `failure`, and the calls (`[MODE-42]`) as `calls`. If `logged` of `std/net/http/observed` is around the function, its entry `request` has the last two, and there is no other. Here is one for a person:
    ```text
    2026-12-24T19:31:52.004000Z ERROR request panicked method=GET path=/share/0 status=500 failure="division by zero" calls=["src/main.ast:8 in share","src/main.ast:16 in main"]
    ```
  - **The program still ends** (`[PRG-05]`) in these cases:
    - The panic comes from a clause of a `handle` around the server, or from code that such a clause called. All requests use the variables of that clause, and they may be half changed. The panic and a line that says so are on the standard error, as for every panic that ends a program: its log may be what is broken.
    - The program ran out of stack or memory (`[EXP-48]`): the request cannot let go of what it holds then.
    - The panic comes from a task that a scope around the server started, or from anything else that is not part of a request.
  - A request that panicked may have done a part of its work: what it changed outside of a transaction stays, such as a file that is half written, or the first of two operations of a handler. What belongs together SHOULD be one operation, or one transaction.
  - This is for the requests of `http.serve`, and for the calls of a server of gRPC (`[PRG-237]`). In a test, a panic ends the test.
- **[PRG-19]** **Bodies in parts:** A route can read the body of its request in parts and send its answer in parts, and a client can do both as well. So a large file, a long answer, or events over time are never in memory at once:
  ```ml
  fn count(request: Request) -> Response does HttpStream, Fail[Refusal] {
    let mut total: usize = 0
    for part in request.body_stream()? { total += part.len() }
    http.text("${total} bytes")
  }

  fn numbers(_request: Request) -> Response does HttpStream {
    with out = http.stream_answer("text/csv")
    for number in 1..=1000 { out.write_text("${number}\n") }
  }

  fn main() {
    with log.to_standard_error
    http.serve("127.0.0.1:8080", [Route.post("/count", count).streamed(), Route.get("/numbers", numbers)])?
  }
  ```
  - A route that does this has the system effect `HttpStream`, which only native programs have (`[PKG-03]`). Its operations may change.
  - `request.body_stream()` is a `Stream` (`[PRG-120]`) of the body of a route with `streamed`, whose body has no limit but that of the program or of `at_most`. Reading slowly makes the client wait. A body that was read already comes in one part.
  - `http.stream_answer(content_type, body)` sends the status and the headers at once, runs `body` with a `Writer` (`[PRG-123]`) in the same task, and ends the answer when `body` returns. It is what the route gives in the end. A client that reads slowly makes `body` wait, and does not fill the memory. Without a `content-length`, the body is sent in chunks. A body that is shorter than its `content-length` is broken off, after what was written of it. Nothing of a body is written for `Head`.
  - If `body` fails or panics, or its task is cancelled, the answer is broken off, so the client sees that it is not whole. What was written before that goes out first, if the client takes it at once: a proxy that gets nothing at all can have the request sent again.
  - If the client goes away before the answer is whole, the task of the request is cancelled (`[EFF-21]`), so its `defer` expressions run. This holds for every request of `http.serve`. A client that only ended its own side of the connection after a whole request can still take the answer, and looks the same as one that went away until something is written to it. So it counts as one that went away when no byte of the answer was sent for a tenth of a second.
  - `stream_answer` works in the task of the request, or in one that it started, and panics if the request is answered already. Where there is no server, as in a test, it gives the whole answer, and panics for one of more than 16 MiB.
  - `client.send_stream(request, body)` sends a request whose body `body` writes in parts, and gives the whole answer. The time of the client begins when the body has ended. `client.open(request)` gives a `Download` as soon as the answer begins, whose `body` is a `Stream` that closes the connection if it is closed before its end; the time of the client is for the start and for each part. A page in a browser has `open`, and fails for `send_stream`, because not every browser can send a body in parts.

- **[PRG-61]** **Routes:** A `Route[E]` says which requests a function answers, and `E` are the effects of the function. An array of them is a server, for `http.serve` and for a test:
  ```ml
  fn routes() -> Array[Route[Orders]] {
    [Route.get("/orders/:id", find), Route.post("/orders", place)]
  }

  fn find(request: Request) -> Response does Orders, Fail[Refusal] {
    let id: i64 = request.param("id")?
    http.json(Orders.find(id).ok_or(http.refusal(404, "there is no order ${id}"))?)
  }

  fn place(request: Request) -> Response does Orders, Fail[Refusal] {
    let order: NewOrder = request.read_json()?
    http.json(Orders.place(order), status: 201)
  }
  ```
  - **Paths:** A path starts with `/`. `:name` between two `/` is a part that is not empty, and `*name` at the end is all that is left, also nothing. A path that is not written so, and two routes for the same requests, are a panic when the routes are made, the server starts, or `http.answer` asks them. If several routes fit, the one that says more at the first step where they differ answers: a text says more than a part, and a part more than all that is left. The order of the array says nothing. A `/` at the end counts. `Route.group(path, routes)` puts a path in front, whose last `/` is the one that the path of a route begins with, and in which the route `/` is the group itself, and `Route.list(routes)` gives the method and the path of each as text. `request.route` is the path of the route that answers, as it was written and with those of its groups, such as `/orders/:id`, or `None` if no route has the path and the method.
  - **What a server answers on its own:** 404 for a path that no route has, 405 with the header `allow` for a method that the path does not have, and 204 with `allow` for `Options`. The route for `Get` also answers `Head`, without the body and with its `content-length`. `Route.all` answers all that no other route answers, instead of this.
  - **Refusals:** A failure with a `Refusal` is the answer that it says: its status, its headers, and the JSON `{"title", "status", "detail", "mistakes"}` of the kind `application/problem+json` (RFC 9457). Each of `mistakes`, which are left out if there are none, has the place as `at`, as in `[PRG-142]`, and the `problem`. A function can fail in up to three other ways, each with a `Display` and a `CanRetry`, which are failures of the server (`[PRG-18]`), and nobody who sent a request sees their texts. `with_cause` of a `Refusal` and of a `Response` keeps why the service could not answer, such as the failure of a database behind a 503, for the log of the service (`[PRG-174]`). Whoever asked never gets it. A refusal from status 500 on without a cause has its message as one.
  - **Reading:** Each function reads the type that is asked for, and refuses what does not fit, with every mistake (`[TYP-39]`). `param` gives a part of the path, or 404. `read_query` gives a record or 400. `read_json` needs the header `content-type: application/json`, or one that ends in `+json`, which a form of another site cannot send, and otherwise refuses with 415; text that is no JSON is 400, and JSON that does not fit 422. `read_form` reads a form of a page, also the texts of one with files, with 415 and 422 in the same way. More than 1000 fields are 413. A body with a `content-encoding` is 415 for all three. `read_text` refuses a body that is not UTF-8 with 400, and `bearer_token` a request without `authorization: Bearer <token>` with 401. If the header `authorization` is there twice, `bearer_token`, `around.basic_auth`, and `bearer.required` (`[PRG-280]`) refuse with 400. All lines of the header `cookie` count together, as HTTP/2 sends them. If one name of a cookie is there several times, which is no mistake of a browser that got it for two paths, `cookie` gives the first one, which is the one for the longest path. A page of a subdomain can set one for all of a site, and no server can tell, unless the name begins with `__Host-`, as those of the library do. A query and a form have no place for a record, a map, or a variant with values in a field: a type with one is a panic of the functions that read and write them, which says to send it as JSON.
  - **Texts as values:** In a path, a query, and a form everything is text. The type of a field says what its text is: a number, `true` or `false`, a variant without values by its name, or a text with a form of its own. A box in a form that is ticked sends `on`, which is `true`. A name that comes several times is an array. For a field that takes one value it is a mistake that names the field, `it is there 2 times, and can be there once`, as in JSON (`[PRG-140]`), because a proxy or a page may have looked at the other value; `request.query(name)` alone gives the first one. A name that the type does not have is a mistake, unless the type takes no notice of others (`[TYP-103]`), as that of a page does to which other sites link with names of their own. If a field does not come, an `Option` is `None`, an array is empty, and a `Bool` is `false`, as for a box in a form that is not ticked. An empty text is `None` for a number that may be missing.
  - **Bodies:** The body is read before the function runs, at most 2 MiB (2,097,152 bytes); a larger one gets 413 without reaching the function. `at_most` sets another limit for a route. With `streamed`, the function reads the body itself (`[PRG-19]`). `read_text`, `read_json`, and a form without files are a panic there for a body whose length the request says, because it would be lost. The rest of a body that is refused is read and left out, up to 16 MiB, so that a client that first sends all of it sees the answer. If the body is said to be larger, the answer comes at once, and what still comes is left out as `[PRG-183]` says. A request with the header `expect` is answered at once.
  - **Around routes:** `Route.around(routes, wrap)` puts a function around that of each route. It gets the request and `next`, which answers it, so it can do something before and after, refuse, answer itself, or handle an effect of the routes, as one that says who is signed in. A failure of the inner function comes out of `next` as an `HttpError` with the problem `Failed`, which has its text, or `Away` if it `is_temporary`, so that a transaction around the routes is taken back in both cases. `Route.around_all` is also around the answers that the server gives on its own.
- **[PRG-101]** **HTML that a service writes:** `std/text/html` has the type `Html` and the tag `html"..."` that makes it (`[EXP-29]`). What stands in a `${}` never changes what is around it, as with `sql"..."` (`[PRG-28]`):
  ```ml
  fn hello(who: String, notes: Array[String]) -> Response {
    let items = notes.map(fn(note) html"<li>${note}</li>")
    http.html(html"<p class=\"greeting\">Hello ${who}</p><ul>${items}</ul>")
  }
  ```
  - In a value, `&`, `<`, `>`, `"`, and `'` are written as `&amp;`, `&lt;`, `&gt;`, `&quot;`, and `&#39;`. An `Html` stays as it is. A value can be text, a `Char`, a `Bool`, a number, a `Decimal`, a time, a date, a duration, a `Uuid`, and each type with `ToHtml`; `None` is nothing, and an array is its elements one after the other.
  - A value can stand in the text of an element and in an attribute between quotes. Anywhere else, no change of its characters would make it safe, so the template panics there, whatever the value is: in a tag, in an attribute without quotes, in a comment, in `script` and `style`, in an attribute whose name begins with `on`, in `srcdoc`, and after `javascript:`. A template that ends anywhere but in the text of an element panics as well. Where a value stands is what a browser says about the text before it, also if that has a mistake: after `<p =` or `<p a=b =`, a `"` begins no value, a comment ends with `-->`, `--!>`, or at once as `<!-->`, and `<!`, `<?`, and `</` before anything but a letter begin a comment that ends with the first `>`.
  - In the attributes for addresses, `href`, `src`, `action`, `formaction`, `poster`, `data`, and `xlink:href`, and in `to`, `from`, `by`, and `values`, with which a picture changes such an attribute, a value cannot name a scheme other than `http`, `https`, `mailto`, and `tel`. If it does, also with a `:` that the template has after it, `about:invalid` stands there. The text of the template may name each scheme.
  - In `style`, a value is a word or a number: letters from `a` to `z`, digits, spaces, and `#`, `%`, `.`, `,`, `+`, `-`, and `_`. With anything else it could end the rule that it is in, or load something with `url(`, so `invalid` stands there, and the browser leaves that rule out.
  - `html.trusted(text)` is text that is HTML already, and `"${page}"` is the text of an `Html`.
- **[PRG-62]** **Forms with files:** `std/net/http/upload` reads a form with files (`multipart/form-data`, RFC 7578) in parts, so no file is in memory at once:
  ```ml
  fn add(request: Request) -> Response does HttpStream, Files, Random, Fail[Refusal], Fail[FileError] {
    let form: SavedForm[About] = upload.save(request, "photos")?
    http.text("${form.files.len()} photos for ${form.fields.title}", status: 201)
  }
  ```
  - `save(request, folder)` puts each file into the folder under a new name that nobody can guess, and reads the other fields into the record that is asked for. If anything is wrong, none of the files stays. `parts(request)` is a `Stream` of the parts, each with a `Stream` of its content, for a program that does something else with them; what is not read of a part is left out, and reading it after the next part was asked for is a panic. A browser sends a field for a file in which nobody chose one as a file without a name and without content: that is no part and no file.
  - **Names of files** come from whoever sent the form. The `name` of a `SavedFile` has no folders, no characters that change a terminal or that a system does not take, and no dots at its start, and at most 100 characters; if nothing is left, it is `file`. It is for showing, and never a path.
  - **Limits:** 100 parts, 64 KiB for a part without a file, 16 MiB for a file, and 64 MiB for all of the form, each of which a call can change. More is refused with 413, a form that is broken or ends too soon with 400, and another kind of body with 415. The headers of a part have at most 8 KiB. The route needs `streamed`, or its own limit counts first.
  - **Names in a form** are written as browsers write them: a quote, a carriage return, and a line feed become `%22`, `%0D`, and `%0A`, and nothing else changes. These three are read back.
  - `request.with_files([FormPart.text(name, text), FormPart.file(name, file, content_type, bytes)])` makes a body, with a boundary that nobody can guess.
- **[PRG-63]** **Events and web sockets:**
  - **Events over time:** `events.answer(stream)` of `std/net/http/events` answers with `text/event-stream` and the events of a `Stream`, such as those of a channel. An `Event` has `data`, and it may have a `name` and an `id`. After every 15 seconds without an event it sends a comment, so that a proxy does not close the connection. `events.listen(client, path)` is the `Stream` of the events that a service sends. The data of an event has at most 1 MiB there, and an answer that ends in the middle of a line fails with `Cut`. An answer of another kind than `text/event-stream`, such as a page, fails with `NoAnswer`, and one with status 204 has no events.
  - **Web sockets** (RFC 6455) are in `std/net/http/socket`. `socket.accept(request, body)` answers a route for `Get` and runs `body` with a `Socket`, and `socket.connect(address, body)` connects to a `ws://` or `wss://` address. `chat.messages()` is a `Stream` of what the other side sends, which ends when it closes the socket. If the connection breaks before that, it fails with `Closed`, so that nobody takes what came for all there was. And `chat.send(message)` sends a `Text` or `Bytes`. Tasks can share a socket, but only one may go through its messages. The socket is closed when `body` returns, and with the server.
  - A message has at most 1 MiB. After 30 seconds without anything from the other side, it is asked whether it is still there, and after 30 more the messages fail with `Closed`. Both have a parameter. When the other side closed the socket, made a mistake, or is gone, a `body` that only sends would not notice: it has one second more, then the other side gets the answer to its end, and `send` fails with `Closed`. A page of another site is refused with 403 unless `origins` names its site, because the browser sends the cookies of the person. A request that asks for no web socket gets 426.
  - In a test, `socket.collected(given, body)` runs `body` with a socket that gives messages, and gives back what it sent.
- **[PRG-180]** **URLs:** `Url` of `std/net/urls` is the address of something on a server, read as the URL Standard of the browsers reads it. So `url.host()` is the server that a browser, the client of this library, and `curl` go to, and two texts for the same address are equal:
  ```ml
  let page = Url.parse("https://shop.example.com/books/?page=2")?
  assert(page.host() == "shop.example.com")
  assert("${page.join("../news")?}" == "https://shop.example.com/news")
  assert("${page.below(["a/b"])?}" == "https://shop.example.com/books/a%2Fb?page=2")
  ```
  - `parse` reads a whole URL, and `join` a link on the page of a URL. For `http`, `https`, `ws`, `wss`, and `ftp`, a `\` is a `/`, more than two of both may stand before the server, the usual port of the scheme is left out, and the server is read as `[PRG-181]` says. The steps `.` and `..` of a path are followed, also as `%2e`.
  - **What is refused** although a browser takes it, each with a `UrlError` that says why: a scheme without `://` after it, as in `https:a.example` (`NoScheme`); a user or a password before the server (`HasPassword`), because logs and messages would show them; a space, a line end, or another control character anywhere, which browsers leave out without a word (`BadCharacter`); and `file:`, which names no server (`NoHost`).
  - `scheme`, `host`, `port`, `path`, `query`, and `fragment` are the parts, the last three without `%` codes, and `origin` is the scheme, the server, and the port. The text of a `Url` keeps the `%` codes as they came.
  - `below` adds steps to the path. Each is one step, whatever is in it. An empty one, `.`, and `..` fail with `BadStep`, because every form in which they could be written leads elsewhere. `with_query` puts a query in place of the one that is there, and `urls.pairs(record)` makes one of a record.
  - `urls.encode(text)` writes each byte that is no letter of English, digit, `-`, `_`, `.`, or `~` as `%` and two digits, for one step of a path or one value of a query, and `urls.decode` reads it back; `encode_query` and `decode_query` do so for a query or a form, where `+` is a space. A `%` without two digits after it stays as it is, and bytes that are not UTF-8 become U+FFFD, both as in a browser.
- **[PRG-181]** **The server that a URL names:**
  - Its `%` codes are read, and capital letters of English become small ones. A name has no control character, no space, and none of ``#%/:<>?@[\]^|``, or the URL fails with `BadHost`.
  - If the last part of the name between dots is a number, all of it is an IPv4 address in the forms that `inet_aton` takes, so `http://0x7f.1`, `http://2130706433`, and `http://0177.0.0.1` are all `127.0.0.1`. One that is too large fails. An IPv6 address stands in brackets, and has its shortest form (RFC 5952). So a program that compares `host` with a list of servers or addresses sees the one that is asked.
  - **A name with letters outside of English** fails with `BadHost`. The form that it has in the network, such as `xn--bcher-kva.de`, is taken. Which letters are the same is in tables of 100 KB and more, which change with each Unicode, and a program that got them wrong would ask another server than the browser. Whoever has such a name from a person asks for the form `xn--`, which each registrar and browser shows.
  - For a scheme that browsers do not know, such as `redis://`, the server stays as it is written.
- **[PRG-182]** **Limits of connections:** `tcp.serve` has at most 10000 connections open at once (`most`, and 0 is a panic); more wait until one closes. So do they while the program has as many files open as the system allows, which a warning in the log says once a minute (`[PRG-299]`). A connection whose handler fails ends only itself. The entry `connection failed` with the level `Error` has the `client` and the `failure`, unless the other side went away. `connect` and `open` give up after 30 seconds (`within`). `read_line` fails with `TooLong` for a line of more than 64 KiB (`most_bytes`), whether its end has come or not, and with `NotText` for one that is not UTF-8. A line ends with `\n` or `\r\n`, which do not count, also if they come in two parts.
- **[PRG-183]** **Limits of a server:** Nobody outside can make a server keep more than this, or keep it for longer:

  | What | Limit | What happens |
  |---|---|---|
  | Open connections | 10000 (`most`) | More wait in the system until one closes. While somebody waits, nobody keeps a place without a request: the server closes the connection that has been idle for longest, one for each that waits, and also one that has said nothing in its first 5 seconds, and each answer of HTTP/1.1 ends its connection (`connection: close`). A warning in the log says so, at most once in a minute. It is the same if the system gives the program no more of them, as when it has as many files open as it may. One that closes while it waits takes no place |
  | A connection without a request | 620 seconds (`idle`), if the server has room | It is closed. It is more than what usual proxies and load balancers take, 60 seconds for most, 90 for Traefik, 120 for Caddy, and 600 for that of Google, so none of them meets a connection that was just closed. Envoy keeps one for an hour, unless its settings say less |
  | A body that the program did not read when its answer is sent | 30 seconds, and 5 without a byte | With HTTP/1.1, the server ends only its own side of the connection, and drops what still comes, so that the answer reaches a client that is still sending (RFC 9112, 9.6) |
  | The head of a request | 64 KiB, 100 headers | 431. A URL that is too long gets 414 if the whole head is there when the server looks at it, and else 431 as well |
  | A head that comes slowly | 10 seconds from its first byte | The connection is closed |
  | A body | 2 MiB (`Route.at_most`) | 413 (`[PRG-61]`). Until it is here whole, it takes no more memory than its bytes, and eight times that as an `Array[u8]` for its route |
  | A body that comes slowly | 10 seconds without a byte, or fewer than 240 bytes in a second after the first 10 | The client counts as one that went away. Time in which the program does not read does not count |
  | An answer that nobody takes | 60 seconds without a byte | The connection is closed. If other requests on a connection of HTTP/2 go on, only the request ends, as for a client that went away |
  | Requests at once on a connection of HTTP/2 | 100 | More wait |
  | A body that comes over HTTP/2 before the program reads it | 256 KiB for each request | The client waits with the rest, and not with those of its other requests |
  - A route has no limit of time of its own: `around.timeout` sets one (`[PRG-194]`).
  - The time that it takes to read a body, a form, a message, an event, or a URL grows with its size and not faster, however many small parts it is cut into.
- **[PRG-184]** **Requests that two programs read in two ways:** A proxy and a server that read the same bytes as different requests let somebody pass a check of the proxy. So a request of HTTP/1.1 never reaches the program, and its connection is closed, if it has no header `host`, two of them, or one that is not the name of a server, or if its path does not start with `/` (400); or if a body comes with a `transfer-encoding` other than `chunked` (501, or 400 if its last one is not `chunked`, because nobody knows then where the body ends). If a length and chunks come together, the chunks count, the program does not see the length, and the connection is closed after the answer. A method that `Method` does not have is 501. If the first line has a whole address, the server in it is the header `host` that the program sees.
- **[PRG-185]** **The same and parts of it:** `static.files(path, folder)` of `std/net/http/static` answers with the files of a folder, and reads them in parts. An empty `folder` is a panic when the route is made, because each path of a request would begin at the root of the machine. If the folder is not there, each 404 has that as its `cause`, for the log:
  - The path is split at `/` and each step has its `%` codes read. A step that is empty or starts with a dot, or has a `/`, a `\`, or a character U+0000, gives 404, and so does one that is a link, so nothing outside of the folder can be read. A path that ends with `/` is the file `index.html` there.
  - A file has `content-type` from its extension (`http.media_type`), `content-length`, `cache-control: no-cache`, `accept-ranges: bytes`, `last-modified`, and an `etag` from its size and time of change. A time before 2001 says nothing about a file: images (`[PKG-31]`) and packages that come out the same in each build give all files a fixed one, such as the start of 1970, so a new version can have the size and time of the old one. Such a file has no `last-modified`, and its `etag` comes from what is in it if it has at most 4 MiB. A larger one has no `etag`, so all of it is sent each time.
  - `if-none-match`, or without it `if-modified-since`, gives 304 without a body if the client has this version. Dates are read in the three forms of RFC 9110. `around.cached` does the same for other answers.
  - `range` for one part gives 206 with that part and `content-range`, or 416 if the file does not have it. Several parts, a range that cannot be read, and an `if-range` with another tag give all of the file.
- **[PRG-186]** **A client for one service:** `Client` has the address of a service and what every request to it needs:
  ```ml
  let shop = Client.new("https://shop.example.com/api").with_bearer(token)
  let book: Book = shop.get("/books/${urls.encode(id)}")?.read_json()?
  ```
  - `Client.new` takes `headers`, `within`, `most_bytes`, `follows_redirects`, `certificate`, `roots`, and `proxy`. No time `within` stands for a request without a limit: one of less than a millisecond, also none at all, is a millisecond. `with_header`, `with_bearer`, and `with_basic` add headers. `get`, `post`, `put`, `patch`, `delete`, and `send` take a path below the address and mean what `[PRG-16]` says.
  - **Its headers never leave its address.** A URL that is not below it fails with `BadUrl`, and so does a path with a step `.` or `..`, also as `%2E` or after a `\`: it can come from a text from outside, as in `shop.delete("/users/${name}")`. In a page, the address can be empty, and then a path that begins with `//` fails as well, because it names another server. If the address has a query or a fragment, only the address itself can be asked, because a path after it would be a part of that. An answer that points to another server is followed without them (`[PRG-16]`).
  - **Connections are used again.** The native target keeps up to 32 idle connections of HTTP/1.1 for each server, and those of HTTP/2, for 50 seconds. A connection of HTTP/2 carries as many requests at once as its server allows, and one more begins another connection, so that answers which stay open, such as events, or which the program does not read yet hold up no other request. If a request over HTTP/2 was given up, as when its time was over, and nothing came on its connection for a second, the connection counts as dead and gets no new request. Requests to `https` that come at the same time wait for the connection that is being made for the first of them, and share it if the server speaks HTTP/2, so that a burst does not open one for each. If that takes longer than half a second, another one is tried as well. A request that follows an answer waits up to 20 ms for the connection of that answer, so that a program that asks one thing after the other uses one connection. A request that must not be sent twice takes no connection that was idle for more than 4 seconds, because the server may close it in the same moment. If the server says how long it waits, as in `keep-alive: timeout=5`, the connection is used until one second before that, whatever the request. A request over HTTP/2 that the server says it did not begin (RFC 9113, 8.7), as when it takes no more of them on this connection, goes on a new one, whatever it asks for. If the server answers before it has the whole body, and closes the connection, as with 413, the client gives that answer. A `Get`, `Head`, `Options`, `Put`, or `Delete` whose kept connection turns out to be closed is sent once more on a new one.
  - A server with several addresses is asked at the next one as well after 250 ms (RFC 8305).
  - The head of an answer has at most 16 KiB and 1000 headers, as with Node. A larger one fails, and the other requests on its connection go on.
  - **A name server that does not answer** holds up only who needs it, and neither files nor databases, also not when a thousand requests wait for it: at most 128 names are looked up at a time, and all who ask for the same name wait for one answer. This is so for `[PRG-17]` and Postgres as well. The failure says whether the name is unknown or nobody knows.
  - Whether another try helps, `CanRetry` says (`[PRG-152]`), so `async.retry { shop.get("/books")? }` waits as long as `retry-after` asks, and never sends a `Post` twice that the server may have done.
- **[PRG-187]** **Certificates and proxies of a client** (native target):
  - `certificate: Some(Tls { certificate, key })` is shown to a service that asks for one. The files are read again for each request, so new ones are used at once. `roots` is a PEM file with the roots that the certificate of the service has to lead to, in place of those of the system. Nothing turns the check of certificates off.
  - `proxy` is the address of a proxy, as in `http://ada:secret@proxy.example.com:3128`. Without it, the variables `https_proxy`, `http_proxy`, `all_proxy`, and `no_proxy` count, as for `curl`; `HTTP_PROXY` does not, because a server that starts a program for each request puts a header of the client there. This machine is always asked without a proxy. A request to `http` goes to the proxy with its whole URL, and for `https` the proxy is asked for a connection to the server, so it sees only its name. gRPC goes through the same proxies. `Debug` of a `Client` does not show the proxy.
- **[PRG-188]** **Services without a network:**
  - `http.answer(routes, request)` gives the answer of the routes to a request. A failure of the route goes on as an `HttpError` with the problem `Failed` or `Away`. For routes with `HttpStream`, `http.without_server` goes around it. Around a real server it is a mistake, and an answer in parts panics.
  - `http.answered(answer, body)` runs `body` with each of its requests answered by the function `answer`, as in `with http.answered(fn(request) http.answer(routes(), request)?)`. If `answer` fails with an `HttpError`, the request fails with it, as if the network did. `Away` is an answer with status 503, and `Failed` and every other failure one with 500. An address or a header that a client refuses fails here too, `url` has the `%` codes with which a server gets it, a header or a status that no server can send gives the answer with status 500 that a server sends then, and an answer to `Head` or with status 204, 205, or 304 has no body. Answers in parts and uploads work as with a server. An answer that points elsewhere is not followed.
  - With a network: `http.served(serve, body)` runs `body` with the URL of the server that the function `serve` starts, at a free port of this machine, whatever address `serve` names, and stops it then. `tcp.served` and `tcp.answered` are the same for `[PRG-17]`, the second one in memory.
- **[PRG-189]** **The address of a person behind proxies:** `request.client_address()` is the address of the other side of the connection, without its port. Behind a proxy that is the proxy, so `serve` takes `proxies`, as addresses or ranges such as `10.0.0.0/8`. The header `x-forwarded-for` counts only from them: going from the last address in it to the first one, the person is the first that is not one of the `proxies`. Everybody else can write anything there. An address of IPv4 in the form `::ffff:192.0.2.7`, as a server or a proxy for both kinds gets it, is given as `192.0.2.7`. A text that is no address of `proxies` is a failure of `serve`.
- **[PRG-190]** **The end of a web socket:** The other side hears 1000 when `body` returns, or the code that it closed with itself, and 1001 if `body` was stopped, as when the program ends. A frame that breaks the rules is closed with 1002: one with bits that nobody agreed on, a wrong mask, a length with more bytes than it needs, parts of messages that are mixed, or a code that nobody may send. A text or a reason that is not UTF-8 is closed with 1007, and a message that is too large with 1009. The program gets `Wrong` or `TooLarge`.
- **[PRG-191]** **The end of a server:** When the system asks the program to stop (`[PRG-05]`), its servers take no more connections, and their addresses are free. The requests that run have up to 10 seconds to end (`ends_within`), and the program does all that it did before meanwhile, so they get their answers whole. A connection that had no request for 400 milliseconds is closed after 100 milliseconds, and a client of HTTP/2 hears first that no more requests are taken. One whose last answer was sent less than 400 milliseconds ago has the rest of this time for its next request, because it can be on its way: a proxy keeps its connections and sends no `POST` a second time. A connection that the system took before the stop is no exception: one that waits for its turn is still served, and one that began less than 400 milliseconds ago has the rest of this time for TLS and its first request. Each of these answers says that the connection ends (`connection: close`). Its client would otherwise wait for nothing and not know whether its request was read. The address is free before any connection ends. Then `main` is stopped, and what still runs is cancelled with it. If this takes longer than half a second, each server says for how many `connections` it waits, in an entry with the level `Info`. Web sockets and events over time (`[PRG-63]`) have no end of their own, so they are cancelled at once: their clients connect again, and find a server that is still there. If the system gave the program a socket in the variable `NOTIFY_SOCKET`, as systemd does for a unit with `Type=notify`, the program says there that it is ready when its first server of HTTP or gRPC listens, and that it stops when it was asked to.
- **[PRG-192]** **Secrets in headers:** `Debug` shows `***` in place of the value of a header that can carry a secret, so that no log and no failed test has one: `authorization`, `cookie`, `set-cookie`, and every name with a word such as `token`, `secret`, `key`, `auth`, `session`, or `signature` in it. So it does in a `Request`, a `Response`, a `Client`, and an `HttpError`. `Debug` of an `HttpError` and of a `Response`, and the message of an `HttpError`, show `***` in place of a name and a password before the server of its URL, which is refused (`[PRG-180]`), also if the password has a `/`, a `?`, or a `#` that is not written as a `%` code. No failure of a connection, a database, Redis, Kafka, storage, or a call shows a password of an address either, and no span and no entry of a log that the library writes. The value of a `Cookie` is `***` as well.
- **[PRG-193]** **How a service is:** `http.health(check)` are two routes for a load balancer or Kubernetes. `/health/live` is 200 as long as the service answers. `/health/ready` is 200 if `check` returns and 503 if it fails, and says nothing about why. Neither is kept by a cache.
- **[PRG-194]** **What goes around routes:** `std/net/http/around` has what is often put around routes (`[PRG-61]`), each to be written with `with`:
  - `cors` lets pages of other sites read the answers, and answers the question of browsers before a request. The sites that a program names, here and as `origins` elsewhere, can have a `/` at the end, capital letters, or the usual port, which a browser leaves out. `same_site` refuses with 403 a change that a page of another site asks for. `secure_headers` sets `x-content-type-options`, `x-frame-options`, and `referrer-policy`. `basic_auth` asks for a name and a password with 401.
  - `timeout` answers with 503 and cancels the route after a time. `rate_limit` refuses with 429 and `retry-after` what a `Rate` (`[PRG-153]`) does not allow.
  - `cached` sets `cache-control` and an `etag` for an answer to `Get` with status 200, and answers 304 if the client has it. An answer to a request with a cookie or `authorization`, or one that sets a cookie, is `private`. Each has `vary: cookie, authorization`, so that a cache which many use does not give the answer for a visitor to somebody who is signed in.
  - **Smaller answers:** `compressed` packs an answer with the form that the header `accept-encoding` of the request prefers, of `br`, `gzip`, and `zstd` in this order when it likes them the same, because the `zstd` of the library gives the most bytes (`[PRG-73]`). It packs text (`text/*`, JSON, XML, scripts, and WebAssembly) from 1 KiB to 4 MiB that is not packed yet and does not have `cache-control: no-transform`, and an answer in parts only if its `content-length` is known, as for `static.files`; what comes over time is not held up. The answer has `vary: accept-encoding`, no ranges, and an `etag` that starts with `W/`. How long a packed answer is can tell a page of another site what secret is in it. So an answer to a request with a cookie, or with an `authorization` other than `Bearer`, is packed only if `sec-fetch-site` is `same-origin` or `none`. It keeps the whole answer in memory to pack it (`[PRG-73]`).
  - Headers that something around a route adds are also in an answer in parts, whose headers are sent before the route returns. So are they in the answers to a refusal of what stands inside of it, and to a route that fails, panics, or is stopped by `timeout`, but for `set-cookie`: without those of `cors`, a page of another site could not see the status. Those that the answer has already stay, except that `vary` and `set-cookie` are added to them.

## 6. Calls Between Programs
- **[PRG-20]** **An API is an effect:** When two programs talk to each other, as a page and its service do, a package that both depend on declares what one can ask of the other as an effect. The caller performs it, and the service handles it with its real code. `std/net/remote` carries each operation from one to the other over HTTP with JSON. Next to the effect, the package declares five things, which turn the operations into data and back. `deriving (Remote)` after the effect writes four of them, and a person writes the fifth, `api`:
  ```ml
  import std/net/remote (Api)

  pub effect Notes {
    fn list(query: String) -> Array[NoteView]
    fn add(input: NoteInput) -> NoteView does Fail[NoteProblem]
  } deriving (Remote)

  pub fn api() -> Api { Api { path: "/api/notes", version: "1" } }
  ```
  `deriving (Remote)` is the same as writing these declarations next to the effect, where `CallProblem` is that of `std/net/remote`, and `Answer` and `Call` those of `std/net/remote/calling`, which has what written code calls and what a program needs that sends calls itself:
  <!-- with
import std/encoding (Codec)
-->
```ml
  pub type NotesCall =
    | List { query: String }
    | Add { input: NoteInput }
    deriving (Eq, Debug, Codec(tag: "type", unknown: Ignored))

  impl Call for NotesCall {}

  pub fn through[T, E](
    send: fn(NotesCall) -> Answer does (Fail[CallProblem], E),
    body: fn() -> T does (Notes, E),
  ) -> T does Fail[CallProblem], E {
    handle body() {
      Notes.list(query) => resume(calling.value(send(NotesCall.List { query })?)?)
      Notes.add(input) => resume(calling.outcome(send(NotesCall.Add { input })?)?)
    }
  }

  pub fn serve(call: NotesCall) -> Answer does Notes {
    match call {
      NotesCall.List { query } => calling.reply(Notes.list(query))
      NotesCall.Add { input } => calling.reply_failing(fn() Notes.add(input)?)
    }
  }
  ```
  - What `deriving (Remote)` writes differs from this text in three ways only. Its functions are named after the effect, as `Notes.through` and `Notes.serve`, and are called so, so that two effects of a module can both have them. In its code, `remote`, `calling`, `http`, and `async` are always `std/net/remote`, `std/net/remote/calling`, `std/net/http`, and `std/async`, which the module need not import. And its declarations are public when the effect is, and private when it is not. A package MAY write the five declarations by hand instead; the program is the same.
  - The trait `Call` has two functions, which are `false` unless an implementation says otherwise. `gives_stream(self) -> Bool` tells `calling.answer` which calls give a `Stream` (`[PRG-24]`), before the code of the service runs. `reads(operation: String) -> Bool` says whether the operation with this name on the way only reads (`[PRG-21]`).
  - The type of the calls is called like the effect with `Call` after it. It has one variant for each operation, with the name of the operation in upper camel case, as `AddMany` for `add_many`, and its parameters as fields with their names. Every type of a parameter, a result, and a failure implements `Encode` and `Decode` (`[TYP-39]`), so functions and `local` values cannot be sent. Every type of a parameter implements `Eq` and `Debug` as well, which the type of the calls derives, so that a test can compare calls. The type of the calls takes no notice of other names (`[TYP-103]`), so that an older service answers a newer caller that sends one argument more. The types of the parameters and results say it themselves where the two programs are not updated together. The effect and its operations have no type parameters.
  - **What cannot be derived:** Each of these is an error at the effect or at the operation, which says what to do instead: the effect has type parameters or no operations; an operation has type parameters, a `local` parameter, one whose type is a function, or one called `type`, which is the `tag` of the type of the calls (`[TYP-102]`), effects other than one `Fail[X]`, or the name of a function that `deriving (Remote)` writes: `through`, `serve`, `at`, `route`, `answered`, `exchange`, or `listen`; two operations give the same variant; a type of a parameter, a result, or a failure does not implement a trait that it needs, which is one error for each trait. Another declaration called like the type of the calls is an error as two declarations with one name are. The code that `deriving (Remote)` writes names every variant with its type, as in `NotesCall.Stats`, so a variant may have the name of another type of the module, such as a record `Stats`.
  - `Api` says where the service answers the calls, and which version of the effect both sides were built with. The version is changed with every change of the effect or of its types that an older caller cannot use. `deriving (Remote)` does not write it: a person decides when it changes, and `asterion api check` says which changes need another one (`[PRG-26]`).
  - `through` is a handler function (`[PRG-09]`). Each clause makes the call of its operation with `send`, and reads the answer with `calling.value`, or with `calling.outcome` for an operation that can fail (`[EFF-44]`). `serve` performs the operation of a call, and gives its result with `calling.reply`, or with `calling.reply_failing` for an operation that can fail. `[EFF-39]` and the check of `match` make sure that neither forgets an operation.
  - A failure that the operation declares reaches the caller as the failure of that one call, as it would without a network. A problem on the way, such as a service that cannot be reached, is a `CallProblem`, which `through` raises: it ends the code under `through`, and the operation that was called does not get it. `CallProblem` is the same type for every API: `Unreachable { address, reason, repeatable }`, of which `Display` shows only the reason, because a person reads it, and `problem.cause()` the address as well, for the log of a service, and whose `repeatable` says whether the call can be made again without being done twice, `OtherVersion { caller, service }`, `SignedOut` when the operation is only for people who are signed in, `Denied(reason)`, `Invalid(mistakes)` when the functions that check opaque types (`[MOD-21]`) refused values of the arguments, `Refused { status, message }` when the service did not accept the call for another reason or failed while it answered it, and `Unreadable(reason)` for an answer that is not the result of the operation. Each of the `mistakes` is a `Mistake` of `std/encoding`: its `path` is the place of the value as `[TYP-56]` gives it, starting with the name of the parameter, as `["input", "title"]`, and its `problem` is the text of the error of the function, so that a page can show all of them at once, each beside the field that holds the value, also when the page did not check the value itself, or checked it with an older function than the service. It implements `Display`.
  - The `send` of `through` decides how a call travels. `calling.send(api, address, call)` sends it over HTTP (`[PRG-21]`), and `calling.send_within(api, address, within, call)` as well, waiting at most `within` for the answer; a service that does not answer in time is `Unreachable`, and for an operation that gives a stream (`[PRG-24]`) the limit is for the start of the answer. `fn(call) serve(call)` gives it to the handler of the service in the same process, with each call encoded and decoded on the way. And without `through`, the code of the caller runs against the handler of the service directly, as in a test.
  - **One phrase for each side:** Next to a function `fn api() -> Api` of the module of the effect, the one that `asterion api describe` reads (`[PRG-25]`), `deriving (Remote)` writes five more functions. Each is the long form above with `api()` and the handlers of the effect filled in, so that a program says in one phrase that an effect is answered by a service at an address, or that a server answers its own effect:
    ```ml
    pub fn at[T, E](
      address: String,
      body: fn() -> T does (Notes, E),
    ) -> T does Http, Async, Fail[CallProblem], E {
      Notes.through(fn(call) calling.send_within(api(), address, calling.waiting_time(), call)?, body)?
    }

    pub fn route[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
      code: kept fn(fn() -> Answer does Notes) -> Answer
        does (Caller, Http, HttpStream, Async, Fail[Refusal], Fail[X], Fail[Y], Fail[Z], E),
      origins: Array[String] = [],
      most_bytes: usize = 1048576,
    ) -> Route[(Http, HttpStream, Async, E)] {
      let serve = fn(call) code(fn() Notes.serve(call))?
      remote.route(api(), serve, origins: origins, most_bytes: most_bytes)
    }

    pub fn answered[T, E](
      code: fn(fn() -> Answer does Notes) -> Answer does (Caller, E),
      body: fn() -> T does (Http, E),
    ) -> T does Async, E {
      remote.answered(api(), fn(call) code(fn() Notes.serve(call)), body)
    }

    pub fn exchange[T, X, Msg](
      body: kept fn() -> T does (Notes, Fail[X]),
      message: kept fn(Result[T, Problem[X]]) -> Msg,
    ) -> (Request, fn(Result[Response, HttpError]) -> Msg) {
      calling.exchange(api(), Notes.through, body, message)
    }

    pub fn listen[T, Msg](
      body: kept fn() -> Feed[T] does Notes,
      message: kept fn(Heard[T]) -> Msg,
    ) -> (Request, fn(Event) -> Msg) {
      calling.listen(api(), Notes.through, body, message)
    }
    ```
    - `Notes.at(address) { body }` runs `body` with each operation sent to the service at `address` over HTTP, and waits at most `calling.waiting_time()`, 30 seconds, for each answer. A program that wants another limit writes the long form with `calling.send_within`.
    - `Notes.route(code)` is the route of a server (`[PRG-61]`) that answers the calls of `api()`, each operation done under `code`, the handler of the service: `http.serve(address, [Notes.route(serving), ..])`. The handler is passed as a value. One that is around the whole server, because it keeps what the service knows, is given as `fn(call) call()`. If the handler fails in a way of its own, that is a failure of the route (`[PRG-18]`): it SHALL end only this call, with 503 or 500, and the caller gets `Refused` with a text that says nothing about why. `origins` and `most_bytes` are as in `[PRG-21]` and `[PRG-22]`.
    - `Notes.answered(code) { body }` answers `Http` in `body` with `code` in the same process, each call made to JSON and back (`[PRG-24]`), so that a test runs a caller against the real service.
    - `exchange` and `listen` are for a page (`[PRG-23]`, `[PRG-24]`). `listen` is written also for an API without a stream, so that all five are there whenever `api` is.
    - Without such a function, the five are not written, and a use of one, as `Notes.at`, is an error that says to declare `api` in the module of the effect. The long form stays the same program, for an API whose `api` is elsewhere, and for a call that needs something that the short forms do not say. Two effects of one module have the same `api`, and so the same path, and a server takes only one of them (`[PRG-61]`): each effect that a server answers with `route` has a module of its own.
    - **A service that calls another service** puts `at` around the code of one request, and not around `http.serve`: a problem on the way then ends that one request, and the service goes on. Around `http.serve`, it would end the server. `calling.unavailable(api, request, problem)` answers such a request with status 503 and `{"problem": "<text>"}`, which `read` gives to the caller as `Refused { status: 503, message }`, and with the headers `api-version` and `request-id` that every other answer of `api` to `request` has (`[PRG-21]`). The text has no address; the cause of the answer has the one of the other service:
      ```ml
      let routes = [Orders.route(orders)] |> Route.around(_, fn(request, next) {
        let answered = Stock.at(stock_url()) { next()? }
        match answered {
          Ok(response) => response
          Err(problem) => calling.unavailable(orders_api.api(), request, problem)
        }
      })
      ```

  | Function | Type |
  |---|---|
  | `reply[T: Encode]` | `fn(T) -> Answer` |
  | `reply_failing[T: Encode, X: Encode, E]` | `fn(fn() -> T does (Fail[X], E)) -> Answer does E` |
  | `value[T: Decode]` | `fn(Answer) -> T does Fail[CallProblem]` |
  | `outcome[T: Decode, X: Decode]` | `fn(Answer) -> Result[T, X] does Fail[CallProblem]` |
  | `send[C: Encode + Call]` | `fn(Api, String, C) -> Answer does (Http, Fail[CallProblem])` |
  | `send_within[C: Encode + Call]` | `fn(Api, String, Duration, C) -> Answer does (Http, Async, Fail[CallProblem])` |
  | `waiting_time` | `fn() -> Duration`: 30 seconds |
  | `unavailable` | `fn(Api, Request, CallProblem) -> Response`: status 503 with the text of the problem, and the headers of `[PRG-21]` |
  | `service[T, E]` | `fn(fn(Request) -> Response does E, fn() -> T does (Http, E)) -> T does E`: answers every request of `Http` in the body with the function, in the same process, as a test of a caller against the real service does |

- **[PRG-21]** **Calls over HTTP:** A call is a request `POST <address><path>/<operation>`, with the name of the operation in lower case with `_` between its words, and the arguments as a JSON object by the names of the parameters, `{}` for none. The request has the headers `content-type: application/json` and `api-version` with the version of the `Api`. So a call can be written by hand:
  ```sh
  curl -X POST http://127.0.0.1:8083/api/notes/add -d '{"input":{"title":"Tea","text":""}}'
  ```
  - **Operations that only read:** The names in `( )` after `Remote` are the operations that only read, which neither change what the service keeps nor do anything else that a second call would do again: `} deriving (Remote(list, stats))`. Each name is an operation of the effect, once; another name is an error at it. Such a call is a request `GET <address><path>/<operation>`, with each argument in the query by the name of its parameter, as its JSON with `%` codes, and no query for none: `GET /api/notes/list?query=%22tea%22`. So a link, a browser, and a proxy can send it again without changing anything, and it can be written by hand as `curl 'http://127.0.0.1:8083/api/notes/list?query=%22tea%22'`. A call whose URL would have more than 8,000 bytes is sent with `POST`, as servers refuse longer ones. The code that `deriving (Remote)` writes implements `reads` of `Call` with the names: `fn reads(operation: String) -> Bool { operation == "list" || operation == "stats" }`. An operation that gives a stream (`[PRG-24]`) MAY be named; it is not a read without its name.
  A `/` at the end of the path of the `Api` or of the address changes nothing. `calling.answer(api, request, serve)` answers a request whose path starts with the path of `api`, and gives `None` for another one, which the service can then answer in another way. A body has at most `most_bytes`, 1 MiB (1,048,576 bytes) unless the call says another. `remote.route(api, serve)` is the same as a route of a server (`[PRG-61]`), and also sends the values of a feed (`[PRG-24]`). It reads the call, runs `serve` with it, and answers:

  | Status | When | Body |
  |---|---|---|
  | 200 | The operation gave a result | Its JSON |
  | 422 | The operation failed with the failure that it declares | The JSON of the failure |
  | 400 | The body is not a JSON object with the arguments of the operation | `{"problem": "<why>"}`, and when only functions that check opaque types refused values, also `"invalid": [{"at": [...], "reason": "<why>"}, ...]` with each of them |
  | 401 | `serve` found nobody signed in (`[PRG-22]`) | `{"problem": "nobody is signed in"}` |
  | 403 | `serve` denied the call (`[PRG-22]`) | `{"problem": "<reason>"}` |
  | The one of the refusal | `serve` refused the call (`[PRG-22]`) | `{"problem": "<message>"}` |
  | 404 | There is no operation with this name; a name that is not in lower case, such as `Small`, names none | `{"problem": "<why>"}` |
  | 405 | The method is not `POST`, or for an operation that only reads, neither `GET` nor `POST`; the header `allow` names the methods | `{"problem": "<why>"}` |
  | 409 | The request has an `api-version` that is not the version of the service | `{"problem": "<why>"}` |
  | 413 | The body is larger than its limit, 1 MiB unless `most_bytes` says another | `{"problem": "<why>"}` |
  | 415 | A browser sent a call with a body whose media type is not `application/json` | `{"problem": "<why>"}` |

  - Every answer has the header `api-version` with the version of the service. A request without the header, as from `curl`, is not checked. The version is checked before the method, so an older caller that sends `GET` for an operation that no longer only reads gets 409. The code of the service runs only for a call that could be read.
  - `answer` takes every operation with `POST`, and an operation that only reads with `GET` as well, with the same answers. A `GET` of another operation is 405, so neither a link nor a browser that loads a page ahead ever changes anything. In the query, `+` is a space, and a value that is not JSON is 400, as is an argument that is there twice. An answer to a `GET` has the header `cache-control: no-store`, so that no copy of it is kept on the way: a page that puts an answer together with the changes of a stream (`[PRG-24]`) needs the newest one.
  - **Request IDs:** A request MAY have the header `request-id`, as each request of a page has (`[PRG-23]`). An answer that is not a stream has the same header with the same value, if it has 1 to 64 characters, each a letter of English, a digit, `-`, or `_`, so that a log can show it as it is; `calling.request_id(message)` gives it then. `calling.operation_of(api, request)` gives the name of the operation in the path of a call of `api`, whether or not the service has one, so that the log of a service names each call without reading paths:
    ```text
    GET /api/notes/list 200 1ms list request 9a192a3e668c5079
    ```
  - `calling.request(api, address, call)` makes the request for a call, and `calling.read(api, response)` reads the response of the service: 200 and 422 give the `Answer`, a failed request gives `Unreachable`, whose `repeatable` says what `can_retry` of the `HttpError` does, and is true for an operation that only reads, 409 with another version in the header gives `OtherVersion`, 401 gives `SignedOut`, 403 gives `Denied`, 400 with `invalid` gives `Invalid` with its `at` and `reason`, a body of 200 or 422 that is not JSON gives `Unreadable`, and any other status gives `Refused` with the text of `problem`, or `the service answered <status>` without one; the text of such a `Refused` (its `Display`) then names the status once. `problem` keeps the whole text with the place, as in `"order.items[0].quantity: the quantity must be 1 to 99"`, so that a caller that does not know `invalid` reads the same `Refused` as before. `calling.send` is both, around `http.send`. `calling.call_of(api, request)` gives the call of a request, if the service would accept it, as a test compares it.

- **[PRG-22]** **Who calls:** The effect of an API says nothing about HTTP. `calling.answer` handles the effect `Caller` of `std/net/remote` around `serve` for each request, so the code of the service can ask who calls:
  ```ml
  pub effect Caller {
    fn request() -> Request
    fn sign_in() -> Never
    fn deny(reason: String) -> Never
    fn refuse(refusal: Refusal) -> Never
  }
  ```
  `request` gives the request of the call, so that `Caller.request().header("authorization")` and `Caller.request().cookie("session")` are those of `[PRG-16]`. `sign_in` ends the call because nobody is signed in: the caller gets status 401, which `read` gives as `SignedOut`, so that a page can ask the person to sign in. `deny` ends it because this caller may not make it: the caller gets status 403 with the reason, which `read` gives as `Denied(reason)`. `refuse` ends it with the status, the message, and the headers of a `Refusal` (`[PRG-61]`), for a service that cannot answer now, as when its database is away: the caller gets `Refused { status, message }`, and the cause of the refusal is only in the log of the service. A refusal with status 422, which stands for a failure that the operation declares, gets 400. A handler of the API that uses `Caller` is installed for each call, as in `Notes.route(signed_in)` (`[PRG-20]`), so that the clauses of its operations reach the `Caller` of that request.
  - **Calls of other sites:** A call that changes something is refused with status 403 before its code runs when `sec-fetch-site` is there and is neither `same-origin` nor `none`, or when `origin` is there and its host and port are not those of `host`. A call with a body that a browser sends must have the media type `application/json`, or it is refused with status 415. A program without a browser sends none of these headers and still works. A service that wants calls from other origins names them in code, as in `Notes.route(serving, origins: ["https://app.example.com"])`.

- **[PRG-23]** **A call as a value:** A page that keeps what it sends as values, so that a test can compare them, needs the request of a call and the function that reads its response. `calling.exchange` makes both from the code of one call, and `Notes.exchange` (`[PRG-20]`) is it for one API. In a page (`[PRG-204]`), `ask` sends the request and waits for what the function gives:
  ```ml
  let added = ask(Notes.exchange) { Notes.add(draft)? }?
  ```
  ```ml
  pub type Problem[X] =
    | OnTheWay(CallProblem)
    | Failed(X)
    deriving (Eq, Debug)
  ```
  ```ml
  fn exchange[C: Encode, T, X, R, Msg](
    api: Api,
    through: kept fn(
      fn(C) -> Answer does (Fail[CallProblem], Fail[Sent[C]]),
      fn() -> Result[T, X] does R,
    ) -> Result[T, X] does (Fail[CallProblem], Fail[Sent[C]]),
    body: kept fn() -> T does (Fail[X], R),
    message: kept fn(Result[T, Problem[X]]) -> Msg,
  ) -> (Request, fn(Result[Response, HttpError]) -> Msg)
  ```
  - `exchange` runs `body` under `through` until its first call, which it stops; that call becomes the request, with the address of the page. `answer` reads the response, and runs `body` once more, with the answer as the result of the call. `body` is therefore a function without other effects that makes one call.
  - The message gets one `Result`: the result of the operation, or a `Problem[X]` of `std/net/remote`, which is `OnTheWay` with a `CallProblem`, or `Failed` with the failure that the operation declares, as `Fail[X]` of the operation names it. `OnTheWay` is everything that kept the call itself from working, so a value that the check of the service refused is `OnTheWay(Invalid(mistakes))` too, and a page that knows the place shows the reason beside the field. `exchange` catches that failure itself, so the body passes it on with `?`. For an operation that declares no failure, `X` is `Never` (`[TYP-41]`), and the type of the message says `Problem[Never]`. `Problem[X]` implements `Display` when `X` does, with the text of its part.
  - A body that makes no call is a panic. If it makes a second call, the message gets `OnTheWay(Unreadable(reason))`.
  - A test compares `calling.call_of(api, request)` with the call that it expects, and gives `answer` a response that it made itself, without sending anything.
  - **A time limit:** A page of `std/web/page` waits at most 30 seconds for the whole answer to a request. Then the request is stopped, and the function gets an `HttpError` with the text `no answer within 30s`, which `read` gives as `Unreachable`, as for a service that cannot be reached: so a service that takes the connection and never answers does not leave the page waiting. A stream (`[PRG-24]`) has no time limit, because it is open as long as the page listens. Code that is not a page and waits, with `Async`, uses `at`, which waits at most `calling.waiting_time()` for each answer, or the long form with `calling.send_within` for another limit (`[PRG-20]`).
  - **Request IDs:** In a browser, each request of a page, and each request that opens a stream, gets the header `request-id` with 16 random hex digits when it is sent, which `answer` sends back and the log of a service shows (`[PRG-21]`). The text of a request that took too long names it, as in `no answer within 30s, request 9a192a3e668c5079`, so that a person who reports what the page shows gives what finds the call in the log. The pages of a test (`[PRG-213]`) add none, so a test sees the same requests in every run. The console of the browser gets the whole text of each request without an answer, with its address.
  - **No call is sent again by itself.** A page that wants to try a read again after `OnTheWay` asks for its data again with `reload`. A call that changes something is not sent again by the page, because a call without an answer may have been done by the service: the page shows the problem, and a person decides.

- **[PRG-24]** **Values over time:** An operation of an API MAY give many values over time instead of one, as for a list that a page keeps live while the service changes it. Its result is then a `Feed[T]` of `std/net/remote`. The service sends each value when it has it, and the caller reads the values as they come, all in one long response:
  ```ml
  import std/net/remote (Api, Feed)

  pub effect Notes {
    fn list(query: String) -> Array[NoteView]
    fn changes() -> Feed[Change]
  } deriving (Remote)
  ```
  For such an operation, the `through` and the `serve` of `[PRG-20]` read the answer with `calling.feed` and give it with `calling.reply_feed`, and the implementation of `Call` says that its calls give a stream. `deriving (Remote)` is the same as writing:
  <!-- with
import std/encoding (Codec)
-->
```ml
  pub type NotesCall =
    | List { query: String }
    | Changes
    deriving (Eq, Debug, Codec(tag: "type", unknown: Ignored))

  impl Call for NotesCall {
    fn gives_stream(local self) -> Bool {
      match self {
        NotesCall.List { query: _ } => false
        NotesCall.Changes => true
      }
    }
  }

  pub fn through[T, E](
    send: fn(NotesCall) -> Answer does (Fail[CallProblem], E),
    body: fn() -> T does (Notes, E),
  ) -> T does Fail[CallProblem], E {
    handle body() {
      Notes.list(query) => resume(calling.value(send(NotesCall.List { query })?)?)
      Notes.changes() => resume(calling.feed(send(NotesCall.Changes)?)?)
    }
  }

  pub fn serve(call: NotesCall) -> Answer does Notes {
    match call {
      NotesCall.List { query } => calling.reply(Notes.list(query))
      NotesCall.Changes => calling.reply_feed(Notes.changes())
    }
  }
  ```

  | Function | Type |
  |---|---|
  | `Feed.new[T]` | `fn(Stream[T, Async]) -> Feed[T]` |
  | `values[T]` | `fn(Feed[T]) -> Stream[T, (Http, Async, Fail[CallProblem])]` |
  | `reply_feed[T: Encode]` | `fn(Feed[T]) -> Answer` |
  | `feed[T: Decode]` | `fn(Answer) -> Feed[T] does Fail[CallProblem]` |
  | `follow[E]` | `fn(Request, fn(Event) -> Unit does E) -> Unit does (Http, E)` |
  | `answered[C: Decode, T, E]` | `fn(Api, fn(C) -> Answer does (Caller, E), fn() -> T does (Http, E)) -> T does (Async, E)` |
  | `live[C]` | `fn() -> Live[C]` |
  | `changed[C]` | `fn(Live[C], Versioned[C]) -> (Live[C], Array[C])` |
  | `loaded[C]` | `fn(Live[C], u64) -> (Live[C], Load[C])` |
  | `misses[C]` | `fn(Live[C]) -> Bool` |
  | `is_current[C]` | `fn(Live[C], u64) -> Bool` |

  ```ml
  // The service: each caller gets a channel of its own.
  fn serving[T, E](changes: Publisher[Change], body: fn() -> T does (Notes, E)) -> T does Async, E {
    handle body() {
      Notes.list(query) => resume(listed(query))
      Notes.changes() => resume(Feed.new(changes.subscribe(16).stream()))
    }
  }

  // A caller that is not a page.
  for change in Notes.changes().values()? { show(change) }
  ```
  - The handler of the operation gives a feed of a stream (`[PRG-120]`), often of a channel that is the subscription to a `Publisher` (`[EFF-48]`): the values that tasks put into the channel, in their order, until it is closed and empty. When the caller goes away, the service closes the stream. That closes the channel, so a task that sends into it gets `Closed`, and a subscription ends.
  - On the way, the call is a request as in `[PRG-21]`. If the service takes it, the answer has status 200, the headers `content-type: text/event-stream`, `cache-control: no-cache`, and `api-version`, and a body that goes on as long as the stream: each value is an event, a line `data: ` with its JSON and an empty line. So `curl -N` and the tools of a browser show the values as they come, and a proxy knows not to wait for the end of the body. Where no value came for 15 seconds, the service sends a comment, a line `:` and an empty line, so that a proxy does not close the connection as idle, and so that writing it shows that a caller went away without closing the connection. The end of the body ends the stream. The caller reads what has arrived of the body, however it is cut into parts on the way; a line may end with `\r\n`, and a last event whose lines end is a value also without its empty line. A body that ends in the middle of a line cannot be read, since the service did not end the stream between events. An event whose data has more than 1 MiB (1,048,576 bytes) cannot be read, so that a service that never ends a line cannot fill the memory of its caller. A call that the service does not take, as with a wrong version or `deny` (`[PRG-22]`), is answered as in `[PRG-21]`, with a whole body.
  - `remote.route` sends the values of a feed as they come. `calling.answer` cannot, because it has no `HttpStream`, and answers the call of an operation that gives a stream with status 501, which `read` gives as `Refused`. `calling.answer_in_parts` is `answer` for a server that has one function for all requests, and sends them as well. `answer` finds such a call with `Call`, before `serve` runs, so the code of the service does not run for it, and nothing subscribes.
  - `calling.send` gives `Values` with the stream as soon as an answer opens one, without waiting for its body. `feed.values()` gives them as a stream, which ends once the service has ended it. Those of another service come once: `next` gives the stream that goes on, and a second loop after the end is a panic. Reading a value raises `Unreachable` when the connection breaks, and `Unreadable` for an event that is not a value of the feed, is longer than 1 MiB, or is cut by the end of the body. When the loop ends before that, the service sees the caller go away (`[EXP-61]`). Through `fn(call) serve(call)` in the same process, the values come from the channel of the service, encoded and decoded on the way. The operation gives a `Feed` and not a `Stream`, because the effects of reading differ: the service waits for a channel, and the caller asks `Http` and can fail. A feed is a connection or a channel, not a value, so neither `Feed` nor `Answer` implements `Eq`.
  - An operation that gives a stream does not declare `Fail`. What goes wrong before the first value is a `CallProblem`, and what goes wrong later ends the stream.
  - What cannot be derived, in addition to `[PRG-20]`: a `Feed` in the type of a parameter, a `Feed` inside another type, and an operation that gives a stream and declares `Fail`. `T` implements `Encode` and `Decode`, as the result of every operation does.
  - A page that keeps what it sends as values (`[PRG-23]`) listens to a stream with `calling.listen(api, through, ask, message)`, which gives the request for the stream that `body` asks for, and a function that makes a message of each `Event` that the page hears. `follow(request, each)` sends the request and gives `each` what it hears: `Answered` with the answer, then `Data` with the JSON of each value, then `End`, or `Broken` when the request fails or the connection breaks, or `Garbled` with the reason for an event that is longer than 1 MiB or is cut by the end of the body. The message gets a `Heard[T]`: `Opened` when the service took the call, so that the page loads what it shows from that moment on and misses no change; `Next(value)`; `Ended`; and `Lost(problem)` when the stream did not open or broke, or with `Unreadable` after `Garbled`. `Notes.listen(body, message)` is `calling.listen` for one API (`[PRG-20]`), and `changes(Notes.listen) { Notes.changes() }` of `std/web/page` is the stream that `live` follows (`[PRG-207]`).
    ```ml
    fn listen[C: Encode, T, R, Msg](
      api: Api,
      through: kept fn(
        fn(C) -> Answer does (Fail[CallProblem], Fail[Sent[C]]),
        fn() -> Feed[T] does R,
      ) -> Feed[T] does (Fail[CallProblem], Fail[Sent[C]]),
      body: kept fn() -> Feed[T] does R,
      message: kept fn(Heard[T]) -> Msg,
    ) -> (Request, fn(Event) -> Msg)
    ```
  - `remote.answered(api, serve) { body }`, and `Notes.answered(code) { body }` for one API, answer `Http` in `body` in the same process, as `route` would over HTTP, with the values of a stream as they come, so that a test runs a page against the real service. A request that is not a call of `api` gets 404. Closing the stream of an answer ends the stream at the service.
  - **A value that a page keeps live:** The answer of the load after `Opened` and the changes of the stream come on two connections, so a change that the service made after the answer can come first, and the answer would then hide it. So the service gives the value and each change as a `Versioned[T]` of `std/net/remote`, `{ version: u64, value: T }`, where the version is the number of changes that the service had made: the version of a value is read before the value, and each change has the version one higher than the one before. The page keeps a `Live[C]`, starting with `calling.live()` and again at `Opened`, `Ended`, and `Lost`. `changed(live, change)` gives the changes to apply now: none that the page has, and none before the first value after `Opened` or after a change that did not come, which then wait. `loaded(live, version)` gives `Fresh(changes)`, the changes that came after the value, to apply on top of it, or `Stale` for a value that is older than what the page shows or misses changes that the stream did not give, which the page drops because a newer one comes. `misses(live)` says after a change that one before it did not come, as when a copy of the service did not hear of it. Then the page SHALL start again with `calling.live()`, give it that change, and load the value once more: no other change would repair what it shows. `is_current(live, version)` says whether another value, such as a count, is as new as what the page shows. A change can come twice, once in the value and once on the stream, so it says how a thing is now, not what to add.
    <!-- with
import std/encoding (Codec)
-->
```ml
    pub type Versioned[T] = { version: u64, value: T } deriving (Eq, Debug, Codec)
    pub type Load[C] = | Fresh(Array[C]) | Stale deriving (Eq, Debug)
    ```
  - A browser opens at most six connections to one address over HTTP/1.1, and each open stream keeps one of them, also in the background. So a page SHOULD listen to at most one stream of each API, which `screen.run` keeps open once however many components follow it. With six tabs of one page open, every connection to the address keeps a stream, and the calls of every tab, and the page of a seventh, wait until a tab closes. Over HTTP/2, all requests to an address share one connection, which has no such limit.
- **[PRG-240]** **The size of an answer:** `calling.send`, and so `Notes.at`, reads at most 16 MiB of the answer to a call. A longer one fails with `Unreadable`, and the rest is not read, so that a service cannot fill the memory of its caller. The values of a feed have no such limit together, and each at most 1 MiB (`[PRG-24]`).

## 7. Changes of an API
- **[PRG-25]** **The description of an API:** `asterion api describe [<folder>]` writes on the standard output what of each effect with `deriving (Remote)` (`[PRG-20]`) of the package reaches the other program: the names, the types, and the JSON that `[PRG-21]` and `[PRG-298]` make of them, and nothing else. It is text that a person reads in a diff:
  ```text
  api lib.Notes at "/api/notes" version "1"
    call add(input: lib.NoteInput) -> lib.NoteView fails lib.NoteProblem
    call changes() -> stream lib.Change
    read list(query: String) -> Array[lib.NoteView]
    type lib.Change = tag "kind" | Gone { id: i32, stats: lib.Stats } | Put { note: lib.NoteView, stats: lib.Stats }
    type lib.NoteInput = { text: String, title: String }
    type lib.NoteProblem = tag "problem" | NoNote { id: i32 } | NoTitle
    type lib.NoteView = unknown ignored { id: i32, title: String }
    type lib.Quantity = i32 checked by lib.quantity b04db032dced7fe0
  ```
  - Each effect has a line `api <effect> at "<path>" version "<version>"`, and under it one line for each operation, `read` for one that only reads (`[PRG-21]`) and `call` for another, and one for each type of the package or of another package that the operations reach, however deep, `type`. These lines are indented by two spaces, the operations sorted by their names before the types sorted by theirs. Effects are sorted by their names, with an empty line between two of them. Effects in test files (`[MOD-03]`) are not described.
  - A call has the name of the operation on the way (`[PRG-21]`), its parameters, then `-> ` and its result, or `-> stream ` and the type of its values (`[PRG-24]`), then ` fails ` and its failure if it declares one.
  - A type of the package or of another package is named with its module, as in `[PKG-14]`: `lib.NoteView`, `@shop_api.Item`. A type of the standard library is named by its name alone, as `String`, `Option[String]`, `Decimal`, or `Value`, and has no line, because its JSON is fixed (`[PRG-298]`). A type with type parameters has `[_, _]` after its name, and they are `#0`, `#1`, ... inside.
  - A record is `{ ... }` with its fields sorted by their names, because JSON finds a field by its name. Names are those for the outside (`[TYP-67]`), in `"` if they are not one word, so a change of a name in the code alone changes nothing here. A sum type is its variants sorted by their names, each after `| `; a variant has its name, and then `{ ... }` with its fields, or nothing. Before the first one stands `tag` and the field that has the name, if the values are objects (`[TYP-102]`). The variant for everything else (`[TYP-80]`) is `*`, after all others. A field or a parameter whose type is `Option`, `Unit`, or `Value` has `?` after its name, because decoding reads one that is missing as `null` (`[TYP-39]`). `unknown ignored` in front says that the type takes no notice of fields that it does not declare (`[TYP-103]`).
  - An alias is the type that it stands for. An `opaque` type is what it consists of, then ` checked by ` with the function of `Decode(...)` (`[MOD-21]`) and the hash of that function. A type whose `Encode` or `Decode` is written by hand is `written by hand` and the hash of the implementations that are written by hand, because the description cannot know their JSON.
  - The hash is FNV-1a with 64 bits, written as 16 hex digits, of the tokens of the function after its name, or of the whole implementations, separated by one space, without comments. So formatting and comments do not change it, and every other change of the function does. The functions that it calls are not part of it.
  - The path and the version are those of the function `api` of the module of the effect (`[PRG-20]`), if its body is only `Api { path: "<text>", version: "<text>" }`, with texts without `${ }`. Otherwise both are `?`, and the command says why on the standard error: a path or a version that the program computes cannot be read without running it.
- **[PRG-26]** **The accepted API:** `asterion api accept [<folder>]` writes the description to the file `api.lock` next to `asterion.toml`, after one line `#` that names the command. The file is kept in the repository, as `asterion.lock` is (`[PKG-08]`). `asterion api check [<folder>]` compares the description with it, for two programs that were built at different times and meet:
  - an **older caller**, such as a page that stayed open, calls the service after it was updated;
  - a **newer caller**, such as a page that was loaded after the update, calls a copy of the service that is not updated yet.

  A value is read by one side and written by the other: the service reads the arguments, and the caller reads the result, the failure, and the values of a stream. A reader reads what the writer writes if every field that the reader needs is written or may be missing, every variant that the writer writes is known to the reader or the type of the reader has one for everything else (`[TYP-80]`), and the types of both read the same JSON. A type of the package matches by what it consists of, and not by its name, which is not sent:

  | Change | Older caller and newer service | Newer caller and older service |
  |---|---|---|
  | An operation is added | works | `Refused`: the service has no such operation |
  | An operation is removed | `Refused` | works |
  | A parameter is added | works if it may be missing; otherwise `Refused` | works: the service ignores it |
  | A parameter is removed | works: the service ignores it | works if it may be missing; otherwise `Refused` |
  | A field of a type that the caller sends is added | works if it may be missing; otherwise `Refused` | works if the type of the service has `unknown: Ignored` (`[TYP-103]`); otherwise `Refused` |
  | A field of a type that the caller sends is removed | works if the type of the service has `unknown: Ignored`; otherwise `Refused` | works if it may be missing; otherwise `Refused` |
  | A field of a type that the service answers is added | works if the type of the caller has `unknown: Ignored`; otherwise `Unreadable` | works if it may be missing; otherwise `Unreadable` |
  | A field of a type that the service answers is removed | works if it may be missing; otherwise `Unreadable` | works if the type of the caller has `unknown: Ignored`; otherwise `Unreadable` |
  | A variant of a type that the caller sends is added | works | `Refused` |
  | A variant of a type that the caller sends is removed | `Refused` | works |
  | A variant of a type that the service answers is added | `Unreadable` | works |
  | A variant of a type that the service answers is removed | works | `Unreadable` |
  | A variant is added or removed, and the type of the side that reads and does not know it has one for everything else (`[TYP-80]`) | works | works |
  | A field or a variant gets another name | as one removed and one added | as one removed and one added |
  | A type of the package gets another name | works | works |
  | A type that the caller sends gets wider: `T` to `Option[T]`, unless the JSON of `T` can be `null` itself, a whole number to one with more values whose JSON is a number too, as `u8` to `i32`, or a sum type whose variants all hold nothing to `String`; `Array[u8]` never is wider or narrower than another array, because its JSON is a text | works | `Refused` |
  | A type that the service answers gets wider | `Unreadable` | works |
  | A sum type gets a `tag`, loses it, or gets another one (`[TYP-102]`) | `Refused` or `Unreadable` | `Refused` or `Unreadable` |
  | A type gets narrower | the mirror of wider | the mirror of wider |
  | A type becomes another one | `Refused` or `Unreadable` | `Refused` or `Unreadable` |
  | An operation can fail now | `Unreadable` when it fails | works |
  | An operation cannot fail any more | works | `Unreadable` when it fails |
  | An operation gives a stream instead of one value, or one value instead of a stream | `Unreadable` | `Unreadable` |
  | An operation is named as one that only reads (`read` instead of `call`) | works: the older caller sends `POST` | `Refused`: the older service answers `GET` with 405 |
  | An operation is no longer named as one that only reads | `Refused`: the service answers `GET` with 405 | works |
  | The path changes | `Refused` | `Refused` |
  | The function that checks an `opaque` type changes, a checked type is new in the description, as when a `String` becomes such a type, or the code of a type whose JSON is written by hand changes | look at it | look at it |

  A change that an older caller cannot use needs another version in `api`, so that the older caller gets `OtherVersion` and loads the page again (`[PRG-21]`). A change that only a newer caller cannot use needs none: it lasts only until every copy of the service is updated, so a service is updated before its callers. A function that checks a type can accept less after any change of its code, which the description cannot see, so its change asks a person to look: if it accepts less, the version changes.

  | `check` finds | It says | Exit code |
  |---|---|---|
  | No `api.lock` | that `asterion api accept` writes it | 1 |
  | No difference | that the API is the accepted one | 0 |
  | Differences that an older caller can use | each difference, the changes that a newer caller cannot use with the advice to update the service first, each changed function that checks a type, and to run `asterion api accept` | 1 |
  | Changes that an older caller cannot use, and the same version, or one that cannot be read | an error with each change and why an older caller cannot use it, and to change the version in `api` | 1 |
  | Changes that an older caller cannot use, and another version | each difference, that older callers get `OtherVersion`, and to run `asterion api accept` | 1 |

  So `check` fails until `api.lock` is the API as it is, and an accepted API that is out of date is noticed where `check` runs. `accept` writes `api.lock` in every case except the fourth, which it refuses with the same error. An effect that is gone can be used by no caller, which no version helps: `accept` refuses it too, and a person removes its lines from `api.lock` when no caller is left. A package without an effect with `deriving (Remote)` has nothing to accept, which is an error of `accept`; without `api.lock` as well, `check` says so and passes.
- **[PRG-27]** **The check during work:** When a package has an `api.lock`, `asterion build` and `asterion test` compare its API with it after a compilation without errors, and write a warning on the standard error for each change that an older caller cannot use while the version stayed the same, as `check` would. They say nothing about other differences, and their exit code stays the same, so work that is not finished is not stopped, and a change that needs a new version is heard about at the first build. `asterion api check` is the command that fails, for a release and for the checks of a repository.
- **[PRG-28]** **Databases:** `std/database` has the application effect `Database`, which code that asks a database in SQL performs. It is the same for every database: `postgres.database` (`[PRG-224]`) and `sqlite.database` (`[PRG-70]`) handle it with a system effect of their own, and a test uses `sqlite.in_memory`, `postgres.in_test`, or a function that answers.
  <!-- with
import std/database (FromRow)
-->
```ml
  type Order = { id: i64, customer: String, note: Option[String] } deriving (FromRow)

  fn orders_of(customer: String) -> Array[Order] does Database, Fail[DatabaseError] {
    database.query(sql"select id, customer, note from orders where customer = ${customer}")?
  }

  fn main() {
    with log.to_standard_error
    with postgres.database(Env.variable("DATABASE_URL")?)?
    print_line("${orders_of("Ada")?.len()} orders")
  }
  ```

  | Function | Type, each `does Database, Fail[DatabaseError]` |
  |---|---|
  | `database.query[T: FromRow]` | `fn(Query) -> Array[T]` |
  | `database.query_one[T: FromRow]`, `database.query_optional[T: FromRow]` | `fn(Query) -> T`, and `fn(Query) -> Option[T]` |
  | `database.query_stream[T: FromRow]` | `fn(Query) -> Stream[T, (Database, Fail[DatabaseError])]`, which needs no effect itself |
  | `database.execute`, `database.execute_count` | `fn(Query) -> Unit`, and `fn(Query) -> usize`, which is how many rows were changed |
  | `database.insert_all[T: ToRow]` | `fn(String, Array[T]) -> Unit` |
  | `database.transaction[T, E]` | `fn(isolation: Isolation = Standard, read_only: Bool = false, fn() -> T does (Database, E)) -> T`, and `does E` |
  | `database.migrate` | `fn(Array[Migration], within: Duration = duration"1h") -> Unit` |

  The operations of `Database` are for its handlers, and there MAY be more of them in a later version. `std/database/driver` has what a handler needs: `driver.answered(answer, body)` handles `Database` with a function from a `Query` to its `Rows`, and `driver.rows(columns, rows)` and `driver.changed(count)` make them. There, transactions and migrations do nothing, and `insert_all` comes as an `insert`.
- **[PRG-215]** **Queries:** `sql` is a tag (`[EXP-29]`) that makes a `Query`. What stands in a `${}` has a type with `ToSql`.
  - **A value never becomes a part of the text.** It goes to the database apart from it, whatever is in it, as a parameter. A `Query` in a `${}` becomes a piece of the new one, with its own values. An array is none of both, because it could mean several things, so `sql"id in (${ids})"` is a compile-time error whose message names the next two.
  - **`Query.list(ids)`** is a value for each item, for `id in (${Query.list(ids)})`. Without items it is `null`, so `in` finds nothing. In a list after `not in (`, where that would find nothing as well, also beside other items, the query fails with `BadValue`.
  - **`Query.array(ids)`** is one value, for `id = any(${Query.array(ids)})` in Postgres. SQLite has no arrays, and gets text with an array of JSON.
  - **`Query.rows(items)`** is the columns and the values for `insert into events ${Query.rows(events)} on conflict do nothing`, of items with `ToRow` (`[PRG-219]`). Without items, the statement adds nothing. One statement can have 65,535 values, and in SQLite 32,766; with more it fails with `BadValue`.
  - **`Query.join(pieces, between)`** puts pieces together, in a time that grows with their number and not with its square. **`Query.identifier(name)`** is a name in quotes, with a dot between a schema and a table. A name in quotes with more than 63 bytes fails with `BadValue` in Postgres, which would use its first 63 bytes and with them perhaps another table. **`Query.from_text(text)`** is SQL that the program made or read, without values.
  - `query.text()` and the `Debug` text of a query have `$1` for its first value, and never show a value. A text of a query with the character U+0000 fails with `BadValue`, because no database reads what comes after it. So does one with nothing but white space, `;`, and comments, which one database takes and the other calls a misuse.
- **[PRG-216]** **Values and columns:** `ToSql` writes a value, and `FromColumn` reads one:

  | Asterion | Postgres | SQLite |
  |---|---|---|
  | `i8` to `i64`, `u8` to `u64`, `usize` | Every type of whole number, and `numeric`, if the number fits | `integer` |
  | `f32`, `f64` | `float4`, `float8`; `f64` reads both | `real` |
  | `Decimal` | `numeric` | `text` with its digits |
  | `Bool`, `Uuid` of `std/system/uuid`, `Value` of `std/encoding` | `bool`, `uuid`, `json` or `jsonb` | `integer` with 0 or 1, `text`, `text` |
  | `String`, `Char`, and `Zone` of `std/time` with its name | A type of text, or an enum | `text` |
  | A sum type whose variants all hold nothing, with `deriving (ToSql, FromColumn)` | A type of text, or an enum, with the name of the variant | `text` |
  | `Time`, `Date`, `TimeOfDay`, `LocalDateTime` of `std/time` | `timestamptz`, `date`, `time`, `timestamp` | `text` |
  | `Duration` | `interval` | `integer` with its microseconds |
  | `Array[u8]` | `bytea` | `blob` |
  | `Option[T]` | `T` or null | The same |
  | `Array[T]`, which `ToSql` does not have (`[PRG-215]`) | An array of one dimension | `text` with an array of JSON |

  - **Reading a whole number** never changes it: from `int8`, or from the `numeric` that `sum` gives, an `i32` is read if the number fits and has nothing after its point. Otherwise it is a `BadColumn` that shows the number.
  - **Every type that is not in the table** is read as a `String` in the form in which Postgres writes it: `inet`, ranges, composite types. An array of such a type is read as an array of these texts, or as one `String`. One of `box`, which has other signs between its elements, is only a `String`. So are values that Asterion cannot hold, such as `infinity` for a time, 24:00, and an `interval` with months, which has no fixed length: they are a `BadColumn` for a `Time` or a `Duration`, and a cast to `text` is not needed for a `String`. A `String` can be written to such a type, and to `date`, `time`, `timestamp`, and `interval`.
  - **Writing:** A value goes only to a place of its type. Otherwise the statement fails with `BadValue` before it runs, and names the place and the two types, but not the value. One that has the type and cannot be kept is a `BadInput` (`[PRG-221]`).
  - **Types of a program:** An opaque type around another derives `ToSql` and `FromColumn(check)`, whose function checks what was read (`[MOD-21]`). By hand, `cell.value()` is a `ColumnValue` of `std/database/driver`, and `driver.expected(what, cell)` makes the failure for a cell that has none.
- **[PRG-217]** **Rows:** `FromRow` reads a whole row.
  - `deriving (FromRow)` reads each field of a record that is not `opaque` from the column with its name (`[TYP-67]`). The type takes no notice of other columns, which is no mistake as in JSON (`[TYP-103]`): the program writes the statement and gets what it asks for, and `select *` goes on when a table gets a column that an older version of the program does not know. A column that is missing, is there twice, has another type, or is null where the field is no `Option` fails with `BadColumn`, which names the column.
  - A **tuple** of two to six is read by place, and has to have as many as there are columns. Everything with `FromColumn` that the library has is read from a row with one column. An opaque type around another, and a sum type whose variants all hold nothing, derive `FromRow` for that next to `FromColumn`.
  - By hand, `row.column("name")` reads one column.
  - `query_one` fails with `NoRow` if there is no row, and it and `query_optional` with `ManyRows` if there are several.
  - **An answer** may take 256 MiB of memory, with 32 bytes for each value beside its content. A larger one fails with `TooLarge`, and the program goes on.
- **[PRG-218]** **Streams of rows:** `database.query_stream(query)` gives the rows one after the other (`[PRG-121]`), and has about 1 MiB of them in memory at a time, however many there are. The statement begins when the first row is read, and ends with the stream, also when the loop is left or the task is cancelled.
  - All rows are as they were when the statement began. In SQLite, a loop inside of a transaction can see what it changed itself in rows that it did not read yet.
  - The stream has a connection from its first row to its end, and `within` (`[PRG-224]`) is for each part. Inside a transaction it uses that of the transaction, and other statements run between the parts. Outside, it only reads: a statement that changes something fails there.
- **[PRG-219]** **Many rows:** `database.insert_all(table, rows)` adds any number of rows, all or none, with `copy` in Postgres, and with one prepared statement in SQLite. `deriving (ToRow)` writes a record that is not `opaque`: each field is the column with its name, and a column that is no field gets what the table has for it. A value that does not fit, and a rule that a row breaks, are told with the number of the row, as in `in row 2 of 10000`, and in Postgres without its values. Rows that name a column twice, which only a `ToRow` by hand does, fail with `BadValue`, also in `Query.rows`. Without rows it does nothing.
- **[PRG-220]** **Transactions:** `database.transaction { .. }` runs its body as one transaction. Its changes are kept when the body ends, and taken back when it fails, panics, or is cancelled.
  - Inside another transaction, it is a part that can be taken back alone, and statements of the outer one from other tasks wait for its end. Only the outermost one can have `isolation` or `read_only`. A transaction inside another keeps the one around it alive; if the outer one is finished while an inner one is open, each later operation of the inner one fails.
  - After a statement in a transaction failed, no other one runs, as Postgres does it, so a transaction whose body goes on and ends still fails. If it failed in a transaction inside, that one is taken back, and the outer one goes on. In Postgres, a statement whose task is cancelled in its middle ends the connection (`[PRG-127]`), so then the outer one fails as well, with `NotConnected`.
  - `isolation` is `Standard`, which is what the database is set to, `RepeatableRead`, or `Serializable`. With `read_only: true`, the body sees the data as it was at its start and can change nothing. In SQLite, transactions that can change something run one after the other, so each is as `Serializable`.
  - A transaction whose last reference goes without its end is taken back then, as a file is closed (`[PRG-13]`).
- **[PRG-221]** **Failures:** The variant of a `DatabaseError` says what became of the statement or of the transaction, in every database:

  | Failure | What it says |
  |---|---|
  | `NotConnected` | Nothing was kept: there was no connection, or none was free in time, or it was lost before the commit |
  | `ConnectionLost` | Nobody knows whether it was kept |
  | `TimedOut` | A limit stopped it, and nothing was kept |
  | `Conflict` | Another transaction was in the way, and nothing was kept. The same transaction can succeed when it runs again |
  | `Violated` | It broke a rule of a table: the kind of constraint (`Unique`, `ForeignKey`, `Check`, `NotNull`, `Exclusion`), its name, and the table |
  | `Rejected` | The database refused it for another reason, with its code |
  | `BadInput` | A value has the right type, and the database cannot keep it: a text that is longer than its column, a number or a time out of range, a character U+0000 in Postgres, or in SQLite `NaN`, a whole number above the largest `i64`, a year of more than four digits, and more than a gigabyte. It is apart from `BadValue`, a mistake of the program, because it often comes from outside: a service answers it with 400 |
  | `BadValue`, `BadColumn`, `NoRow`, `ManyRows`, `TooLarge` | What was sent, or what came, does not fit the program |
  | `BadMigration` | `[PRG-222]` |

  Trying again is safe and can help after `NotConnected` and `Conflict`, and after no other one, which is what `async.retry` does (`[PRG-151]`): `async.retry { database.transaction { .. }? }?`. After `ConnectionLost`, a program asks with something that only this change can have made, such as a key that its caller chose. No message has the password or a value of the statement.
- **[PRG-222]** **Migrations:** A `Migration` has a name, `sql` with any number of statements, as a file has them, and `runs`, which says how they run. `Migration.from_files(files)` makes them of `.sql` files, in the order of the number that each name begins with: `10-index.sql` comes after `2-shops.sql`. No number, the same one twice, and a file that is no text are a `BadMigration`. The mark U+FEFF, with which some editors begin a file, is left out.
  - `database.migrate(migrations)` applies those that the database does not have, one after the other, also when several programs start together. One with `runs: InTransaction` is a transaction of its own, so if it fails, it leaves nothing, and those before it stay. The failure is `BadMigration` with the name and the statement. The table `asterion_migrations` remembers the names and the statements.
  - The database may have more migrations than the program, after all of those that the program has, so that an older version can start again. One that was changed after it was applied, or is at another place, is a `BadMigration`. How lines end does not count.
  - `within` is the time for each of them, and for waiting for another program. In Postgres, a statement waits two seconds for a lock, because others wait behind it. Then the migration is taken back and tried again, until its time is over.
  - With `runs: OneByOne`, the statements run one after the other without a transaction, as `create index concurrently` of Postgres and `vacuum` need it. `Migration.from_files(files, one_by_one: ["12-index"])` says it for files, by their names without `.sql`; a name that no file has is a `BadMigration`. Nothing in the SQL says it, because nobody would look for it in a comment. If an index of Postgres is not whole after them, or one from an earlier try that was ended in the middle has the name of a new one, that is a failure that says how to go on. In SQLite, programs that start together take turns with such a migration too, and one that finds it applied goes on. While it runs, a file with the ending `-migrating` is beside the database.
  - A statement that ends a transaction, such as `commit` or `prepare transaction`, is refused, and `database.migrate` inside of a transaction as well. So is a migration with the character U+0000, after which SQLite reads nothing.
  - What a migration sets for its connection, such as `search_path` in a file of `pg_dump`, a role, or a temporary table, is gone at its end (`[PRG-127]`).
  - In SQLite, references between tables are not checked while a migration runs, and nothing is deleted through them, so that a table can be made anew under its old name. At its end, a reference that leads nowhere is a failure.
- **[PRG-223]** **What a program sees of its database:** `std/database/observed` has three blocks that handle `Database` with the one around them, and tell what happens. It is a module of its own, so that a program without them does not read them. They show the text of a statement, and never a value. Statements of several tasks still run at the same time.

  | Block | What it does |
  |---|---|
  | `observed.logged(longest: Duration = duration"500ms")` | A warning in `Log` for each statement that took longer, with its text, its rows, how long it ran, and apart from that how long it waited for a connection; and for each transaction and stream that was open for longer |
  | `observed.measured` | In `Metrics`, the time and the waiting of statements and how many failed, by `select`, `insert`, `update`, `delete`, or `other`, and the time that transactions were open |
  | `observed.traced` | In `Trace`, a span for each statement, stream, and transaction, which is a part of the one around `traced` and not of one inside of the body, so in a service it stands in the code of a request (`[PRG-174]`) |
- **[PRG-224]** **Postgres:** `std/database/postgres` has the system effect `Postgres`.
  - `postgres.database(url, connections: usize = 10, wait: Duration = duration"5s", within: Duration = duration"30s") { .. }` handles `Database` with a server. It opens one connection at once, so that a wrong address fails there, and more when they are needed. A statement waits for a free one for at most `wait`, and may take `within`. One that takes longer, or whose task is cancelled, is stopped on the server (`[PRG-126]`, `[PRG-127]`). A pool whose last reference goes is closed then. Connections are encrypted and the certificate of the server is checked, unless the address says something else (`[PRG-128]`).
  - `postgres.listen(url, channel)` is a `Stream[Option[String], (Postgres, Fail[DatabaseError])]` with the texts that others send with `notify`. It has a connection of its own, and a new one after it was lost. The name of a channel has 1 to 63 bytes, or it fails with `BadValue`, because the server would cut a longer one and listen to another channel. `None` says that the program has to look for itself: at first, after each new connection, when more than 1000 texts wait that it did not take, and once a minute. Behind a pooler, where none would arrive, it fails at once.
  - `postgres.in_test(migrations) { .. }` gives a test a database of its own with these migrations, on the server that the variable `TEST_POSTGRES_URL` names, and removes it afterwards. The body also has `Async` and `Clock` of the system. Without the variable the test fails, and the message says how to start a server. The migrations are applied once, in a template whose name has their digest, and each test gets a copy. What a run left that was stopped is removed by a later one. It has the effect `Test` (`[MOD-30]`), so only a test can call it.
- **[PRG-125]** **What goes to Postgres and comes back:** The client of `std/database/postgres` (`[PRG-224]`) works the same with the server itself and with a pooler such as PgBouncer that shares connections between programs.
  - **No statement has a name on the server**, so no program can get the answer to a statement of another one. When a text comes for the first time, the client asks for the types of its values and columns before it sends the values, all in one transaction of the server. It remembers the types of the values, for 256 texts of a pool, but never depends on it: a value that does not fit what is remembered is a failure only after the server was asked again. So a table or a type that somebody changes between two statements, also in a transaction, is no failure. A column whose type was changed a moment ago can once be a `BadColumn` that says so.
  - **Types that the database made**, such as an enum or a type with a rule, are asked from the server once.
  - **Times** go to the server and come from it with the microseconds that both have, so `where changed_at = ${note.changed_at}` finds the row that `note` came from.
  - **An answer** that is too large (`[PRG-217]`) is stopped on the server.
  - **What a server sends** can be anything. A message that is none of the protocol, or that ends in the middle, is a lost connection, and never a panic or half an answer. No memory is taken for a message before its bytes are there.
- **[PRG-126]** **Whether something was kept:** The client of `std/database/postgres` finds out which failure of `[PRG-221]` it is.
  - **`NotConnected`** is also a connection that the server ended while the statement ran, and a server that only reads now. **`Conflict`** is also a lock for which the statement does not wait any longer.
  - **When `within` runs out**, the client tells the server to stop and waits one second for what it says. If it stopped the statement, that is `TimedOut`. If the statement was done in the last moment, its answer is the result. If nothing comes, that is `ConnectionLost`, and in a transaction before its commit `TimedOut`, because nothing is kept without a commit.
  - **The last words of the server** are in the message, as in `the server closed the connection: terminating connection due to idle-in-transaction timeout`.
  - **`Rejected`** shows the place in the statement and the hint of the server, as in ``column "names" does not exist at `names from users`; perhaps you meant to reference the column "users.name"``.
  - **No value of a statement** is in a message. Where the server repeats one, `...` stands for it. `BadValue` names the place and the types. The detail of the server is left out, because it holds the values of rows.
- **[PRG-127]** **The connections of a pool:** What goes wrong between a program and a server at night has no setting.
  - **Opening:** While the server refuses connections, starts, has too many, or its name is not found, the client tries again until `wait` is over, and takes a connection that comes back meanwhile. If the task that needs a connection is cancelled while it is opened, the next task gets it, so that tasks that end early do not open more than `connections`. A wrong password, user, or database is `Rejected` at once. If all connections are in use for as long as `wait`, that is `NotConnected`, with how many read rows in parts and which statement has one for longest.
  - **Before its use**, a connection that nobody used for 10 seconds, or since another one was lost, is asked whether it is still there, and has one second to answer. If it does not, those that were not used for even longer are closed with it.
  - **Old ones:** A connection is replaced after about 30 minutes when nobody uses it, but closed only when the new one is open: if the server does not take a new one, the old one goes on. One that nobody used for 5 minutes is closed, if it is not the last one.
  - **A program that is gone without a word**, as when its machine loses the network, would keep its locks for two hours, because its server does not notice. So the client asks each server at the login, and again after a connection was cleaned, to look after it with `tcp_keepalives_idle`, `tcp_keepalives_interval`, `tcp_keepalives_count`, and `tcp_user_timeout`: the transaction is taken back about a minute after the last sign of life. A server that works on a statement, or waits for a lock with one, does not look at its connection, so a program that was killed would have changes kept long after it. From version 14 on, the client asks it to look every ten seconds (`client_connection_check_interval`). Everybody may ask for this. A time that is shorter already stays, a pooler is not asked, because it looks after its connections itself, and a server that does not know these settings is used without them.
  - **A server that only reads now**, as the old one after a failover, answers a change with a failure. That is `NotConnected`, and all connections to it are closed, so that the next ones find the new server. In a transaction that is `read_only`, it is `Rejected`.
  - **Nothing stays for the next user.** After a statement that begins with `set`, `do`, `call`, `create`, or `load`, or that calls `set_config`, everything is taken off the connection before the next one gets it; behind a pooler, the connection is closed instead. If the server says that a transaction is open or closed when it should not be, the connection is closed.
  - **Not sent**, with a failure that says what to write instead: `begin`, `commit`, and the others that `transaction` stands for; `set` without `local`; `prepare`; `listen`; `copy` from or to the program; `pg_advisory_lock`; and `create temp` outside of a transaction.
- **[PRG-128]** **Addresses of Postgres:** `postgres.database` reads a URL and the words of `libpq`, such as `host=db user=ada password='two words'`. What `libpq` knows has its meaning there, except that a connection is never less safe than the address says.

  | In the address | Meaning |
  |---|---|
  | No `sslmode`, or `allow`, `prefer`, `require`, `verify-ca`, `verify-full` | Encrypted. The certificate of the server and its name are checked |
  | `sslmode=no-verify` | Encrypted, and the certificate is not checked. The server never gets the password itself, only what SCRAM makes of it, and `database` writes a warning into the log with the `server` that nobody checked |
  | `sslmode=disable` | Not encrypted |
  | `sslrootcert` | A file with the certificates of those who can sign that of the server, or with its own, instead of those of the system. `system` stands for these |
  | `sslcert`, `sslkey` | The files of the certificate that the program shows, and of its key. They are read for each connection |
  | `sslnegotiation`, `ssl_min_protocol_version` | `direct` begins with the encryption. `TLSv1.3` takes no older version |
  | `channel_binding` | The login is bound to the certificate whenever the server offers it. `require` takes nothing less |
  | `host`, `hostaddr`, `port` with several, `target_session_attrs`, `load_balance_hosts` | The first server that is there and of the kind that is wanted |
  | `application_name` | The name that the server shows, otherwise that of the program |
  | `options` | Settings for each connection, as in `options=-c%20search_path%3Dshop` |
  | `connect_timeout`, `keepalives` and those that begin with it, `tcp_user_timeout` | When a server is given up |
  | `pgbouncer`, `supa`, `workaround`, `uselibpqcompat` | Nothing: hosts add them for other clients |

  Every other parameter, and a wrong value of one of these, fails with `BadValue`, which names the parameter and never its value, and says what to write instead if there is something. A password writes `@`, `/`, and `%` as `%40`, `%2F`, and `%25`. If one has not, the failure says so and repeats nothing of the address. A login that fails, and a server that cannot be reached, are told with the host and the port.
- **[PRG-129]** **How Postgres gets many rows, and gives them:**
  - **Rows in parts** (`[PRG-218]`) come in a transaction, about 1 MiB at a time. Whoever does not want the other rows ends the statement, and its connection can be used again.
  - **Many rows for a table** (`[PRG-219]`) are added with `insert` where the server takes no `copy`: in a table with rules for the rows that a user can see, one with rewriting rules, and a view. Adding needs no right to read the table.
- **[PRG-31]** **Kafka:** `std/net/kafka` sends messages to topics and reads them. Code that does so performs the application effect `Kafka`, and `client` handles it with the system effect `KafkaClient`:
  <!-- with
import std/encoding (Codec)
-->
```ml
  type Order = { id: i64, customer: String } deriving (Codec)

  fn place(order: Order) -> Unit does Kafka, Fail[KafkaError] {
    kafka.send(kafka.json("orders", order).with_key(order.customer))?
  }

  fn main() {
    with log.to_standard_error
    with kafka.client(Env.variable("KAFKA_SERVERS")?)?
    with received = kafka.consume("billing", ["orders"], set_aside: Some("billing-failed"))?
    let order: Order = received.decode()?
    send_bill(order)?
  }
  ```

  | Function | What it does |
  |---|---|
  | `connect(servers, login, roots, within)` | Runs a block with connections to servers, and writes into the log what happens with them (`[PRG-232]`) |
  | `json`, `text`, `bytes`, `removal`, `with_key`, `with_header` | Make a message (`[PRG-225]`) |
  | `decode`, `cloud_event`, `content`, `key_text`, `header`, `forward` | Read one that came (`[PRG-225]`) |
  | `send`, `send_all` | Send messages (`[PRG-226]`) |
  | `consume`, `consume_batches` | Do something with each message once, as one of several programs (`[PRG-227]`, `[PRG-230]`) |
  | `read`, `follow` | Give the messages of a topic as a `Stream` (`[PRG-231]`) |
  | `problems`, `measured` | Say how it goes (`[PRG-130]`, `[PRG-233]`) |
  | `collected` | For tests: topics that are only in memory (`[PRG-234]`) |

  - **Connections** go to some servers with commas between them, such as `a.example.com:9093,b.example.com:9093`, which name the others. `client` connects to one at once, so that wrong servers or a wrong password fail there. A name and a password in front of a server, as in a URL, are a failure that does not show them: `login` takes them. It takes at most `within` (30 seconds), as does each message that is sent. `[PRG-133]` says what a failure tells. Connections use TLS, and the certificate and the name of each server are checked against the root certificates of the system, those that `SSL_CERT_FILE` names, or only those in the PEM file `roots`. Only `plaintext://` in front of the servers turns this off.
  - **`login`** is `Nobody`; `Plain`, `Scram256`, or `Scram512` with `user` and `password`; or `Certificate` with a certificate and its key as texts in the format PEM. Passwords and keys are a `Secret`.
  - **Failures** are the variants of `KafkaError`: `NotConnected`; `TimedOut`, with whether the message may have been kept; `NoTopic`; `TooLarge` with the topic and the size; `Damaged` with the place of the message; and `Rejected` with the name that Kafka gives the reason. Topics are never made on the way: one that is not there is a failure, after at most 10 seconds. No failure holds a password. `can_retry` is true for `NotConnected`, and `is_temporary` also for `TimedOut`, `NoTopic`, and a `Rejected` that is not about the message (`[PRG-152]`).
- **[PRG-225]** **Messages of Kafka:** A `Message` has a topic, a value, and maybe a key and headers. All but the topic and the names of headers are bytes. In the name of a header that came and is not UTF-8, `U+FFFD` stands for what is not. Messages with the same key go to the same partition of their topic, so they stay in order; without a key, a later one can overtake it. `removal(topic, key)` has no value, and removes the key from a topic that keeps only the last message of each. A message that came is a `Received`, with its `KafkaPlace`: `{ topic, partition, offset }`, such as `orders/0/17`. A cluster that was made anew begins to count at 0 again, so a place is no name for a message in a database.
  - **`content(received)`** gives the bytes of the value without what programs with a schema registry put in front: a zero and four bytes with the number of the schema, and for Protocol Buffers the numbers that say which message of the schema it is. Neither JSON nor a message of Protocol Buffers begins with a zero. A value in the form Avro can look as if it had such numbers after its schema: who reads it takes `value`, and leaves out five bytes.
  - **`decode[T](received)`** reads the content as JSON.
  - **`cloud_event(received)`** gives a CloudEvent as the text of one JSON object, whichever of the two forms it came in: all of it in the value, with a `content-type` that begins with `application/cloudevents`, or its attributes in headers that begin with `ce_`, of which the last one with a name counts. In the second form, the value is `data` if the `content-type` is one of JSON or missing, a text in `data` for `text/`, and `data_base64` for all others. `datacontenttype` is the `content-type` as it was written.
  - All three fail with a `DecodeError` if there is no value, but for `cloud_event` with attributes in headers, whose event has no `data` then.
- **[PRG-226]** **Sending to Kafka:** `send(message)` ends when every replica that is in step keeps the message. A message that the client sends again because an answer was lost is kept once. `send_all(messages)` sends in the order of the array, and if it fails, some of the messages may be kept: who sends all of them again loses none. What cannot be the name of a topic (1 to 249 letters of English, digits, `.`, `_`, and `-`, and neither `.` nor `..`) is `Rejected` before a server hears of it, here, in `consume`, and in `[PRG-231]`: a server closes the connection for some, which then holds up all that the program asks. So is a header whose name has a character U+0000. A task that is cancelled while it waits does not take its message back: it is still sent (`[PRG-134]`).
- **[PRG-227]** **Handling each message:** `consume(group, topics, ...)` makes the program a member of a group, which shares out the partitions of its topics among its members, and runs its block with each message. It ends only when it is cancelled or fails.
  - **When a message is done:** When the block has ended for it, and not before. The servers usually hear of it within a second. While a group shares out its partitions again, or the servers cannot be reached, they can take longer. When they have not heard for 2 seconds of something that is done, the member begins no new messages until they have, so that little is done that they do not know. After a crash, a failure, a panic, or a cancelled task, every message that is not done, or that the servers have not heard of, comes again to a member of the group. So no message is lost, and one can come twice: the block has to be safe to repeat.
  - **Order:** The messages of one partition come in order, one after the other, also when one is tried again (`[PRG-228]`), and those of at most `parallel` (10) partitions at the same time, each in a task of the scope of `consume`. A message of a transaction that was taken back never comes.
  - **Where a group begins:** With the oldest message (`start: Oldest`), those that are sent after it began (`Newest`), or those from a time on (`Since(time)`), which is the time of the messages. With `Newest` and `Since`, a group begins to read a topic when the servers have noted these places in all partitions of the topic. The end of a partition is the place behind every message that is there, also when a transaction before it is still open. The member that has partition 0 does this once, before any member reads a message of the topic, and never again while the servers know a place of the group in the topic. So two members that come at the same time begin at the same places, and every message that is sent after the note comes, also when the first ones fail, or when the member stops before one is done. Every member of the group needs the same `start`; a member that waits for the note for a minute fails. In all other cases, a partition without a place is read from its first message: one that the topic gets later, and one whose noted message the servers have deleted since, which goes on with the first that is still kept. The servers forget the places of a group that has had no members for some time, by default 7 days, and it is new then.
  - **What is damaged:** Every batch of messages has a checksum, which is compared before its first message comes. A batch that does not fit it, or that cannot be unpacked, ends `consume` with `Damaged`, and no later message of the partition comes. A batch whose length is damaged is found after about half a minute. So it is never left out without a word, and the program fails there again until somebody decides.
  - **Members that come and go:** When a partition goes to another member, the message that is being handled may end first, and the servers hear that it is done before the partition goes; `[PRG-131]` says how long that can take. When `consume` ends, also by being cancelled, it tells the servers what is done and leaves the group, for at most about 15 seconds, so that the others get its partitions at once. What the servers do not take in that time comes again. A member whose program crashed loses them when the servers have not heard of it for a while, usually 45 seconds. Until then, the servers do not finish sharing out partitions again, and they do not hear a member that is stopped meanwhile either: it counts as gone after its own 45 seconds.
  - **Mistakes in the program** are a panic at once: a `group` without a letter or with a control character, no topics, `parallel` or `most` of 0, `within` of 0 or of more than an hour, and a `set_aside` that is one of the topics, whose messages would go round for ever.
- **[PRG-228]** **Trying a message again:** What `consume` does when its block fails depends on whose fault it is, and `is_temporary` of the failure answers that (`[PRG-152]`). The block can fail in three ways besides `KafkaError`, whose types have `Display` and `CanRetry`.
  - **It is not the message's fault,** such as a database that is away. The message is tried again after 0.1 seconds, and then after twice as long each time, up to 30 seconds, or after `retry_after` if the failure asks for more. That goes on for `retry_for` (15 minutes) after its first try began; the time begins anew when another member gets the partition. Its partition waits, so the order holds. It takes none of the `parallel` places while it waits, so all other partitions go on.
  - **It is the message's fault,** or `retry_for` is over: the message is set aside (`[PRG-229]`).
  - **`within`** (1 minute) is how long the block may take for one try. Then it is cancelled as by `async.timeout`, and that counts as a failure that is not the message's fault. A block that goes on although it was cancelled, because it only computes or a `defer` waits, cannot be ended, and a notice says so.
  - **A panic** ends `consume`, as it does every task: the program is wrong, and not the message.
- **[PRG-229]** **Setting messages aside:** With `set_aside: Some(topic)`, a message that cannot be handled goes to this topic with everything it has, and only then is it done. A later message with its key goes before it from then on.
  - **Headers:** `failed-topic`, `failed-partition`, `failed-offset`, and `failed-time` say where it was and which time it had, `failed-tries` how often it was tried, and `failed-problem` why it failed, with at most 1,000 characters. Headers with these names that it had already are replaced. If the message is too large with them, it goes without `failed-problem`, and if it is still too large, `consume` ends with `TooLarge`.
  - **If sending it fails** for a reason that is temporary, the message waits and comes again as in `[PRG-228]`, but without an end: it is not done until it is kept. `consume` looks for the topic before it joins its group, so that a missing one fails at the start.
  - **Ten in a row:** If ten messages of a topic were set aside by a member and none of that topic went well in between, the messages are not what is wrong: a new version of the program cannot read them, or who sends them changed their form. So the next one is not set aside, and `consume` ends with its failure. After the start, this counts from zero.
  - **Without `set_aside`,** `consume` ends with the failure, or with `TimedOut` if the block took too long. Its message is not done and comes again after the next start. A notice names it.
- **[PRG-230]** **Many messages at once:** `consume_batches(group, topics, most, wait, ...)` gives its block an array of up to `most` messages of all partitions with up to 16 MiB together, or what came within `wait` (1 second) after the first one. The messages of each partition are in order. They are all done when the block has ended, and there is one batch at a time.
  - A batch that fails for a reason that is temporary comes again as in `[PRG-228]`, at once with what waits by then, so it can have other messages the next time.
  - A batch that fails for its messages, or for longer than `retry_for`, is halved until those are alone that are wrong, and these are set aside (`[PRG-229]`). The halves go to the block in their order, so one bad message among 10,000 needs about 28 tries.
- **[PRG-231]** **A topic as a stream:** `read(topic, from)` is a `Stream` of every message of a topic that was kept when the first one was asked for, and `follow(topic, from)` goes on with what comes later. They belong to no group: every program that reads gets every message, and nothing is noted. The messages of one partition are in order.
  - `from` is `Oldest`, `Newest`, or `Since(time)`. A message that was deleted before it was read is left out, with a notice.
  - `follow` gives `Came(received)` for each message, and `CaughtUp` once, when everything has come that was there when it began, such as the whole of a table that a topic holds. It also reads partitions that the topic gets later, after 30 seconds or a little more.
  - If a transaction was open when it began, `read` waits for its end, because the messages behind it were kept as well. A notice says so after 30 seconds. Servers that are away are waited for without an end: `async.timeout` limits it.
- **[PRG-232]** **What Kafka does in the log:** `client` writes the notices of `[PRG-130]` as entries of `Log`, and `collected` does it in a test. The level is `Info` for what happens in every group, such as members that come and go; `Error` if `consume` ends, messages may be lost, or a function could not be cut off; and `Warning` for the rest. The fields `server`, `group`, `topic`, and `message` say what a notice is about, `reason` why it is so, and `next` what follows from it or what to do.
- **[PRG-233]** **Kafka in numbers:** `measured(body)` counts in `Metrics` what `body` does, for Prometheus and others:

  | Name | Labels | What |
  |---|---|---|
  | `kafka_lag_messages` | `group`, `topic`, `partition` | Messages that are not done, of the partitions of this member, every 5 seconds. 0 for one that went to another member |
  | `kafka_handled_total`, `kafka_handling_duration_seconds` | `group`, `topic` | Messages that are done, and how long the block took for each, or for the batch with it |
  | `kafka_retries_total`, `kafka_set_aside_total` | `group`, `topic` | Messages that have to be tried again, and that were set aside |
  | `kafka_rebalances_total` | `group` | How often the partitions of this member changed |
  | `kafka_sent_total`, `kafka_send_failures_total` | `topic` | Messages that were kept, and that were not |
  | `kafka_send_duration_seconds` | `topic` | How long `send` and `send_all` waited |

  A group without a member has no lag here, because nobody is there to say it. An alarm has to ask for the number that is missing.
- **[PRG-234]** **Tests with Kafka:** `collected(given, twice, body)` handles `Kafka` without a server, and gives the result of `body` and what it sent, in order. The messages in `given` are there when it begins. What `consume` and the others have to say are entries of `Log`, as with `client`, so a test can look at them, or writes `with log.ignored`.
  - **As on real servers:** Every topic has three partitions, and a key has the same one as there. Messages without a key go to one partition after the other. The members of a group share out the partitions. A message above 1 MB is `TooLarge`. Trying again, limits of time, setting aside, ten in a row, batches, and streams are those of the rules above, and the time is that of `Clock`, so in `async.simulated` nothing waits.
  - **`twice: true`** gives every message a second time after it was done, as after a crash, so that a test shows whether the block is safe to repeat.
  - **The end:** `consume`, `consume_batches`, and `follow` end when no message is in work anywhere in `body` and none waits for one of them, so a chain of readers comes to its end.
  - **A member that leaves**, because `consume` failed or was cancelled, leaves what it did not finish to the next one, which gets it as for the first time.
  - **Not as on real servers:** Every topic is there, no server is ever away, no partition moves, and nothing is deleted.
- **[PRG-130]** **What a program says about Kafka:** Servers, groups, and partitions change without the code of a program, so `client` writes entries into the log (`[PRG-232]`) whose message begins with `kafka: `, and which say what to do, if something can be done:
  ```text
  WARNING kafka: a server is away server=10.0.0.7:9093 seconds=10 reason="connection refused, because nothing listens there" next="it is tried again without an end"
  WARNING kafka: a group has no place in a topic group=biling topic=orders messages=1204332 begins="with the oldest of them" next="if the group is not new, its name is wrong, or it was away for so long that the servers forgot it"
  INFO kafka: this member reads partitions group=billing members=3 count=2 partitions=["orders/0","orders/3"] messages=18
  ```
  - **Connections:** no server answers for 2 seconds while the program connects; a server is away for 10 seconds, with the reason; it answers again.
  - **Groups:** a group has no place in a topic with messages; partitions came or went, and stayed as they are for 6 seconds; the servers gave the partitions of a member to others, because they did not hear of it.
  - **Messages:** some were deleted before the group read them; a transaction that is still open holds up a partition for 30 seconds; a message is tried again for 5 seconds, went well after that, or was set aside; `consume` ends because of one (`[PRG-228]`, `[PRG-229]`); a block was cut off, or goes on after that (`[PRG-131]`), or after its `within`; messages that no task waited for were not kept when the program ended (`[PRG-134]`).
  - **No flood:** The same is said once a minute at most, and there are at most 30 entries in a minute; the next one says how many were left out. An entry has the names of servers, groups, and topics, places, and reasons. It never has a key, a value, or a password of its own. The reason why a block failed is the text of that failure, of which a notice has the first 300 characters. A log that is slow holds up no message (`[PRG-299]`).
  - **What is wrong now:** `kafka.problems()` gives an array of texts, which is empty if all is well. It has servers that are away for 30 seconds, a group that does not answer or does not hear what is done for 2 minutes, transactions as above, messages that are in work for longer than `within`, and those that failed for a minute (`[PRG-228]`). It is for alarms, and not for whoever decides whether to start the program again: that does not bring a server back. How many messages are left to read is not a problem.
  - **The name:** The servers know the program by the name of its file and that of its machine, such as `billing@billing-7f9c`. A file `main` has the name of its folder, or of the package for `dist/main`.
- **[PRG-131]** **When the work on a message has to end:** As long as one member holds on to a partition that goes to another one, others in the group stand still as well. So the time for that is the same for every program:
  - When its partition is asked for, the block of `consume` has 10 seconds to end. Then it is cut off: it is cancelled as by `async.timeout` (`[EFF-46]`), its `defer` expressions run, and the message comes again to the other member. `consume` goes on with its other partitions.
  - The partition goes at the latest a second after that, also if the function goes on, such as one that only calculates or whose `defer` expression waits. Two members then work on the same message, which nothing can prevent. What such a function finishes does not count as done here.
  - When the servers gave the partition to another member already, because they did not hear of this one, the function is cut off at once.
  - When the system asks the program to stop (`[PRG-05]`), its members begin no more messages, and the functions that run have up to 10 seconds to end, at the same time as the requests of its web servers (`[PRG-18]`). They can still send messages and use everything else. A member without work tells the servers what is done and leaves its group at once. Then `main` is stopped, and what still runs is cancelled with it and comes again. A message that waits for its next try is not waited for. If this takes longer than half a second, a notice says for how many messages each group waits.
  - When `consume` itself ends, by a failure or because it is cancelled, all of its functions are cancelled at once.
- **[PRG-132]** **Messages that come again:** A message that has to wait for its next try goes back to the head of its partition, and its task takes a message of another one. A partition that is asked for goes at once if its message waits like this, and a program that stops does not wait for it. The time counts for this member only: the message comes at once to the one that gets the partition. A message that was cut off (`[PRG-131]`) comes back in the same way.
- **[PRG-133]** **What a failure of Kafka tells:** A failure names the server, topic, or place that it is about, and says what to change. Two mistakes with different repairs have different texts:
  - **Connecting** goes on until `within` is up if a server refuses the connection, does not answer, hangs up, or has a name that nobody knows, because servers can start later than the program. After 2 seconds, a notice says why (`[PRG-130]`). It fails at once if a server refuses the login or its certificate cannot be used.
  - **A certificate** that has expired, that is for another name, or that nobody signed whom this machine trusts are three failures. So are a wrong password, a login of a kind that the server does not take, and one that it wants or does not want. A server that hangs up does so because it is not ready, or because TLS or a login is missing, and the text says both.
  - **A message that was not kept in time** has the reason why its server is away, or how many replicas of the topic are in step, or says that the servers are back but its time was over.
  - **A message that is too large** has its size and its topic. Only the topic says what is too large, up to 100 MB.
  - **A message that cannot be read** (`Damaged`) has its place, and the command with which a person leaves it out.
- **[PRG-134]** **What is sent and read together:**
  - **Read ahead:** A member asks for messages before the program wants them, until 64 MB wait in all of its partitions together. Each message counts with 256 bytes more than it has. Then at most one more answer of each server comes, which has up to 1 MB as it is sent, or one batch. When there is no more room, what waits of a partition that stands still for 5 seconds is forgotten and read again later, so that others go on.
  - **Batches:** Messages that are sent at the same time go together in batches of up to 16 KB, which are compressed with LZ4. A topic refuses a whole batch that is larger than it allows, so small messages are refused only by a topic that takes less than that.
  - **New partitions** of a topic are read after 30 seconds or a little more, from their first message.
  - **At the end:** The end of `client` waits for up to 4 seconds until messages are kept whose tasks were cancelled while they waited. If some are not, a notice says how many, and why.
- **[PRG-295]** **Keys of AWS:** `std/cloud/aws` has the application effect `AwsKeys`, which gives the keys with which requests to AWS and to all servers with the same signatures are signed. `aws.keys(Credentials.new(id, secret, session: None))` handles it with one key. `aws.machine_keys` looks where the tools of AWS look, takes the first place that has some, and fails at once if none has:
  1. `AWS_ACCESS_KEY_ID` and `AWS_SECRET_ACCESS_KEY`, with `AWS_SESSION_TOKEN`. Only one of the first two is a failure.
  2. The role `AWS_ROLE_ARN`, with the token in the file `AWS_WEB_IDENTITY_TOKEN_FILE`, which is read each time.
  3. The profile `AWS_PROFILE`, or `default`, in `~/.aws/credentials` and `~/.aws/config`, or in the files that `AWS_SHARED_CREDENTIALS_FILE` and `AWS_CONFIG_FILE` name. The name, the secret, and the token of a key are from one file: those in the first one, if it has any. A profile can lead to a role with the keys of another one. One that needs a browser or another program fails, and the message says what to do.
  4. The address in `AWS_CONTAINER_CREDENTIALS_FULL_URI` or `AWS_CONTAINER_CREDENTIALS_RELATIVE_URI`, and then the virtual machine, unless `AWS_EC2_METADATA_DISABLED` is `true`.

  - Temporary keys are renewed from five minutes before their end on. One task does so, and all others go on with the old ones. If nobody gives new ones, or only the same ones, it asks again after about 30 seconds. Keys that are over when they come are used, because AWS may still take them, and nobody asks for others before that time either. Without keys that work, tasks wait for the same question, and share its failure. Keys that AWS refuses because their time is over are not used again.
  - An address of a container with `http` SHALL be one of this machine or of the services that ECS and EKS have for this. No answer that points to another address is followed.
  - `aws.region()` is `AWS_REGION`, `AWS_DEFAULT_REGION`, or that of the profile, and `aws.address(service, region)` the address of a service. A region has only small letters, digits, and `-`, because it is a part of the address.
  - The secret and the token are `Secret`s, and in no text that the module makes: `Debug` of `Credentials` has only the name of the key. White space around the three and line ends inside of them, which a terminal puts into a long token, are left out.
- **[PRG-296]** **Signed requests:** `aws.send(request, service, region)` signs a request with Signature Version 4, sends it, and gives its answer. It does not follow an answer that points to another address, so nobody else gets the token of the keys. If AWS says that the time of the keys is over, or refuses the request while its clock is more than four minutes ahead of that of this machine or behind it, nothing was done: the request is sent once more, with other keys or with the time of AWS, which all later requests use too.
  - `aws.sign` only signs, for a program that sends in a way of its own. The signature covers every header but those that something on the way changes, such as `accept-encoding`. For the service `s3`, the path is signed as it is, and the digest of the body goes into a header. `aws.sign_url` puts the signature into the address, for somebody without keys, and panics for one that lives less than a second or more than seven days.
  - `aws.sign_stream` signs a request to S3 whose body is not in memory, in parts of 64 KiB. Each signature builds on the one before, so the server finds out if somebody changed, left out, or moved one.
- **[PRG-33]** **Logs:** `std/observe/log` has the application effect `Log`, whose one operation `write` takes a `LogEntry` with a `level`, a `message`, and `fields`, so the type of a function shows that it logs. `to_standard_error` handles it with `Console`:
  ```ml
  fn place(item: String, count: i32) -> Unit does Log {
    log.info("order placed", fields: [Field.new("item", item), Field.new("count", count)])
  }

  fn main() {
    with log.to_standard_error
    place("tea", 2)
  }
  ```

  | Function | Type |
  |---|---|
  | `debug`, `info`, `warning`, `error` | `fn(String, fields: Array[Field] = []) -> Unit does Log`, an entry with the level `Debug`, `Info`, `Warning`, or `Error` |
  | `Field.new[T: Debug]` | `fn(String, T) -> Field` |
  | `field.name()`, `field.value()` | The name, and the value as `DebugParts` (`[TYP-50]`) |
  | `fields[T, E]` | `fn(Array[Field], fn() -> T does (Log, E)) -> T does (Log, E)` |
  | `to_standard_error[T, E]` | `fn(least: LogLevel = Info, style: LogStyle = ByTerminal, most: usize = 100, fn() -> T does (Log, E)) -> T does (Console, Clock, E)` |
  | `collected[T, E]` | For tests: `fn(fn() -> T does (Log, E)) -> (T, Array[LogEntry]) does E` |
  | `ignored[T, E]` | Writes nothing: `fn(fn() -> T does (Log, E)) -> T does E` |
  | `LogLevel.parse` | `fn(String) -> LogLevel does Fail[String]`. A `LogLevel` has `Encode` and `Decode` too, so a setting can be one (`[PRG-66]`): `debug`, `info`, `warning` or `warn`, and `error` |

  - **Values:** A field takes every value whose type has `Debug`, and what `Debug` hides, the log does not have either. Its JSON is that of `[PRG-298]`, with these differences, because a log is for people, who search it with the names of the code, and no program reads the values back:
    - A variant has the name that it has in the code. One that holds nothing is a text, and any other one an object with this name alone: `"Open"`, `{"Paid": 5}`, `{"Moved": [1, 2]}`, `{"Placed": {"id": 1}}`. So it needs no `tag`, and values without names have a place.
    - A `Map` takes every key. One that is not a text has its `Debug` text as the name.
    - `Some(x)` is `x`, and `{"Some": null}` if `x` is `null`.
    - A type whose `Debug` is written by hand is the text of it, unless it has `debug_parts` too (`[TYP-50]`).
  - **Fields** become JSON only when the handler looks at them, so an entry that is left out costs no more than its message and its array of fields, and waits for no other task. `fields` puts its fields in front of those of each entry of its body, also in tasks that the body starts.
  - **Lines:** `to_standard_error` leaves out the entries below its level, and writes each other one as one line, with one operation of `Console`, so that lines of several tasks do not mix. `JsonLines` is an object with `time`, `level` (`debug`, `info`, `warning`, or `error`), `message`, and `fields`, an object. Only the fields `trace_id`, `span_id`, and `trace_flags` are beside the message, where OpenTelemetry looks for them. `Readable` is the time, the level, the message, and the fields as `name=value`; a name or a value that is not a text of plain characters, and a message with a character that changes the terminal, is written as JSON, in which each such character is a code such as `\u009b`. The characters that change the terminal are U+0000 to U+001F, U+007F to U+009F, the ends of lines U+2028 and U+2029, and those that turn the direction of text: U+061C, U+200E, U+200F, U+202A to U+202E, and U+2066 to U+2069. `JsonLines` has a code for each of them too, because people read such lines in a terminal as well, and the values stay the same. `ByTerminal` is `Readable` if the standard error is a terminal, and `JsonLines` otherwise. Of fields with the same name, the last one counts.
  - **Secrets:** `Secret[T]` of `std/core/secret` hides a value: `Secret.new(value)` makes one, and `secret.reveal()` gives the value. Its `Debug` is `***`, so a record that holds one can be logged, and the log has `"password":"***"`. It has no `Encode` and no `Display`, so a program that puts one into a text, or into JSON for a file or another program, does not compile: `***` in place of the password would lose it. It has `Decode` if `T` has. If its value cannot be read, the failure names the place of the secret, and nothing of what stood there.
- **[PRG-172]** **A log never holds up the program:** A mistake can come thousands of times in a second, and whoever reads the log can be slow or gone.
  - **The same again and again:** Of the entries with the level `Warning` or `Error` and the same message, `to_standard_error` writes `most` in a second. An entry below `Warning` counts as the same only if its fields are those of the last one with its message too, so what a service says of each request is not left out. Only its entries about requests with status 500 and more are errors, of which `most` are written in a second, because a service whose database is gone has nothing else to say. When the second is over, the next entry, or the end of the body, comes after one with the level of those that were left out, the message `the same came too often`, and the fields `message` and `left_out`, their number.
  - **The end of a program** is a line of plain text on the standard error: a panic, or a failure of `main` (`[PRG-05]`). Once the program has written an entry as JSON, it is such an entry too, with its level, all of its lines in `message`, and no fields, so that a program that reads the log can read every line. The same holds for the line about texts that were lost.
  - **Nobody reads it:** Text for the standard error that cannot be written, because it is closed or its disk is full, is lost, and the program goes on (`[PRG-11]`). If it is a pipe or a connection whose reader stops or is slow, one text waits for at most one second, and what is left of it is lost. From then on text is lost without waiting, until there is room again: then a line `nobody read the standard error for a while: 912 texts are lost` comes first. A terminal that a person stopped with Ctrl-S holds the program, as it holds every command.
- **[PRG-299]** **What the library has to say:** The type of a function says all that it does, so no part of the library writes to the standard output or the standard error by itself. What it has to say is an entry of `Log`, and `main` says once where the log goes:
  ```ml
  fn main() {
    with log.to_standard_error
    with kafka.client("one.example.com:9093")?
    http.serve("0.0.0.0:8080", [Route.get("/lag", lag)])?
  }
  ```
  - **Who says something:** `http.serve` (`[PRG-18]`, `[PRG-100]`), `grpc.serve` (`[PRG-237]`), `tcp.serve` (`[PRG-182]`), `kafka.client` (`[PRG-130]`), and `postgres.database` (`[PRG-128]`). So they have `Log` in their type, and a program that wants to hear nothing says `with log.ignored`.
  - **Nobody waits for the log:** Requests, connections, and messages go on while a handler of `Log` is slow, because a task of its own writes what a server or Kafka has to say, one entry after the other. Up to 1,000 entries with 4 MB together wait for it. What comes then is left out, and a warning `entries were left out` says how many. `logged` of a module `observed` is different: it is a part of the request, and waits with it.
  - **The end:** What was said before the function ends is written before it ends, also if it fails or is cancelled. So the last entry of a server is `listens no more`, and that of Kafka can be about messages that were not kept (`[PRG-134]`). The program waits for the handler, as for a `defer` expression (`[PRG-05]`).
  - **A handler that does not go on:** Entries are also written while a server ends, so a handler cannot stop it (`[EXP-36]`). One that does not call `resume`, such as one that fails, ends the program with a panic that names the entry. A handler that cannot write handles that itself, as by writing to the standard error.
  - **A handler that uses the network:** A clause runs outside of its `handle`. So what it says itself, as a handler that sends each entry with Kafka does, goes to the log around it, and never back to itself.
  - **What else is on the standard error** comes from the program, or is why it ended: what it writes with `Console`, `echo`, and `to_standard_error`; a panic that ends it, or a failure of `main` (`[PRG-05]`); that its output cannot be written (`[PRG-11]`), or that texts were lost because nobody read them (`[PRG-172]`); and what a person asks for with `SIGQUIT` (`[PRG-55]`).
- **[PRG-297]** **Work again and again:** `std/observe/jobs` runs a block for as long as its task is not cancelled:
  ```ml
  fn repeated[W: Display, X: Display, Y: Display, Z: Display, E](
    name: String,
    each: Duration,
    longest: Duration = duration"1m",
    body: fn() -> Unit does (Async, Log, Fail[W], Fail[X], Fail[Y], Fail[Z], E),
  ) -> Never does Async, Log, E
  ```
  - The time `each` passes after a run, as a wait of `async.sleep_about` (`[EFF-57]`), so two runs of one job are never at the same time.
  - A failure is no end. The log gets the warning `a job failed` with the fields `job` and `failure`, and the pause doubles with each failure after another one, up to `longest`, or `each` if that is longer. If `each` is nothing, it grows from a millisecond. So a service that is away for a day gives about 1440 entries and not one each second. The first run that works again gives the entry `a job works again`, with the number of those that `failed`, and then the pause is `each` again.
- **[PRG-34]** **Measurements:** `std/observe/metrics` has the application effect `Metrics`, which `in_memory` handles by keeping the numbers in memory. A route of the program gives them to Prometheus with `Metrics.text()`:
  ```ml
  let orders: Counter = Counter.new("orders_total", "Orders placed.", labels: ["item"])

  fn answer(request: Request) -> Response does Metrics {
    if request.path() == "/metrics" { return http.text(Metrics.text()) }
    orders.count(labels: ["tea"])
    http.text("placed", status: 201)
  }
  ```

  | Function | Type |
  |---|---|
  | `Counter.new`, `Gauge.new` | `fn(String, String, labels: Array[String] = [])`, with a name, a description, and the names of the labels |
  | `Histogram.new` | `fn(String, String, Array[f64], labels: Array[String] = []) -> Histogram`, with the upper ends of the ranges as well |
  | `counter.count` | `fn(Counter, by: f64 = 1.0, labels: Array[String] = []) -> Unit` |
  | `gauge.set`, `gauge.move_by` | `fn(Gauge, f64, labels: Array[String] = []) -> Unit` |
  | `histogram.observe` | `fn(Histogram, f64, labels: Array[String] = []) -> Unit` |
  | `in_memory[T, E]` | `fn(most: usize = 2000, fn() -> T does (Metrics, E)) -> T does E` |

  The functions with a metric before the dot have the effect `Metrics`. Their `labels` are the values of the labels, in the order of their names.
  - `Metrics.text()` writes all metrics in the text format 0.0.4 of Prometheus, sorted by name and by the values of the labels. A metric is there from its first change on, so `orders.count(by: 0.0, labels: ["tea"])` puts it there as 0.
  - **Names** are those that Prometheus and OpenMetrics give a meaning: the name of a counter ends with `_total`. No other name ends with `_total`, `_count`, `_sum`, `_bucket`, `_info`, or `_created`, which would be a part of another metric. No label is `le` or `quantile`, starts with `__`, or is there twice.
  - Another name, ends of ranges that do not grow or are no numbers, another number of values than labels, a counter that goes down, and two different metrics with one name are mistakes in the code, and panic.
- **[PRG-173]** **Labels that come from outside** SHALL NOT fill the memory. `in_memory` keeps `most` different values of the labels for each metric. Every other one is counted with those that had no room either, as one number whose only label is `otel_metric_overflow="true"`, as in the SDKs of OpenTelemetry. So the sum over all labels stays right. The values that were there first keep their numbers.
- **[PRG-35]** **Traces:** `std/observe/trace` has the application effect `Trace`. A **span** is a named piece of work with its start and its end, and a trace is all spans of one request, also those of other services:
  ```ml
  fn left(item: String) -> Response does Trace, Http, Fail[HttpError] {
    with trace.span("ask the stock", fields: [Field.new("item", item)])
    with observed.calls_traced
    http.get("http://127.0.0.1:8090/left?item=${urls.encode(item)}")?
  }
  ```

  | Function | Type |
  |---|---|
  | `span[T, E]` | `fn(String, fields: Array[Field] = [], kind: SpanKind = Internal, fn() -> T does (Trace, E)) -> T does (Trace, E)` |
  | `ignored[T, E]` | `fn(fn() -> T does (Trace, E)) -> T does E` |
  | `collected[T, E]` | For tests: `fn(fn() -> T does (Trace, E)) -> (T, Array[Span]) does E` |
  | `context.to_text()`, `SpanContext.parse` | A place in a trace as the header `traceparent` of W3C Trace Context, and back: `fn(String, state: String = "") -> SpanContext does Fail[String]`, where `state` is the header `tracestate`, of which the first entries stay that have 512 bytes together, and nothing if it has characters other than those from U+0020 to U+007E and tabs, which no header could pass on |

  - A span is a part of the span around it, also in a task. It has failed if a failure or a cancelled task leaves it. `Trace.current()` gives the place in the trace, as for a message that goes to another program in a way that the library does not know.
  - A handler of `Trace` can say that a trace is not kept. Then its spans go to nobody, and `Trace.current()` still gives the place, whose `is_kept` is `false`, so that other services do not keep it either.
- **[PRG-174]** **What is observed:** A module `observed` beside a part of the library shows what that part does, with the same three names everywhere: `logged` writes entries, `measured` counts and measures, and `traced` makes spans. Kafka has no `logged`, because `kafka.client` writes its entries (`[PRG-232]`). Each is written with `with` around the code that it is about. The names of the numbers and of the fields of a span are those of the semantic conventions of OpenTelemetry, those of the numbers in the form of Prometheus. Nothing that a stranger can choose freely is a label or the name of a span.
  - **`std/net/http/observed`, for the requests of a service:** The three functions take the `Request` and go around the function of a route. `traced` stands first, so that the entries of the others have the trace:

    | Function | What it does |
    |---|---|
    | `logged` | Writes one entry `request` with the fields `method`, `path` without the query, `status`, and `millis`, measured with `elapsed` and with three digits after the point, with the level `Error` from status 500 on and `Info` below. This entry and all of the body have the field `request_id`, which is the ID of the request (`[PRG-21]`) or else 16 random hexadecimal digits. If the body fails, the answer has status 500, or 503 if the failure `is_temporary`, and says nothing about why, and the text of the failure is in the field `failure`, so that nothing writes it a second time. The field is there for each answer from status 500 on that has a cause (`[PRG-61]`). A panic of the body is such an entry too, with status 500, its message as `failure`, and its calls as `calls` (`[PRG-100]`). So one failure is one entry: the answer that `logged` gives back has no cause any more, and the server writes no other. A request whose task is cancelled gives the entry `request stopped`, without a status |
    | `measured` | Keeps the histogram `http_server_request_duration_seconds` with the labels `http_request_method`, `http_route`, which is `request.route` (`[PRG-61]`) or empty, and `http_response_status_code`, and the gauge `http_server_active_requests` with the first one. A failure counts as the status of its answer, 500 or 503. A request whose task is cancelled is not in the histogram |
    | `traced` | Makes a span of the kind `Server`, whose name is the method and `request.route`, as in `GET /orders/:id`, or only the method for a request without a route, because each path would be a name of its own. It has the route as `http.route`, and is a part of the one that the headers `traceparent` and `tracestate` name. Without them, or if their form is wrong, it starts a trace. Its field `url.path` has at most 1000 characters. All entries of the body have the field `trace_id`. The span has failed from status 500 on, and then has the status as `error.type` too |

    A `Refusal` of the body is an answer for all three (`[PRG-61]`). Any other failure is an answer after `logged`, and goes on after the other two.
  - **For the requests that a program sends:** `with observed.calls_traced` makes a span of the kind `Client` of each request of its body with `Http`, up to the head of the answer, and gives the request the headers `traceparent` and `tracestate`. It has failed without an answer and from status 400 on, and has the address without its query and without a password, also in the text of a failure. A request whose body is written in parts gets the headers too, but no span of its own. Its span is a part of the one around `calls_traced` and not of one inside of the body, because a handler runs where it stands. So it stands after `traced`: in `main`, each call would begin a trace of its own. `with observed.calls_measured` keeps the histogram `http_client_request_duration_seconds` with the labels `http_request_method`, `server_address`, `server_port`, `http_response_status_code`, which is empty without an answer, and `error_type`, which is empty for one below 400. What went wrong, `error.type` in a span, is the status, or without an answer the name of the variant of `HttpProblem`, such as `TimedOut`.
  - **`std/net/grpc/observed`, for the calls that a service answers:** `Service.around(services, wrap)` of `std/net/grpc` puts code around the answer to each call, as `route.around` does for requests. A call for a service that the server does not have never gets there. `logged`, `measured`, and `traced` stand in it, with `traced` first:

    | Function | What it does |
    |---|---|
    | `logged` | Writes one entry `call` with the fields `method`, such as `shop.v1.Orders/Place`, `status`, such as `NOT_FOUND`, `millis`, and `failure` with the `cause` of the status of a call that failed, or else its message. This entry and all of the body have the field `request_id`, as for a request. The level is `Error` if the service did not do its work, which are the codes `Unknown`, `DeadlineExceeded`, `Unimplemented`, `Internal`, `Unavailable`, and `DataLoss`, and `Info` otherwise and for a method that the service does not have. A panic of the body is such an entry too, with the status `INTERNAL`, its message as `failure`, and its calls as `calls`. A call whose task is cancelled, as when the caller left or its time was up, gives the entry `call stopped`, without a status |
    | `measured` | Keeps the histogram `rpc_server_call_duration_seconds` with the labels `rpc_system_name`, which is `grpc`, `rpc_method`, and `rpc_status_code`. A call whose task is cancelled is not in it |
    | `traced` | Makes a span of the kind `Server` with the method as its name, a part of the one that the headers `traceparent` and `tracestate` name. All entries of the body have the field `trace_id`. The span has failed with the codes above, and then has the code as `error.type` too |

    A method that the service does not have is `_OTHER` as a label and as the name of a span, because a stranger can send any.
  - **For the calls that a program makes:** `with observed.calls_logged(longest: Duration = duration"1s")` writes a warning for each call that failed with one of the codes above, and for each that took longer, with the method, the address of the service, the status, and the time. `with observed.calls_measured` keeps the histogram `rpc_client_call_duration_seconds` with the labels of the other side and `server_address` and `server_port`. `with observed.calls_traced` makes a span of the kind `Client`, which has failed with every status but `OK`, and gives the call the headers `traceparent` and `tracestate`. It stands after `traced`, as the one for HTTP does. A call whose answer is a stream is over for them when it has begun.
- **[PRG-175]** **Sending traces:** `observed.traces_sent` of `std/net/http/observed` handles `Trace` and sends the spans to a collector, as OTLP over HTTP with JSON:
  ```ml
  fn main() -> Unit does Http, Async, Clock, Random, Console {
    with log.to_standard_error
    with observed.traces_sent("http://127.0.0.1:4318/v1/traces", "orders", part: 0.1)
    serve()
  }
  ```
  - Its parameters are the URL, the name of the service, `part: f64 = 1.0`, and `headers: Array[Header] = []` that go with each request, as for a key.
  - **Which traces:** A trace whose caller keeps it is kept, and one whose caller does not keep it is not. For one that starts here, the last 7 bytes of its random ID decide, so that `part` of all are kept. Another number than one from 0 to 1 is a panic.
  - **When:** The spans that ended are sent once a second, at most 1000 in one request, and at the end of the body, also when that is stopped. A request may take 5 seconds, and so may everything at the end.
  - **If the collector is away**, does not answer, or answers with 429, 502, 503, or 504, the spans wait, and the pause until the next try doubles, up to 30 seconds. 10000 spans wait at most, and more are lost. Spans that the collector refuses with another status are lost too. None of this stops the program: the log has a warning `traces cannot be sent` when it starts, and an entry when it is over, with the number of the lost spans. If more came at once than can wait although the collector is there, a warning `too many traces came at once, and some are lost` has the number.
- **[PRG-55]** **What every task does:** `std/observe/inspect` has the system effect `Inspect`, with which a native program looks into itself while it runs. `Inspect.tasks()` gives a text for a person:
  ```text
  1204 tasks

  `main` waits for a request, for 180 ms
    src/main.ast:31 in main

  tasks 7, 12, 13, and 1199 more wait for the database, for 2 ms to 9.8 s
    src/orders.ast:14 in orders.latest
    src/main.ast:22 in answer
    src/main.ast:31 in main
  ```
  - Each task that has not ended is there with what it waits for and for how long, or that it runs, and with its calls, as a panic lists them (`[MODE-42]`). For a task that runs, the first line is the one that it is in, also if code there calls nothing and cannot panic, or if it is in the runtime library, which that line called. The numbers are those of `[EFF-43]`. Tasks that do the same at the same place are written once. A task that waits for the tasks of its scope is not named: its calls are at the end of theirs.
  - When the system sends a program with `main` the signal `SIGQUIT`, as Ctrl-\\ and `kill -QUIT` do, the program writes this text to the standard error and goes on, whatever effects `main` has. Tests do not.
  - **Who may see it:** What `Inspect` gives shows the insides of a program: its functions, its files, and how much it has to do. It has no values of the program. The library opens no route for it. A program that answers a request with it SHALL let only the people who run it ask for it. `Inspect` in the row of a function says that it can see this.
  - Only the native target has the module (`[PKG-03]`). Any program can handle the effect itself, as in a test (`[PRG-07]`).
- **[PRG-56]** **Where the processor time goes:** `Inspect.cpu_profile(time)` waits for `time` and gives a profile of what the program did meanwhile, as a file in the format of pprof, which `go tool pprof` and speedscope read:
  ```ml
  fn answer(request: Request) -> Response does Inspect {
    match (request.path(), is_operator(request)) {
      ("/inspect/tasks", true) => http.text(Inspect.tasks())
      ("/inspect/processor", true) => match Inspect.cpu_profile(Duration.seconds(10)) {
        Ok(profile) => file(profile)
        Err(error) => http.text("${error}", status: 503)
      }
      ("/inspect/memory", true) => file(Inspect.memory_profile())
      _ => http.text("", status: 404)
    }
  }
  ```
  - The profile has a sample for each 10 milliseconds that a thread used the processor: the calls of the program and of the standard library, the innermost first. Time in the runtime library is there as `the runtime library`, under the function that called it. At most 128 calls are kept, the innermost ones.
  - One profile is made at a time. Another one fails with `Busy`, and with `NoTimer` if the system gives no timer. Cancelling the task ends the profile.
  - While no profile is made, this costs next to nothing: the program only notes each call into the runtime library.
- **[PRG-57]** **What fills the memory:** `Inspect.memory_profile()` gives the objects that live, as a profile in the same format: how many there are and their bytes, by their types, as in `new Order`, and by the calls that made them.
  - It is made from samples, about one for each 512 KiB that the program takes for objects, so the numbers are estimates. An object that an earlier one was changed into in place keeps the place and the type of that one. The memory of the runtime library itself, such as that of connections, is not in it.
  - Only a program that can call `cpu_profile` or `memory_profile` contains the names that these need, and only its objects are sampled.
  - `Inspect.usage()` gives a record `Usage`: the memory of the whole program, its tasks, its threads and those that run a task, its open files and connections, and for each database of `std/database/postgres`, and each file of `std/database/sqlite`, its open, used, and possible connections and the tasks that wait for one. `inspect.measure()` puts these numbers into `Metrics` (`[PRG-34]`), as gauges whose names start with `asterion_`, right before `http.text(Metrics.text())`. Connections of the program to one database, in several places, count together there, and a database that is closed is not there any more.
- **[PRG-76]** **A debugger:** `asterion debug [<path>] [<arguments>...]` builds a native program and starts the debugger that is installed, gdb or else lldb, with the program and its arguments. The person goes on with the commands of the debugger:
  ```text
  $ asterion debug
  (gdb) break orders.ast:11
  (gdb) run
  Thread 3 "program" hit Breakpoint 1, orders.total (order=Order { id: 7, lines: [Line { name: "tea", count: 2 }] }) at src/orders.ast:11
  11	    sum += part
  (gdb) info locals
  part = 3.0
  line = Line { name: "tea", count: 2 }
  sum = 0.0
  ```
  - **Places:** A breakpoint is at a line of a file, or at a function by the name that a panic gives it (`[MODE-42]`). A step goes from line to line of the program, and passes over the standard library and the runtime library. In gdb, `step` goes into a function that the program gave to a library, as in `orders.map(fn(order) ...)`, and from the end of a scope to the code that opened it. The calls are those of a panic, also those of a task and through a handler.
  - **Values:** A variable is there from its line to the end of its block, with its value as the program writes it: `Sent("Ada", 3)`, `[1, 2]`, `Map { "tea": 4 }`, and a function as its name and its place. A value whose type only the caller of a generic function knows is shown without the names of its fields. An expression such as `order.id + 1` reads fields and calculates as C does; lldb wants `order->id + 1`. In a list of calls, only the start of a long value is shown. A debugger cannot change a variable.
  - **Panics:** The program stops after the message of a panic, in the code that panicked, before anything else happens.
  - **Tasks:** `tasks` lists the tasks with what they do and where, with the numbers of `[EFF-43]`. `task 3` goes to a task, until the program goes on: gdb shows its calls and variables as those of any code, and lldb lists its calls.
  - **Tests:** `--test <text>` runs the first test with the text in `<module>: <name>`, and not `main`.
  - **Editors:** With `--dap`, an editor speaks the Debug Adapter Protocol with it over the standard input and output, for which gdb 14 or later is needed. If there is nothing to debug, the answer to its first request has the messages of the compiler.
  - **What is different:** The program is not optimized, a variable keeps its value longer than it would, and all tasks run on one thread, so that a step stays with its task. It does the same otherwise. Ctrl-C stops the program for the debugger. `asterion build` and `asterion run` do not change.

## 8. Cryptography
- **[PRG-36]** **`std/crypto`** hides bytes with a key, makes digests, and compares secrets, with nothing to choose where one answer is right:
  ```ml
  fn main() -> Unit does Random, Console {
    let key = Key.new()
    let sealed = key.seal("a letter".to_bytes(), bound: "customer 7")
    print_line(key.open(sealed, bound: "customer 7").debug())
  }
  ```

  | Function | Type |
  |---|---|
  | `Key.new` | `fn() -> Key does Random` |
  | `key.seal`, `key.open` | `fn(Key, Array[u8], bound: String = "") -> Array[u8] does Random`, and `-> Option[Array[u8]]` |
  | `key.seal_stream`, `key.open_stream` | The same for a `Stream` (`[PRG-170]`) |
  | `key.derive` | `fn(Key, String) -> Key`: another key for each purpose |
  | `Key.parse`, `key.to_text` | A key from a text, with `Fail[KeyError]`, and back |
  | `Key.from_bytes`, `key.to_bytes` | `fn(Array[u8]) -> Option[Key]`, and back |
  | `digest`, `digest_stream`, `hmac` | See `[PRG-37]` |
  | `is_same` | `fn(Array[u8], Array[u8]) -> Bool`, whose time says nothing about where the two differ |

  - `seal` gives the byte 1, a nonce of 12 random bytes, and what AES-256-GCM makes of the bytes, with its 16 bytes at the end. The program does not see the nonce and cannot choose one, because two results with the same one would show what was sealed. A handler of `Random` that gives the same bytes twice shows it as well, so it is for tests. One key is good for 2^32 calls. `bound` is protected and not in the result. `derive` is HKDF-SHA-256 without a salt, with the purpose as its `info`.
  - Only the native target has it (`[PKG-03]`). What a browser has, `crypto.subtle`, gives every result later, so each of these functions would need `Async` everywhere for the sake of pages. A page that needs it calls it as a foreign function.
  - **Refusing:** A function that checks something says only that it is wrong, not why, except for tokens (`[PRG-41]`). Bytes with the wrong length are `None` or `false`, never a panic. A text that should be a key also says why it is none, because who starts the service has to repair it, and shows nothing of the text.
  - **Keys as text:** The text of a key is its 32 bytes in base64, written with `-` and `_` and without `=`. It is read in both forms of base64, with and without the `=` at its end and with space around it, so what `openssl rand -base64 32` prints is a key. Another text fails with a `KeyError`. A `Key` also has `Decode`, so a setting can be one (`[PRG-66]`).
  - **Secrets:** The types of keys are opaque, have no `Encode`, and their `Debug` text has `***` in place of the key, so neither a log nor JSON nor the message of a failed test shows it. The runtime library overwrites arrays that hold a key or what was opened with one when they are freed. Copies inside `ring` and on the stack may stay, and so does a `String` or an `Array[u8]` that the program makes of a key.
  - **What is not there:** other algorithms for hiding bytes, a nonce as a parameter, agreeing on a secret with the key of somebody else, and encrypted tokens. A program needs them only for a format that others have set, and one that chooses them itself chooses wrongly.
- **[PRG-170]** **Sealing a stream:** `key.seal_stream(bytes, bound: "")` seals bytes that come in parts, such as those of a large file, with one of them in memory, and `key.open_stream(sealed, bound: "")` gives them back:
  ```ml
  fn back_up(key: Key) -> Unit does Files, Random, Fail[FileError] {
    with file = files.write("backup.sealed")?
    for part in key.seal_stream(files.parts("orders.db"))? { file.write(part)? }
  }
  ```
  - What it makes is the format `AES256_GCM_HKDF_4KB` of Tink, which other languages have: the byte 40, a salt of 32 bytes, 7 bytes for the nonces, and segments of 4 KiB. HKDF-SHA-256 makes a key of its own for each stream, with the salt, and `bound` as its `info`. Each segment is sealed with AES-256-GCM, and its nonce has its number and whether it is the last one.
  - So nobody can change a segment, leave one out, change their order, add one, or cut the end off: `open_stream` fails with `WrongKey`. The parts before the wrong one were genuine, and the program has them already. Whether something is missing at the end shows only at the end, so a program keeps what it wrote only if the loop ends without a failure.
- **[PRG-171]** **Changing a key:** The text of a key can have several keys with a `,` between them. The first one seals, and each of them opens. So a service gets a new key without a change of its code: the new key goes in front of the old one in the same variable, and the old one goes when nothing that it sealed is left. `derive` keeps this: the key for a purpose opens what those of all the keys sealed. `to_text` gives all of them, and `to_bytes` the first one. For tokens, `jwt.check` takes several keys (`[PRG-41]`).
- **[PRG-37]** **Digests:** `crypto.digest(hash, bytes)` and `crypto.hmac(hash, key, bytes)` take a `Hash`, which is `Sha256`, `Sha384`, `Sha512`, or, for old formats only, `Sha1`. `digest_stream(hash, stream)` gives the same as `digest` for bytes that come in parts, such as those of a large file, and has the effects of the stream.
- **[PRG-39]** **Keys and signatures:** `std/crypto/keys` has a `PrivateKey` and a `PublicKey` of the kinds `Ed25519`, `P256`, `P384`, and `Rsa`:

  | Function | What it does |
  |---|---|
  | `PrivateKey.new` | `fn(KeyKind) -> PrivateKey does Random` |
  | `key.kind()`, `key.public_key()` | The kind, and the other half |
  | `key.sign` | `fn(PrivateKey, Array[u8], scheme: Option[Scheme] = None) -> Array[u8] does Random` |
  | `key.verify` | `fn(PublicKey, Array[u8], Array[u8], scheme: Option[Scheme] = None) -> Bool`, with the bytes and the signature |
  | `PrivateKey.from_pem`, `PrivateKey.from_der` | From PKCS#8, from PKCS#1 for RSA, and from the form of SEC 1 for `P256` and `P384`, with `Fail[KeyError]` |
  | `PublicKey.from_pem`, `PublicKey.from_der` | From SubjectPublicKeyInfo, and from PKCS#1 for RSA, with `Fail[KeyError]` |
  | `from_bytes` of both, `PublicKey.from_rsa` | From the plain bytes of a kind, and from the two numbers of an RSA key: an `Option` |
  | `to_pem`, `to_der`, `to_bytes` of both, `key.rsa_numbers()` | PKCS#8, SubjectPublicKeyInfo, the plain bytes, and the two numbers |

  - The failure of `from_pem` says what to do about a file that is something else: a key with a password, the other half of a pair, a certificate, or a key of OpenSSH.
  - A `Scheme` is `EdDsa`, `EcDsaFixed`, `EcDsaDer`, `RsaPkcs1(hash)`, or `RsaPss(hash)`, whose salt is as long as the digest. ECDSA has SHA-256 for `P256` and SHA-384 for `P384`, and its two numbers are written one after the other, or as DER. Without a scheme it is `EdDsa`, `EcDsaDer`, or `RsaPkcs1(Sha256)`, which most other programs have for these keys. A scheme that is not for the kind of the key, or an RSA one with `Sha1`, is a panic for `sign`, and `false` for `verify`.
  - `EdDsa` takes no signature of a public key of small order, for which one signature would be right for many messages.
  - An RSA key that signs has 2048 to 4096 bits, and one that checks 2048 to 8192. Its two numbers are odd, and the exponent is at least 3 and has at most 33 bits: with others, no signature would ever be right. One whose private half can be calculated, because the library of a chip made it (CVE-2017-15361), is no key, and neither is one whose numbers do not belong together, so that a damaged file fails when the service starts and not when it signs. The library does not make RSA keys, and `PrivateKey.new(Rsa)` panics: `openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:3072` does.
  - ECDSA and PSS take their random bytes from the system, also when `Random` has another handler, because bytes that somebody can guess would give the key away.
- **[PRG-41]** **Signed tokens:** `std/crypto/jwt` makes and checks JSON Web Tokens (RFC 7519):
  ```ml
  fn who(text: String, key: TokenKey) -> Option[String] does Clock, Fail[TokenError] {
    jwt.check(text, [key], "board")?.subject
  }
  ```

  | Function | Type |
  |---|---|
  | `TokenKey.shared` | `fn(Array[u8], String, id: Option[String] = None, hash: Hash = Sha256) -> TokenKey does Fail[KeyError]`, with a secret that both sides have and the issuer |
  | `TokenKey.signing`, `TokenKey.checking` | `fn(PrivateKey, String, id: Option[String] = None, scheme: Option[Scheme] = None) -> TokenKey`, and the same with a `PublicKey` for a key that only checks |
  | `TokenKey.from_json`, `TokenKey.to_json` | Sets of public keys (`[PRG-176]`) |
  | `Claims.new` | `fn(String, String, Duration) -> Claims does Clock`: a subject, an audience, and how long the token is good |
  | `sign` | `fn(Claims, TokenKey, kind: String = "JWT") -> String does Random` |
  | `check` | `fn(String, Array[TokenKey], String, kind: String = "JWT", needs_end: Bool = true, leeway: Duration = duration"60s") -> Claims does (Clock, Fail[TokenError])`, with the audience |

  - **The key says the algorithm, never the token.** A secret is for HS256, HS384, or HS512, a key of the kind `Ed25519` for EdDSA, which RFC 9864 calls `Ed25519`, `P256` for ES256, `P384` for ES384, and `Rsa` for RS256, or for the other scheme with RSA that `scheme` says. A token that names another algorithm than the key, `none` among them, is not genuine. A secret that is shorter than the digest fails with `TooShort`.
  - **A key belongs to an issuer:** `sign` writes it into the token, and a token is taken only if its `iss` is that of the key that signed it, so with the keys of several issuers none can speak for another one. Claims that name another issuer than their key are a panic, and so is signing with a key that only checks.
  - `check` looks at the signature first. A token that no key made, or whose header has `crit`, fails with `NotGenuine` and nothing else. A key with an `id` takes no token that names another one (`kid`).
  - Then it checks the claims: `Unreadable` if one does not have its form, `Expired` and `NotYetValid` with the time, `NoEnd` for a token without `exp`, `WrongIssuer`, `WrongKind`, and `WrongAudience`. No check but the end can be turned off. When a token was made (`iat`) decides nothing, also if that is in the future, because RFC 7519 says so only of its beginning (`nbf`) and its end: a program that wants no old tokens compares `claims.issued` itself. The other claims come as they were written, a number with all of its digits (`[PRG-141]`).
  - The kind (`typ`) is `JWT`, or missing, unless the program asks for another one, so that a token to renew others is not taken as one to sign in with.
- **[PRG-176]** **Sets of keys:** `TokenKey.from_json(set, issuer)` reads the public keys that an issuer publishes as JSON (RFC 7517), and `TokenKey.to_json(keys)` writes the public halves of those of the program, without secrets that both sides have.
  - `from_json` leaves out what does not check signatures: a key whose `use` is not `sig`, whose `key_ops` do not have `verify`, or whose `alg` is not one for its kind and curve, and with these every key that cannot be read and all after the first 100. So is a key that names another `issuer` than the program, so that who publishes a set cannot speak for another issuer. An RSA key that names no algorithm is for RS256.

## 9. Text in Other Forms
- **[PRG-50]** **CSV:** `std/encoding/csv` reads and writes comma-separated values in the form of RFC 4180 (`[PRG-140]`). A field in quotes keeps its separator, its doubled quotes, and its line ends; `\n`, `\r\n`, and `\r` alone, as old programs write it, end a row and count as a line; a byte order mark at the start and empty lines are left out.
  - `decode` reads each row as a type of the program: a record, by the names in the first line, in any order, or a list or a tuple, by position. With `header: false` there is no such line, and a record has the order of its fields. The text of a field is read as the type wants it: a number, `true` or `false`, a date, or the name of a variant. For a `Value` it is a text, or `Null` if it is empty. A sum type has the column of its `tag` (`[TYP-102]`) for the name of its variant, and one for each field of all variants. The path of a mistake begins with the position of the row, as `line 2, column 5: [0].age: expected a number`.
  - A row has no place for a list, a map, or a record inside, and other programs would not know what stands there. A type with such a field is a panic of `decode` and `encode`, also without any row, which says that each part needs a column.
  - A name that the type needs and the header does not have, and one that the header has twice, are one mistake at the line of the header, and not one for each row. So it is without any row, but an empty text has none. A column that the type does not have is one mistake as well, unless the type takes no notice of others (`[TYP-103]`). Without a header, a row with more fields than the type has is a mistake.
  - `parse` gives a `CsvRow` for each row, with `line`, `values`, and `get(column)`, for columns that are known only while the program runs. All functions take `separator: ';'`.
  - A row with another number of fields than the header is a mistake, because a separator without quotes moves the values after it to other columns. Without a header, `parse` takes rows of any length.
  - Quotes are written where they are needed, also `""` for a row of one empty field, because an empty line is no row. With `guard_formulas: true`, a text that begins with `=`, `+`, `-`, or `@`, also in their wide form (`＝`), or with a tab or the end of a line gets a `'` before it, unless it is a number, so that a spreadsheet does not run it as a formula.
- **[PRG-51]** **Regular expressions:** `std/text/regex` searches and changes text with patterns in the syntax of the Rust crate `regex`. On the native target every pattern of the crate works. A search takes a time that grows at most in proportion to the pattern and the text, whatever they are. `find_all`, `replace`, and `split` search again after each match, so for a few unusual patterns, such as `.*[^A-Z]|[A-Z]`, their time can grow with the square of the text. On JavaScript only patterns that mean the same there work: a pattern that starts with `^` and ends with `$`, with characters, classes such as `[0-9]`, `.`, groups, and one of `*`, `+`, and `?` at most, without `|` or `{}`, and with a `\` only before a sign or a space that then means itself, or before `u{e9}`, so that a text in `${}` works whatever is in it; another pattern fails when it is made and says that only the native target has it.
  - `regex"..."` is a tag (`[EXP-29]`) that makes a `Regex` from its text; when the pattern is written there with no values, the compiler checks it and reports an error where it is written. Another pattern, including one with values, is checked when it is made, and `Regex.parse(text)` checks one that is not in the code. A text in a `${}` stands for itself: each character that means something in a pattern gets a `\`, also a space, which means nothing after `(?x)`, so a text from outside cannot change the pattern. A `Regex` in a `${}` stays a pattern, as a group.
  - `is_match(text)` says whether a part of the text fits, `find(text)` gives the first `Match`, and `find_all(text)` all of them from the left, which never overlap. A `Match` has its `text()`, `start()` and `end()`, counted in characters as `String.take` and `String.skip` count, `group(number)`, where 0 is the whole match, and `named(name)`. Both give `None` for a group that no part of the text stands for.
  - `replace(text, change)` calls a function with each `Match` and uses the text that it gives back, and `split(text)` gives the pieces around the matches.
- **[PRG-285]** **Files under keys:** `std/cloud/storage` has the application effect `Storage`, which code performs that keeps files under a *key* for many programs, in an object storage. `main` chooses where they are: on a server that speaks the protocol of S3, in a folder during development, or in memory for tests. The rest of the program is the same, and so is what it gets:
  ```ml
  fn keep(name: String, letter: String) -> String does Storage, Fail[StorageError] {
    storage.put("letters/${name}", letter.to_bytes(), About.new("text/plain"), only: IfAbsent)?
    storage.download_link("letters/${name}", Duration.minutes(10))?
  }

  fn main() {
    with aws.keys(Credentials.new(Env.variable("STORAGE_KEY")?, Env.variable("STORAGE_SECRET")?))
    with storage.in_s3("https://storage.example.com", "letters", "us-east-1")
    print_line(keep("tea.txt", "Dear Ada")?)
  }
  ```

  | Function | What it does |
  |---|---|
  | `in_s3[T, E]`, `in_folder[T, E]`, `in_memory[T, E]` | Handle `Storage` for the function after them (`[PRG-291]`, `[PRG-292]`, `[PRG-293]`) |
  | `put`, `write[T, E]`, `put_file`, `copy`, `remove` | Writing (`[PRG-287]`) |
  | `get`, `get_stream`, `get_range`, `get_file`, `info`, `find` | Reading (`[PRG-288]`) |
  | `list`, `page` | What is there (`[PRG-289]`) |
  | `download_link`, `upload_link` | Requests that somebody else can send (`[PRG-290]`) |
  | `start_upload`, `put_part`, `part_link`, `uploaded_parts`, `finish`, `cancel` | An object that others send in parts (`[PRG-290]`) |
  | `logged`, `measured`, `traced` of `std/cloud/storage/observed` | What a program does with its storage in its log, its numbers, and its traces (`[PRG-294]`) |

  - The failures are the variants of `StorageError`. After `NotConnected`, `ConnectionLost`, and `TimedOut`, doing the same again is safe. `NotFound`, `Changed`, `NotAllowed`, `TooLarge`, `Damaged`, and `Invalid` say what they are called, `Rejected` has the name that a server gives for every other reason, and `Other` is all else, such as a full disk.
  - A program that handles `Storage` itself imports the types of its operations from `std/cloud/storage/handler`.
- **[PRG-286]** **Keys, and what is said about an object:** A key has 1 to 1024 bytes in UTF-8, no control character, no `/` at the beginning, and no step between two `/` that is empty, `.`, or `..`. It can end with one `/`. Everything else fails with `Invalid` before anything is asked, because a proxy, a browser, or a disk would read it as another key. Two keys are the same if their bytes are: nothing changes capital letters or the form of Unicode.
  - The operations of `Storage` take an `ObjectKey`, which only this check makes. So no operation can ask a server about the key without a text, whose address is that of the whole bucket.
  - `About.new("image/png")` says what the bytes are, with `metadata`, `cache`, `disposition`, and `encoding` if they are given. A name in `metadata` has small letters, digits, and `-`, and is there once. A value of `metadata` can be any text. One with letters beyond ASCII goes to a server in encoded words in UTF-8 (RFC 2047), as AWS and other tools have it, and one with what a header would lose, such as a space at its end, as `UTF-8''` with `%` codes after it (RFC 8187). Both are read again. Every other value stays as it is, also one with `%` in it that another program wrote. In this form, names and values have at most 1900 bytes together, because a server takes 2048 and the mark of `[PRG-291]` is one of them. `attachment(name)` is the `disposition` with which a browser saves the object as a file of this name.
  - A server can refuse a key that others take, such as one with a step of more than 255 bytes, with `Rejected`.
- **[PRG-287]** **Writing objects:** `put` writes bytes, `write` runs a function with a `Writer` for as many bytes as it likes, and `put_file` takes them from a file. An object is there as a whole or not at all: if one of them fails or is cancelled, nothing of it is left, and what was there before stays. Only a program that is killed can leave parts on a server, and a task that is cancelled while the server begins an object in parts can leave one without any.
  - `write` sends parts of 8 MiB, up to `parallel: usize = 4` of them at the same time. These are all that is in memory. The parts of an object that is much larger grow, so that 10,000 are enough, and `size` lets them begin with the right one. What fits in one part is written like `put`. Several tasks can use the `Writer`, and what each of them writes with one call stays together.
  - `only` is a condition: `IfAbsent` for a key without an object, and `IfVersion { version }` for one that has the version that somebody read. If it does not hold, the write fails with `Changed`. Of many that write at the same time with a condition, one does. This needs a server that compares: one that does not is asked for the object first, and only of two writes at the same moment the second one wins there.
  - `copy` has the server copy, with a new `About` if one is given, and otherwise with everything that the server knows of the object, also what `About` does not have. `remove` does nothing if there is no object.
  - The bytes are those that were given. An object that `encoding` says to be packed is not unpacked when it is read.
- **[PRG-288]** **Reading objects:** `get` gives an object with its bytes, and fails with `TooLarge` before it reads one that has more than `most_bytes: usize = 16777216`. `get_stream` is a `Stream` of its bytes with one part in memory, `get_range` some of its bytes, and `get_file` writes it into a file, which stays as it was if something fails.
  - Who reads sees one object from the beginning to the end. If somebody writes another one meanwhile, `get_stream` gives the old one or fails with `Changed`, and never some of both, also with a server that does not compare versions.
  - A connection that is lost in the middle is opened again from the next byte on, 5 times without a new byte.
  - What was read is compared with the sum that the storage keeps, the SHA-256 of an object that was written at once and the CRC-32 of one in parts, and fails with `Damaged` if it is not the same. A stream can only say so at its end. A part of an object has no sum, and neither has an object of another program that gave none.
- **[PRG-289]** **Lists of objects:** `list(prefix)` is a `Stream` of all objects whose key begins with `prefix`, in the order of the bytes of their keys, and asks for a page when the one before is used up. `page` gives one of them, of at most `most: usize = 1000`, with `next` for the parameter `after` of the next one. With `by_folder: true`, all keys that have a `/` after `prefix` are one entry in `folders` for each beginning.
  - If a server does not say where a list goes on that is not whole, it fails, because a program may remove what is not in it. While others write and remove, each key comes at most once, and one that is there from the beginning to the end of the list comes. Whether one that was written or removed meanwhile comes is not known.
  - The beginning can be any text, also one that no key can have. Then nothing is found.
- **[PRG-290]** **Links, and objects that others send:** `download_link` is an address from which anybody can read one object, for 1 second to 7 days, and at most as long as the keys that signed it. `upload_link` is a request with which anybody can write one, and only with the headers that it has, which carry the `About` and the condition. With `size`, it takes only so many bytes. Making a link asks nobody.
  - `start_upload` begins an object that others send in parts with the numbers 1 to 10,000, in any order and from several programs: with `put_part`, or through a `part_link` of its own for each. All parts but the last one have at least 5 MiB. A part that is sent again replaces the first one.
  - `finish` makes the object of the parts that it gets, in the order of their numbers, and fails with `Invalid` if one is missing, too small, or was replaced. Who got no answer from `finish` can call it again: it does nothing as long as the object is the one that it made. `cancel` removes the parts. A `PartUpload` can be kept as JSON, so that another program goes on. A program that takes one from outside compares its key, because it says which object is written. An `id` that no server gives, such as one without a letter or with a step `..`, is that of no upload, and no server is asked for it.
- **[PRG-291]** **A server that speaks S3:** `in_s3(address, bucket, region)` handles `Storage` with `Http` and the keys of `std/cloud/aws` (`[PRG-295]`). `bucket_in_name` is for servers whose address has the bucket in the name, as those of AWS, and `link_address` for links if others reach the server by another name. The server may be silent for `within: Duration = duration"60s"`: a large object takes as long as it needs.
  - What can pass is tried 5 times, with growing pauses of random length: a connection that is lost, no answer, too much to do. Only a part whose answer was lost is sent again, and not the object. If the answer to a write with a condition is lost, the program looks whether the object is its own, for which each has a mark in its metadata that nobody sees. If that cannot be found out, the failure is `Other`, because nobody knows.
  - Each request has a sum of its bytes that the server compares. A bucket that is not there is `Rejected` with `NoSuchBucket`, and not an object that is not there. The name of a bucket has only ASCII letters, digits, `-`, `.`, `_`, and `:`, and does not begin with `.`. Any other one fails with `Invalid` before anything is asked: without a name, the address of an object would be that of another bucket. So does an `address` or a `link_address` that is no URL with `http` or `https`, or that has a query, for a link as well: one without a server would lead to an address of the page that shows it.
  - An answer with other bytes than those that were asked for, with more, or with fewer than the object has there, fails. A server begins its answer to `copy` and to the end of an object in parts before the work is done. If it says neither that it was done nor why not, that is an answer that was lost. What a server has in its answers goes into no request without a check, and no answer that points to another address is followed.
- **[PRG-292]** **A storage in a folder:** `in_folder(path)` handles `Storage` with `Files` for one program at a time. An object is a file at its key, and a file that somebody puts there is an object. What is said about the objects is in the folder `.objects`, which no list has. A file that was changed by hand has another version and no sum.
  - A list goes through the files once for all of its pages: one that follows another within ten seconds can leave out what somebody else put into the folder meanwhile, and not what the program itself wrote before.
  - An object is written beside its place and moved there, so nobody sees a half one, also after a crash.
  - A key can have what no name of a file can, and be the beginning of another one, as `a` and `a/b`. Such characters and names are written with `%` in the name of the file. A step of more than 240 bytes is several folders inside of each other, whose names end with `%+`.
  - The program answers links itself: `FolderLinks.new(address, key)` signs them, and `links.routes(most_bytes: usize = 16777216)` are the routes for the address. The address is one with `http` or `https` and without a query, and another one is a panic. Without `links`, making a link fails with `Invalid`. As a server, the routes refuse a request that says more to the storage than its link, such as another `x-amz-meta-` header. An answer never lets a browser run what somebody else wrote: it has `content-security-policy: script-src 'none'` and `x-content-type-options: nosniff`.
- **[PRG-293]** **A storage for tests:** `in_memory` handles `Storage` without another effect. It is empty at the beginning, and takes and refuses what a server does. The first object is written at the start of 2026, and each other one a second later, so a test gets the same each time. Its links lead nowhere. `failing(key, error)` stands inside of any storage, and lets everything about one object fail.
- **[PRG-294]** **Seeing what happens with a storage:** Three functions in `std/cloud/storage/observed` handle `Storage` with the one around them. `logged(longest: Duration = duration"2s")` writes what fails and what is slow into the log. `measured` has the measurements `storage_operation_duration_seconds`, `storage_bytes_total`, and `storage_failures_total`, with the operation and the failure and never a key, of which there are too many. `traced` makes a span of each operation. None of them has bytes, metadata, or a link, because whoever has a link can use it. That there is no object, and that somebody else wrote it, is no failure for them.
- **[PRG-250]** **Redis:** `std/database/redis` has the application effect `Redis`, which code performs that uses a server of Redis from version 6.2 on, or Valkey. `client` handles it with `Tcp`:
  ```ml
  fn visits(name: String) -> i64 does Redis, Fail[RedisError] {
    redis.increment("visits:${name}")?
  }

  fn profile(id: i64) -> Profile does Redis, Database, Fail[DatabaseError] {
    redis.cached("profile:${id}", After(Duration.seconds(60))) { load(id)? }?
  }

  fn main() {
    with redis.client(Env.variable("REDIS_URL")?)?
    print_line("visit ${visits("Ada")?}")
  }
  ```

  | Function | What it does |
  |---|---|
  | `connect[T, E]` | Handles `Redis` for the function after an address, with `connections: usize = 10`, `wait` and `within`, both `duration"5s"`, and `most_bytes: usize = 67108864` (`[PRG-253]`) |
  | `get`, `get_all`, `set`, `set_if_absent`, `take`, `contains`, `remove`, `remove_all` | Values by key. `set` and `set_if_absent` have `expires: Expiry = Never` |
  | `increment` | Adds `by: i64 = 1` to a number, and gives the sum |
  | `expire`, `time_left`, `keys` | When a key is gone, and a `Stream` of all keys that fit a pattern |
  | `cached[T, E]` | A value that is made if it is not there (`[PRG-254]`) |
  | `ask[T: FromReply]`, `ask_all`, `transaction`, `script[T: FromReply]` | Any command, several at once, several with nothing in between, and a script in Lua (`[PRG-251]`) |
  | `publish`, `listen`, `read` | Messages to those who listen now (`[PRG-255]`), and reading what is in one |
  | `logged`, `measured`, `traced` | What a program does with Redis in its log, its numbers, and its traces (`[PRG-259]`) |
  | `in_memory[T, E]` | For tests: a server in memory (`[PRG-258]`) |

  - The modules `hashes`, `lists`, `sets`, `sorted_sets`, `streams` (`[PRG-256]`), and `locks` (`[PRG-257]`) below it are for these kinds of values.
  - **Values** are of the types with `Encode` and `Decode`. A `String` and an `Array[u8]` are kept as they are, a number as its digits, and everything else as JSON, so other programs and the commands for numbers can use them. What cannot be read as the type fails with `Unreadable`. For a type that takes a text and a number, such as a `Value`, a text of digits is JSON with its quotes.
  - **Ends:** A value is there forever with `Never`, for a time with `After`, until a time with `At`, and as long as the one before it with `Unchanged`. `set` without `expires` takes the end of the old value away.
- **[PRG-251]** **Commands of Redis:** `cmd` is a tag (`[EXP-29]`), as in `redis.ask(cmd"strlen ${key}")`. Its words are the parts of a command, and each `${}` is one part or a piece of one, whatever is in it, and an array as many as it has elements. So no value can become a command.
  - **What is refused:** A command that changes the connection for whoever has it next is not sent, and fails with `BadValue`, whose text says what to use instead: `select`, `multi`, `exec`, `discard`, `watch`, `unwatch`, those for subscribing, `auth`, `hello`, `monitor`, `quit`, `reset`, and all of `client` but questions about it. So does a command without words.
  - **Waiting:** `ask(command, wait: Duration = duration"0s")` lets the server wait, as `blpop` does.
  - **A refusal** of the server fails with `Rejected`, with its word for the reason. In `ask_all`, the other commands are done all the same, and in `transaction` those that the server took. If any was, the failure is `Partly`, with their number. A `transaction` with something that is no command, or on a server that takes none now, does nothing, and fails with `Rejected`.
  - **No values in texts:** `Debug` of a command and `command.text()` have `$1` where a value is. The text of a `RedisError` has no value of the command, although servers repeat them, and no address with its password.
- **[PRG-252]** **What a failure of Redis says:** `RedisError` says what became of the commands:

  | Variant | What happened | What is known |
  |---|---|---|
  | `NotConnected` | No connection could be opened, none was free, or it was lost while commands only read | Nothing was changed |
  | `ConnectionLost` | It was lost, or no reply came within `within`, after a command that changes something was sent | Nobody knows |
  | `TimedOut` | No reply came within `within`, and the commands only read | Nothing was changed |
  | `Rejected`, `BadValue` | The server refused the command, or it was not sent | Nothing was changed, but for a script, which keeps what it did before |
  | `Partly` | One of several commands was refused | The others were done |
  | `Unreadable`, `TooLarge` | The reply has another type, or more than `most_bytes` | The command was done. After several that change something, replies that are too large are a `ConnectionLost`, because the server may not have come to the last ones |
  | `Unhandled` | `streams.consume` gave up an entry (`[PRG-256]`) | The entry is not done |

  - A command only reads if it is one of those that the library knows to change nothing, such as `get`, `hgetall`, and `zrange`. All others, and scripts, count as changing something.
  - `CanRetry` (`[PRG-152]`) follows from this: another try is safe and can help after `NotConnected` and `TimedOut`, and after a `Rejected` of a server that starts, changes its role, or is busy, which began nothing.
- **[PRG-253]** **Connections of Redis:** At most `connections` are used for commands at the same time, in the order in which tasks ask for them.
  - **Beside them** are a connection for each subscription, and one for each command that waits at the server. So workers that wait for work do not stop those who only read a value.
  - **Taking one:** One that was not used for a second, or not since another one was lost, is asked first whether it works. If a connection is lost although it was used before, and the commands only read, they are sent once more over a new one. Others are never sent a second time.
  - **`wait`** is how long a task waits for a connection, also while the server refuses one, as when it starts again. If nobody reached the server for longer than that, everything fails at once with `NotConnected`, and does not wait again, until a task of `client` reaches it. That one tries at least once a second.
  - **Another server behind the address:** After a reply that says that a server only reads, or starts, the connections are closed, because a new one can lead to the server that took its place. A connection is replaced after half an hour.
  - **`within`** is how long commands that are sent together can take, without what they let the server wait. Then their connection is closed. The same goes for replies with more than `most_bytes`, and for a task that is cancelled.
  - **`client`** opens the first connection, and tries for `wait`. A wrong password fails with `Rejected`, and an address that cannot be used with `BadValue`. The text of a failure names the host, and never the password.
  - **The address** begins with `redis://`, or with `rediss://` for TLS, as `tcp.connect` with `tls: true` does (`[PRG-17]`); `valkey://` and `valkeys://` mean the same. `user:password@`, with `%` codes, and `/` with the number of a database can be in it.
  - **One server:** Clusters and the addresses of a Sentinel are not supported. A server of a cluster that does not have a key refuses the command, and the text of the `Rejected` says so. So does the text for a command that the server does not know, as a Sentinel does not.
- **[PRG-254]** **A cache in Redis:** `redis.cached(key, expires) { ... }` gives the value of a key, or what the function gives, which is then kept under the key.
  - It SHALL NOT fail because of Redis: `RedisError` is not in its effects. If the value cannot be read as the type, as after a new version of the program, it is made again and takes the place of the old one. If Redis is away or refuses, the value is made and not kept.
  - Several who ask at the same time may each make the value.
- **[PRG-255]** **Listening:** `redis.listen(topics)` is a `Stream` of `TopicEvent` (`[PRG-120]`): `Listening` at first, and then a `Message` for each one that is published to the topics, which are `Named` or `Like` a pattern. One that fits several of them comes once for each, as the server sends it.
  - When the connection is lost, or nothing comes for 40 seconds although the server is asked, it connects again for as long as that takes, and `Listening` comes again, because messages from meanwhile are missing. It fails if the first connection does, or if the server refuses it.
  - A task that is cancelled while it waits for the next one, as by a time limit, can go on afterwards. If it was in the middle of a message, the connection counts as lost.
  - The end of the loop closes its connection.
- **[PRG-256]** **Streams of Redis:** `std/database/redis/streams` has a log of entries: `add` puts a value at its end, `entries` reads some of it from its start or after an entry, `last` some of it from its end or before an entry, both with the oldest first, `follow` is a `Stream` of what is there after an entry and of everything that comes, and `consume` works on it together with other programs:
  ```ml
  fn consume[X: Display + CanRetry, Y: Display + CanRetry, Z: Display + CanRetry, E](
    stream: String,
    group: String,
    start: GroupStart = Oldest,
    parallel: usize = 10,
    within: Duration = duration"1m",
    retry_for: Duration = duration"15m",
    set_aside: Option[String] = None,
    each: kept fn(StreamEntry) -> Unit does (Async, Fail[X], Fail[Y], Fail[Z], E),
  ) -> Unit does Redis, Async, Clock, Fail[RedisError], E
  ```
  - **Done:** All programs with the same `group` share the entries of a stream. An entry is done when `each` has ended for it, and never before. So none is lost, and one can come twice.
  - **One at a time:** A program has only entries that it works on, at most `parallel`. It says so every ten seconds, so that nobody else begins them, however long `each` takes. If it is not heard of for 30 seconds, others get them. If it hears that somebody else has an entry, it cancels its `each` for it. One that is taken out of the stream meanwhile, as by `most` of `add`, nobody else can get, so its `each` goes on to the end. When it is cancelled, it gives its entries back at once.
  - **Failing:** If `each` fails and the failure `is_temporary` (`[PRG-150]`), or if it takes longer than `within`, it runs again, after pauses that grow from 100 milliseconds to 30 seconds, until `retry_for` is over. It keeps its place of `parallel` meanwhile.
  - **Setting aside:** After that, or at once if the failure is not temporary, the entry goes to the stream `set_aside` with its fields and `failed-stream`, `failed-id`, and `failed-problem`, and is done as soon as it is there. A program that ends in between sets it aside twice. The same happens to one that was begun five times by programs that ended in the middle. Without `set_aside`, `consume` fails with `Unhandled`, and the entry comes again after the next start.
  - **Ten in a row:** If ten entries were set aside and none went well in between, the next one is not, and `consume` fails with `Unhandled`: the fault is most likely not in the entries.
  - **While the server is away,** `consume` and `follow` try again for as long as it takes. If the server lost the group, `consume` makes it again.
- **[PRG-257]** **Locks in Redis:** `locks.alone(name, lives: Duration = duration"30s", wait: Duration = duration"10s", body)` runs a function while no other program runs code under the lock with the name.
  - It waits up to `wait`, and then fails with `NotFree`, and nothing ran. Meanwhile it also asks again if the server is away or only reads, and fails with the `RedisError` at the end.
  - The lock ends `lives` after a program stopped without giving it back, and is kept while the function runs. If that does not work, the function is cancelled where it waits before the lock can end, and `alone` fails with `Lost`. It also fails with `Lost` if the lock turns out to be gone at the end, although the function is done then.
  - `number` is larger for everybody who has the lock later, also after the server lost what it had, as long as its clock is not set back. So what the function writes to can refuse somebody who is late.
  - If the reply to the question for the lock is lost, the program asks again, and finds out whether it has it.
  - The lengths of time are those of the clock that never goes back (`[PRG-14]`).
  - **So many in a time, for all machines together:** `rates.take(key, most: 5, each: duration"15m")` of `std/database/redis/rates` counts one as `Rate.take` does (`[PRG-153]`), and fails with the same `TooMany`, which has the time until there is room. The server counts with its own clock, in one step, so many programs at once never take more than `most`. A key that nobody uses is gone after `each`. If the server is away, that is a `RedisError`, and the program decides whether it goes on without a limit.
- **[PRG-258]** **Redis in memory:** `redis.in_memory` handles `Redis` for tests with a server that is empty at the beginning. It runs the commands behind all functions of these modules, and more that belong to them, and gives the replies that a real server gives, also the refusals. Values end by `Clock`, so in `async.simulated` (`[EFF-24]`) they end with what the code sleeps. It refuses other commands, and scripts of the program, and the text says so. `redis.in_test` gives a test a database of its own on the server that the variable `TEST_REDIS_URL` names, for what needs a real one. It is empty at the beginning, and emptied afterwards. The first database of the server is never touched. The body also has `Async` and `Clock` of the system. Without the variable the test fails, and the message says how to start a server. It has the effect `Test` (`[MOD-30]`), so only a test can call it.
- **[PRG-259]** **Seeing what happens with Redis:** Three functions handle `Redis` with the `Redis` around them. Questions of several tasks still run at the same time, also while one of them listens:
  - `redis.logged(longest: Duration = duration"100ms")` writes a warning for each failure, and for commands that took longer, with how long they waited for a connection. A command stands there as its `text()`, without values. So the log also says why `redis.cached` made a value.
  - `redis.measured` changes `redis_command_duration_seconds` and `redis_failures_total`, by the first word of the command, and `redis_wait_duration_seconds`.
  - `redis.traced` puts a span around everything that is sent together, a part of the one around `traced`, so in a service it stands in the code of a request (`[PRG-174]`), and the other two after `client`. It counts as failed if the server refused one of the commands.
  - **Sessions:** With `sessions.in_redis` (`[PRG-271]`), every machine of a service knows who is signed in. A session is gone when it ends, and `SessionStore.remove_all` finds those of a person, also one that began while an earlier `remove_all` ran. A change of a value and a note that the session was used do not take each other back.
- **[PRG-70]** **SQLite:** `std/database/sqlite` runs SQL on a database in the process of the program, which is one file or only in memory. Code performs `Database` (`[PRG-28]`), and `database` handles it with the system effect `Sqlite`:
  ```ml
  fn main() {
    with sqlite.database("notes.db")?
    database.migrate(tables())?
    let count: i64 = database.query_one(sql"select count(*) from notes")?
    print_line("${count} notes")
  }

  test "a new note is there" {
    with sqlite.in_memory
    // ... `database.migrate` and real SQL, without a file and without a server
  }
  ```

  - `sqlite.database(path, readers: usize = 4, wait: Duration = duration"5s", within: Duration = duration"30s") { .. }` opens a file, and `sqlite.in_memory { .. }` a new database that is gone afterwards.
  - **Values** are stored as `[PRG-216]` says. A `Time` is in UTC as `2026-12-24 09:30:00`, with `.250` or `.250125` after it if there is a part of a second, which is how `current_timestamp` writes it and which sorts by time. A `Date`, `TimeOfDay`, and `LocalDateTime` have the same form. SQLite sorts and adds the text of a `Decimal` as text and as `real`, so amounts that it calculates with are whole numbers of the smallest unit. A number that is not one (`NaN`), a `Time` outside of the years 0 to 9999, and a whole number above the largest `i64` fail with `BadInput` (`[PRG-221]`), and bytes in an array with `BadValue`.
  - **Strict tables:** The columns of a new table take only values of their type, which SQLite does for a `create table` that ends with `strict`. One without it is refused with `Rejected`, and the message says to add it. The program never changes a statement. The types of such a table are `integer`, `real`, `text`, `blob`, and `any`, which takes everything. A table made with `as select` cannot be strict, so it is refused as well: `create table` names the columns, and `insert into .. select` fills them. Text in double quotes is only ever a name.
  - **Transactions** (`[PRG-220]`) that can change something run one at a time. Those of a program take turns in the order in which they came, and for other programs that have the file open it waits. One that is `read_only`, and a stream, wait for nobody.
  - **Connections:** One connection writes and at most `readers` (4) read at the same time, each on a thread for work that blocks, so other tasks run. A query outside of a transaction goes to one that reads. What holds for one connection only is no statement, and is refused with `Rejected`: `attach`, `detach`, and a `pragma` that changes a setting of the connection, such as `foreign_keys`. A migration can have them, and what it sets ends with it. A table made with `create temp table` belongs to one connection as well, so a transaction that makes one also drops it. A statement waits for a connection, and for other programs, for at most `wait`, and may take `within`. If no connection is free, that is `NotConnected`, and if another program is in the way, `Conflict`. A statement that takes longer, or whose task is cancelled, stops soon after, and its changes are taken back.
  - **The file** is made if it is not there, but its folder is not. An empty path and `:memory:` are no files, and fail with `BadValue`: SQLite would give each connection a database of its own that is gone at the end. The file is in the mode `wal`, so that reading goes on while something is written, which keeps two more files next to it while it is open. References are checked (`foreign_keys`), and what a transaction kept is there also after a power failure (`synchronous = full`). Programs that open a new file together wait for each other, for at most `wait`. `vacuum into ${path}` copies a database that is in use into a new file.
  - **Failures** are those of `[PRG-221]`, and none of them is `ConnectionLost`, because there is no connection that could be lost. A reference that is `on delete restrict` is a `ForeignKey` as every other one. The name of a broken rule is the one that Postgres gives it, such as `notes_title_key` for a column `title` that is `unique`, or that of a `create unique index`. SQLite names a `check` by its name or its text, and says no table for it and nothing about a reference. `Rejected` has the name that SQLite gives its code, such as `SQLITE_FULL`. A file that is no database fails with `NotConnected`.
  - **In memory**, there is one connection. A statement outside of an open transaction or stream waits for its end, and fails with `Conflict` where no task can end it meanwhile, as in a simulation. It needs no effect of the system, so tests can use it.
- **[PRG-73]** **Smaller bytes:** `std/encoding/compress` makes bytes smaller and back, in the forms `Gzip` (RFC 1952), `Zlib` (RFC 1950), `Deflate` (RFC 1951), `Zstd` (RFC 8878), and `Brotli` (RFC 7932):
  ```ml
  fn keep_log(lines: Array[String]) -> Unit does Files, Fail[FileError] {
    with file = files.write("server.log.gz")?
    with packed = compress.writer(Gzip, file.writer())?
    for line in lines { packed.write_text("${line}\n")? }
  }
  ```

  | Function | Type |
  |---|---|
  | `pack` | `fn(Format, Array[u8], level: CompressLevel = Usual) -> Array[u8]` |
  | `unpack` | `fn(Format, Array[u8], most_bytes: usize = 16777216) -> Array[u8] does Fail[CompressError]` |
  | `writer[T, E]` | `fn(Format, Writer[E], level: CompressLevel = Usual, fn(Writer[E]) -> T does E) -> T does E` |
  | `unpack_stream[E]` | `fn(Format, Stream[Array[u8], E], most_bytes: usize = 1073741824) -> Stream[Array[u8], (Fail[CompressError], E)]` |
  | `crc32` | `fn(Array[u8], before: u32 = 0) -> u32` |

  - **In parts:** `with packed = compress.writer(Gzip, out)` stands before the code that writes into `packed`, and what is made goes to `out` (`[PRG-123]`). `unpack_stream` reads a stream while its own is read (`[PRG-120]`). At most 1 MiB of the bytes waits in memory, and unpacking gives at most 64 KiB at once.
  - **Limits:** Unpacking stops with `TooLarge` before more than `most_bytes` came out, because a few bytes can stand for very many.
  - **Broken bytes** fail with `Broken` and the reason: bytes of another form, a check that is wrong, an end that is missing, and other bytes after the end. The check and the length that a zstd part can have are compared as well. Several gzip or zstd parts one after another are read as one. Zeros after the end of gzip are left out, because some programs fill up a block with them. A zstd part may need a window of 8 MiB and a brotli one of 16 MiB, as for answers of the client (`[PRG-16]`).
  - **Levels:** `Fast`, `Usual`, and `Small` say how much work packing is. Zstd has only one. It takes about as long as `Gzip`, and gives more bytes than `Gzip` and than the `zstd` of others, so it is for who needs this form. The same bytes, format, and level always give the same result with the same version of the library.
  - Only the native target has this module, as with `std/crypto` (`[PRG-36]`), and those of the next two rules.
- **[PRG-164]** **Zip files:** `std/system/zip` reads and writes files that have many files in them, which come from anywhere:
  ```ml
  fn album(photos: Array[Photo], out: Writer[E]) -> Unit does Fail[ZipError], E {
    with archive = zip.create(out)?
    for photo in photos { archive.add("${photo.name}.jpg", photo.bytes, changed: Some(photo.taken))? }
  }

  zip.open_file("album.zip")?.extract("album")?
  ```

  | Function | Type |
  |---|---|
  | `zip.open`, `zip.open_file` | From an `Array[u8]` to a `ZipArchive[()]`, and from a path to one that reads the file when it is asked |
  | `zip.open_with[E]` | `fn(size: u64, read_at: fn(u64, usize) -> Array[u8] does E) -> ZipArchive[E] does (Fail[ZipError], E)`, for one that is somewhere else |
  | `archive.entries()` | `Array[ZipEntry]` in the order of the file: `name`, `is_folder`, `is_executable`, `size`, `packed_size`, and `changed` |
  | `archive.read(name, most_bytes: 16777216)` | `Array[u8]` |
  | `archive.read_stream(name, most_bytes: 1073741824)` | `Stream[Array[u8], (Fail[ZipError], E)]` |
  | `archive.extract(folder, most_bytes: 1073741824)` | `Unit`, with `Files` and `Fail[FileError]` as well |
  | `zip.pack` | `fn(Array[(String, Array[u8])]) -> Array[u8] does Fail[ZipError]` |
  | `zip.create[T, E]` | `fn(Writer[E], fn(ZipWriter[E]) -> T does (Fail[ZipError], E)) -> T does (Fail[ZipError], E)` |
  | `archive.add(name, bytes)`, `archive.add_stream(name, stream)` | A file, each with `changed: None` and `executable: false` |
  | `archive.add_file(name, path)`, `archive.add_folder(name, path, leave_out: [])` | What is on the disk, with its dates and permissions |

  - **Reading:** Each file is not packed, or packed with deflate or zstd. More than 4 GiB and more than 65535 files are possible, and bytes before the zip file, as in a program that unpacks itself. Only the list of files, of at most 16 MiB, and a part of one file are in memory at a time.
  - **From somebody who means harm:** Two programs SHALL NOT see different files in one zip file, so what the list says and what stands before a file has to be the same. These are failures when it is opened: a list that is not where its end says or has another number of files, a name that is there twice, also as a file and a folder, a file that has a second name in UTF-8 (APPNOTE.TXT 4.6.9) which is another one, two files in the same bytes, and a name that leads out of the folder that it is unpacked into. Such a name is empty or has an empty part, has `.` or `..` between slashes, begins with a `/` or a drive such as `C:`, or has a `\` or a control character. Two forms are not meant so, and are read as what every other program sees in them: `./` at the beginning, as `bsdtar` writes it, is left out, and an entry `./` is no file; and a `\` in a name that a program of Windows wrote, where no name has one, is a `/`. A file with a password or in an unknown form is a failure when it is read, and a link in `extract`. A size or a check that does not fit the bytes is one at the end of the file.
  - **`extract`** makes the folder if it is missing, and gives each file and folder its date, and its permissions if the zip file has them, except that others than the user may write nothing. A file that is there already is replaced in one step, without waiting for the disk as `files.write` does. A link that is there already is replaced by a file or a link with its name, wherever it leads, and nothing is written through one that leads out of the folder. A date in the form of Windows or of Unix counts more than the one of DOS, which has no time zone. A link in the zip file, as `zip -y` and programs of macOS write it, is made after all files, and one that leads out of the folder is a failure, as in a tar file. It fails with `TooLarge` before it writes anything if the files have more than `most_bytes` together.
  - **Writing:** Files are packed with deflate, or not at all if that makes them no smaller. A name that is there twice, or one that `open` would refuse, is a failure. So is a link in `add_folder`, and so are bytes for a name that ends with `/`, which is a folder. If adding a file fails in its middle, the zip file has the others and not this one. Two tasks that add files at the same time are a panic, here and in a tar file, because their bytes would be mixed.
- **[PRG-165]** **Tar files:** `std/system/tar` does the same for tar files, which are read and written from front to back. What a program does with both has the same name:
  ```ml
  for (entry, bytes) in tar.read(compress.unpack_stream(Gzip, files.parts("backup.tar.gz")))? {
    print_line("${entry.name}: ${entry.size}")
  }
  ```

  | Function | Type |
  |---|---|
  | `tar.read[E]` | `fn(Stream[Array[u8], E]) -> Stream[(TarEntry, Stream[Array[u8], (Fail[TarError], E)]), (Fail[TarError], E)]` |
  | `tar.extract[E]` | `fn(Stream[Array[u8], E], String, most_bytes: usize = 1073741824) -> Unit does (Files, Fail[TarError], Fail[FileError], E)` |
  | `tar.create`, `tar.pack`, `archive.add`, `archive.add_file`, `archive.add_folder` | As those of `zip`, with a `TarWriter[E]` |
  | `archive.add_stream(name, size, stream)` | As that of `zip`. The size stands before the bytes in the file |

  - **A `TarEntry`** has a `name` without `./` before it and without `/` at its end, a `kind` (`PlainFile`, `Folder`, `Link(to)`, `HardLink(to)`, or `Special` for a device or a pipe), `permissions`, `size`, and `changed`. Its bytes can only be read before the next entry; asking later is a panic.
  - **Forms:** The forms `ustar`, `pax`, and that of GNU `tar` are read, and the old one before them. A file with holes, and a kind that is not known, are failures. Names that are not UTF-8 are written as in `Files` (`[PRG-113]`), and a name with a zero character that stands for anything else fails with `BadName`. A file that ends in the middle of a head or of a file is not whole. Two blocks of zeros are its end; they can be missing, because some programs do not write them. What comes after them is read to its end and forgotten, so that a wrong check at the end of a `.tar.gz` is found. `ustar` is written, with a head of `pax` for what does not fit into it. It says nothing about users, so the same files make the same bytes. If adding a file fails after its head was written, everything after it fails with `Damaged`, also the end of `create`: what follows would be read as the bytes of this file.
  - **`extract`** makes the same promises as that of `zip`, and also makes links: one whose path stays in the folder, which begins with `..` at most as often as the link is deep. They are made after all files, so no file is written through one. A link whose folder is a link itself is measured from where that one leads. Of a file and a link with one name, the last one counts. A hard link leads to a file of the archive, and the second name of a link is a link to the same place. Files get their permissions, except that others than the user may write nothing.

## 10. Trying Again, Caches, Formats, and Settings
- **[PRG-150]** **What a failure knows about trying again:** `CanRetry` of `std/async` is a trait for the types of failures. `async.retry` asks it (`[PRG-151]`), and so does everything that goes through work by itself, such as a consumer of messages:
  ```ml
  trait CanRetry {
    fn can_retry(self) -> Bool { false }
    fn is_temporary(self) -> Bool { self.can_retry() }
    fn retry_after(self) -> Option[Duration] { None }
  }
  ```
  - **`can_retry`:** Doing it again is safe and can help. Either nothing was done, as without a connection, or doing it twice does no more than doing it once. If nobody knows whether it was done, as after a connection that was lost while a transaction was kept, it SHALL be `false`.
  - **`is_temporary`:** The same thing can work later, because it failed for a reason that is not in what was asked: a service is away, a password was changed, a table is not there yet, a disk is full, the program was not set up right. It may have been done already. Everything with a `can_retry` is temporary.
  - **`retry_after`:** How long the other side asks to be left alone.
  - An `impl CanRetry for OrderError {}` without a function says that trying again does not help. `String`, whole numbers, `Bool`, `Char`, `Never`, `Closed`, and all failures of the library that say only that a value or bytes are wrong have one like that, such as `NumberError`, `TimeError`, `DecodeError`, `UuidError`, and `ZipError`.
- **[PRG-151]** **Trying again:** `async.retry` runs a block, and again if it fails and its failure says that this helps:
  ```ml
  fn retry[T, X: CanRetry, Y: CanRetry, Z: CanRetry, E](
    tries: usize = 5,
    first: Duration = duration"100ms",
    longest: Duration = duration"5s",
    repeatable: Bool = false,
    body: fn() -> T does (Async, Fail[X], Fail[Y], Fail[Z], E),
  ) -> T does (Async, Fail[X], Fail[Y], Fail[Z], E)
  ```
  ```ml
  let book: Book = async.retry(tries: 3) { shop.get("/books/7")? }?
  ```
  - All of `body` runs again, so a block with two requests sends the first one twice if the second one failed. What must not be done twice stands in an `async.retry` of its own.
  - `tries` is how often `body` runs together, and 0 is a panic. The last failure goes on, and so does one for which `can_retry` is `false`, at once.
  - The pause between two tries begins with `first` and doubles up to `longest`. It is a wait of `async.sleep_about` (`[EFF-57]`), so up to half of it is left to chance.
  - If the failure has a `retry_after`, that time passes before the pause. If it is longer than `longest`, the failure goes on at once: nobody is asked earlier than they said, and the program waits no longer than it said.
  - With `repeatable: true`, the program says that doing `body` twice does no more than doing it once, because the other side knows it again by a key. Then `is_temporary` decides in place of `can_retry`.
  - `body` can fail in up to three ways (`[EFF-51]`), each with a `CanRetry`.
  - A task that is cancelled during a pause ends at once. A limit for all tries together is an `async.timeout` around it (`[EFF-46]`). One for each try has to be a failure, as `within` of a client gives, because `body` that gives the `None` of an `async.timeout` has not failed: `async.timeout(...) { ... }.ok_or(TooSlow)?` makes one of it.
- **[PRG-152]** **Which failures of the library can be tried again:** Everything else is `false`. What a login or a right refuses is temporary, because the work is not wrong.

  | Failure | `can_retry` | Why | Also `is_temporary` |
  |---|---|---|---|
  | `HttpError` | `NotConnected`, `InUse`, the status 408, 425, and 429 | The server did not get the request, or did not take it | 401, 403, every status from 500 on, and `Away` |
  | | `TimedOut`, `ConnectionLost`, `Other`, 502, 503, 504, if the request is `repeatable` | Nobody knows whether it was done, but twice is the same as once | the same, if it is not |
  | `EventError`, `SocketError` | `NoAnswer`, as its `HttpError` | What went through a socket may have been done | `NoAnswer`, as its `HttpError`, `Cut`, and `Closed` |
  | `DatabaseError` | `NotConnected`, `Conflict` | Nothing was kept | `ConnectionLost`, `TimedOut`: nobody knows; `Rejected`, unless it is about the values |
  | `RedisError` | `NotConnected`, `TimedOut`, and `Rejected` by a server that starts, changes its role, has no copies, or runs a script | Nothing was changed (`[PRG-252]`) | `ConnectionLost`, a login, no memory, no disk |
  | `LockError` of `std/database/redis/locks` | `NotFree` | Nothing ran | `Lost` |
  | `KafkaError` | `NotConnected` | No message was sent | `TimedOut`: a message may have been kept; `NoTopic`, and `Rejected`, unless the message is too large or not valid |
  | `Status` of `std/net/grpc` | `Aborted`; `Unavailable` and `ResourceExhausted`, if the status is `repeatable` or has a `RetryInfo`, which is its `retry_after` | No server began the call, or it asks for another try | the same two without that; `Unknown`, `DeadlineExceeded`, `Internal`, `Cancelled`, `Unimplemented`, and a login |
  | `StorageError` | `NotConnected`, `ConnectionLost`, `TimedOut`, and `Rejected` by a server that has too much to do | An object that is written or removed twice is the same (`[PRG-291]`) | `NotAllowed`, `Other`, and a bucket that is not there |
  | `AwsError` | `NoKeys`, `NoAnswer` | Asking changes nothing | `NotSet` |
  | `TcpError` | `Refused`, `InUse`, `TimedOut` | There was no connection yet | all others but `TooLong` and `NotText` |
  | `CallProblem` | `Refused` with 408, 425, or 429, and `Unreachable` with `repeatable` | The service did not take the call, or the operation only reads | `Unreachable`, `Denied`, `OtherVersion`, and a status from 500 on |
  | `OAuthError` | `NoAnswer`, as its `HttpError` | | `NoAnswer`, as its `HttpError`; `Refused` with `server_error`, `temporarily_unavailable`, or `invalid_client` |
  | `ProcessError` | nothing | Only who wrote the program that ran knows | `NotFound`, `NotAllowed`, `NoFolder`, `TookTooLong`, `Other` |
  | `EnvError`, `SettingsError` | nothing | It stays so until somebody changes it | always |
  | `FileError` | nothing | A moment later the disk is as full, and a part can be written already | `NoSpace`, `NotAllowed`, `Other` |
  | `InspectError` | `Busy` | Another profile is being made, and is over after a while | |
  | `TooMany` of `std/async/rate` | always | Nothing was done, and `retry_after` is known | |

  - `HttpError.repeatable` says whether sending the request again does no more than sending it once: its method is not `Post` or `Patch` (RFC 9110), or it has the header `idempotency-key`. `response.read_json()` does not know the request, so its failures are not `repeatable`.
  - A 503 does not say that nothing was done, also with a `retry-after`: a proxy gives both when it loses the server that works on the request.
  - A server that points to another address may have done what was asked, as with 303 after a `Post`. So if a request that is not `repeatable` was sent on, and the last server refuses the connection, is not found, or answers with 408, 425, or 429, the failure is `Other`.
  - `Status.repeatable` is true if no server began the call: there was no connection, the server ended the stream with `REFUSED_STREAM`, or a proxy answered with the status 429. A connection that broke during a call also gives `Unavailable`, and is not `repeatable`. Neither is a message that was larger than this side takes, because the server did its work before that.
  - A sign-in with OAuth sends a code that works once. What fails after that, such as asking for the keys, is a `NoAnswer` that cannot be tried again.
  - The `retry_after` of an `HttpError` is the header `retry-after` of the answer, as whole seconds or as a date. A date counts from the header `date` of the same answer, so it does not matter whether the clocks of the two machines agree. Without that header, or if it cannot be read, it is `None`.
- **[PRG-153]** **So many in a time:** `Rate` of `std/async/rate` limits how often something may happen for each key, such as the name in a sign-in or the address of a caller:
  ```ml
  fn new(most: usize, each: Duration, keys: usize = 100000) -> Rate does Async
  fn take(rate: Rate, key: String) -> Unit does (Async, Clock, Fail[TooMany])
  fn wait(rate: Rate, key: String) -> Unit does (Async, Clock)
  ```
  ```ml
  let logins = Rate.new(most: 5, each: duration"15m")
  // ... in the route
  logins.take(name).map_err(fn(problem) http.refusal(429, "${problem}"))?
  ```
  - In every stretch of time as long as `each`, at most `most` are counted for one key, wherever the stretch begins.
  - `take` counts one, or fails with `TooMany { wait }` and counts nothing. `wait` is how long it takes until the next one may be counted.
  - `wait` counts one, and first waits until it may. Tasks that wait for the same key get their turn in the order in which they came. One that is cancelled leaves the line and counts nothing.
  - The time comes from the clock that never goes back (`[PRG-14]`).
  - **Keys from outside:** A key whose times are all over is forgotten. At most `keys` keys are kept, where a key counts as one more for each KiB of its text. When there are more, one that nobody used for a long time is forgotten, so it begins anew. So whoever sends a new key with each request cannot fill the memory, and has to send `keys` requests to begin anew once.
  - `most`, `each`, or `keys` of zero is a panic. A `Rate` is a value that tasks share. It counts in this program only: two copies of a service count on their own.
- **[PRG-154]** **Values in memory:** `Cache` of `std/async/cache` keeps values by key, so that a program does not ask for the same thing again and again:
  ```ml
  fn new[K: Ord, V, X](most: usize, lives: Duration) -> Cache[K, V, X] does Async
  fn get[K: Ord, V, X, E](cache: Cache[K, V, X], key: K, make: fn() -> V does (Async, Fail[X], E)) -> V does (Async, Clock, Fail[X], E)
  fn remove[K: Ord, V, X](cache: Cache[K, V, X], key: K) -> Unit does Async
  fn clear[K, V, X](cache: Cache[K, V, X]) -> Unit does Async
  ```
  ```ml
  let books: Cache[u32, Book, HttpError] = Cache.new(most: 1000, lives: duration"1m")
  let book = books.get(id) { shop.get("/books/${id}")? }?
  ```
  - `X` is what can go wrong when a value is made, and `Never` if nothing can: then `get` gives the value itself (`[EFF-54]`).
  - A value is there for `lives` after it was made, by the clock that never goes back. With `lives` of zero nothing is kept, and only tasks that ask at the same time share a value.
  - **Once for all:** If there is no value, the first task that asks runs `make`, and those that ask meanwhile wait and get the same value. If `make` fails with an `X`, they get the same failure, and nothing is kept: whoever asks after that runs `make` again. To keep a failure as well, make it a value, as in `Cache[u32, Result[Book, HttpError], Never]`. If the task is cancelled, or `make` ends in another way, the next one that waits runs its own `make`.
  - **Full:** When there are more than `most` values, one goes that nobody used for a long time, and never the one that was just made. Values whose time is over go little by little when others are added. `most` of 0 is a panic.
  - **Old values:** `remove` takes the value of a key away, and `clear` all of them. A value that is made at this moment goes to the tasks that asked for it already, and is not kept, because it can be from before the change. Whoever asks after `remove` gets a value that was made after it.
  - Asking for a key inside of `make` for the same key would wait forever, and is a panic. Two `make` that ask for the keys of each other do wait forever, as two tasks do that each have a lock that the other one wants.
- **[PRG-155]** **Values that know how long they are good:** `get_if` is `get` for values with an end of their own, such as a token:
  ```ml
  fn get_if[K: Ord, V, X, E](
    cache: Cache[K, V, X],
    key: K,
    is_good: fn(V) -> Bool,
    make: fn(Option[V]) -> V does (Async, Fail[X], E),
  ) -> V does (Async, Clock, Fail[X], E)
  ```
  - A value for which `is_good` says no is made anew. `lives` of the cache counts as well.
  - A task that waited for the value of another one, for which its own `is_good` says no, asks again. So there is never more than one `make` for a key at the same time, unless the key was removed.
  - `make` gets the value that was there, if `lives` is not over. It can give it back if whoever makes new ones is away, so that an old answer takes the place of none.
- **[PRG-67]** **TOML and YAML:** `std/encoding/toml` reads and writes TOML 1.0, and `std/encoding/yaml` YAML 1.2.2 (`[PRG-140]`).
  - **TOML:** All of the format is read. Whole numbers and those with a point are two types, and dates and times are `Moment`s in one form: a `T` before the time and a `Z` or an offset in capital letters. A whole number can be larger than an `i64`, and is a mistake where the type of the program cannot hold it. Writing gives tables `[a.b]` and arrays of tables `[[a.b]]`, with inline tables inside of lists that have other elements too, and fields without a table first, because everything after a header belongs to it. `Decode` reads `Date`, `TimeOfDay`, `LocalDateTime`, and `Time` from a `Moment` and from a text.
  - **YAML:** The reader goes through the text once, by the grammar of the specification: block and flow lists and maps, the five forms of a scalar with their folding, properties, anchors, directives, and several documents, which `parse_all` reads. `parse` and `decode` take one, and a second one is a mistake. The core schema decides what a plain scalar is, so `no`, `on`, and `0b1` are texts. The tags `!!str`, `!!int`, `!!float`, `!!bool`, `!!null`, `!!seq`, `!!map`, `!!set`, `!!omap`, and `!!binary` are read, and another tag is a mistake at its place, because it names a type of another program.
  - An alias stands for a copy of the value of its anchor. All aliases of a text together stand for at most 10000 values, so that a small text cannot become a large value. The merge key `<<` of YAML 1.1 is read, because files of Compose and of CI have it: a name in the map itself goes first, then the earlier map.
  - A list or a map as the name of a field is a mistake, because a `Value` has none. A name can have any length, and one of more than 1000 bytes is written after a `?`, as the specification asks. A nested list may have the indent of its name, as `- ` below `name:` is often written. The closing `]` or `}` can have any indent. A tab cannot indent.
  - `yaml.encode` writes lists and maps by indent, a text over several lines with `|`, and a text plain if the reader takes it for the same text, and in quotes otherwise, such as `"no"` and `"1.0"`. `"no"` has quotes for the readers of YAML 1.1.
- **[PRG-66]** **Settings:** `std/system/settings` fills a record type of a service through `Decode` from the sources that the program names: default values, files in TOML, YAML, or JSON, environment variables, and the command line. A later source replaces what an earlier one says:
  <!-- with
import std/encoding (Decode)
-->
```ml
  type Config = { host: String, port: u16, token: Secret[String], log_file: Option[String] }
    deriving (Decode)

  fn config() -> Config does Env, Files, Fail[SettingsError] {
    Settings.new()
      .default(.host, "localhost")
      .default(.port, 8080)
      .file("shop.toml", optional: true)
      .env("SHOP")
      .arguments()
      .read()?
  }
  ```
  | Function | Type |
  |---|---|
  | `Settings.new[T: Decode]` | `fn() -> Settings[T]`: no source yet |
  | `default` | `fn[T: Decode, V: Encode](Settings[T], FieldOf[T, V], V) -> Settings[T]`, for a field (`[EXP-67]`); `.pool.size` is in the record `pool` |
  | `default_secret` | `fn[T: Decode, V: Encode](Settings[T], FieldOf[T, Secret[V]], V) -> Settings[T]`: the same for a field with a `Secret`, whose default stands in the code, where everybody can read it |
  | `file` | `fn[T](Settings[T], String, optional: Bool = false) -> Settings[T] does Files`: the end of the name says TOML, YAML, or JSON; an `optional` one that is not there says nothing |
  | `text` | `fn[T](Settings[T], String, String) -> Settings[T]`, with the name of a file and its text |
  | `env` | `fn[T](Settings[T], String) -> Settings[T] does Env`, with the prefix |
  | `arguments` | `fn[T](Settings[T]) -> Settings[T] does Env`: the arguments of the program |
  | `read[T: Decode]` | `fn(Settings[T]) -> T does Fail[SettingsError]` |
  | `SettingsError`, `SettingsProblem` | `{ problems: Array[SettingsProblem] }`, whose `Display` has a line for each, and `{ source: String, place: String, problem: String }`, whose `Display` is `source: problem` or `source: place: problem` |

  - **The settings** are the fields of `T`, which `shape` of `Decode` names (`[TYP-56]`), also those that are an `Option`. Files use their names for the outside (`[TYP-67]`), `default` those of the code, and variables and options the words of these, so `databaseUrl` is `SHOP_DATABASE_URL` and `--database-url` too. A field of a record inside the record is a setting of its own, at most 8 records deep. Objects of several sources are put together field by field, and everything else is replaced.
  - **Default values** are values of the language, each with its field, so that a setting without one can be left out and is told when it is missing. The compiler checks the name and the type. A value that a check of its type refuses is a problem of the source `defaults`.
  - **Where a mistake is:** For a value or a name in a file, `place` begins with its line and column, and all mistakes of all sources are told at once: `shop.toml: line 3, column 8: pool.size: expected a number, found a string`.
  - **Names that no field has** in a file are problems, with the name that is most like them, unless the type takes no notice of them (`[TYP-103]`), as one does that reads its part of a file that other programs use as well.
  - **Environment:** The variable for `database_url`, and for `url` in the record `database`, is `SHOP_DATABASE_URL` with the prefix `SHOP`; the prefix can be written with its `_`. The shape of the field says how the text is read: a text as it is, also for a `Date`; a number; a `Bool` from `true` or `false`; and a variant of a type whose variants hold nothing from its name, as in `[PRG-52]`. An array or a set of these is its values with commas between them, as in `80, 443`: a space beside a comma does not count, no value has a comma in it, and an empty text is no value. A map, a list of records, and every other value has no text here and stands in a file: a variable for one is a problem that says so. An empty variable is `None` for an `Option`. A variable that is not set says nothing.
  - **Command line:** `--database-url x` and `--database-url=x` are read in the same way, and `_` and `-` are the same in a name. A `Bool` may stand without a value, for `true`. A value that begins with `--` needs the `=`. An unknown name with what may be its value, a value that is missing, and an argument that is no option are problems.
  - **All problems at once:** `read` fails with all problems of all sources. Each says where the value came from: `defaults`, the path of a file, `environment variable SHOP_PORT`, or ``command line `--port` ``. For a mistake of a whole record whose fields come from several sources, that is `settings`. A setting that is nowhere is told with the ways to give it, as in ``settings: `token` is missing: set `SHOP_TOKEN` or give `--token` ``. If a whole source cannot be read, nothing is told to be missing. No problem holds the text of a `Secret` (`[PRG-33]`).

## 11. Accounts
- **[PRG-72]** **Sessions:** `std/web/sessions` says what a service remembers of a browser: who is signed in, and what belongs to the visit. Code performs the application effect `Session[T]`, where `T` is what the program keeps, and a function around the routes handles it. The rules from `[PRG-270]` to `[PRG-275]` say the rest:
  ```ml
  fn me(_request: Request) -> Response does Session[Unit] {
    match Session.current() {
      Some(found) => http.text("you are ${found.person}")
      None => http.redirect("/in")
    }
  }

  fn service(key: Key) -> Array[Route[(Clock, Random)]] {
    let settings = SessionSettings.new(key)
    [Route.get("/me", me)] |> Route.around(_, fn(request, next) {
      with sessions.in_cookie(settings, request)
      next()?
    })
  }
  ```

  | Function | Type |
  |---|---|
  | `Session.current`, `start`, `stop` | `fn() -> Option[SignedIn]`, `fn(String) -> Unit`, `fn() -> Unit` |
  | `Session.data`, `keep`, `update` | `fn() -> Option[T]`, `fn(T) -> Unit`, `fn(kept fn(Option[T]) -> T) -> Unit` |
  | `Session.flash`, `take_flash` | `fn(String) -> Unit`, `fn() -> Array[String]` |
  | `Session.form_token`, `is_form_token` | `fn() -> String`, `fn(String) -> Bool` |
  | `SessionSettings.new` | `fn(Key, name: String = "session", idle: Duration = duration"7d", longest: Duration = duration"30d", https_only: Bool = true, same_site: SameSite = Lax) -> SessionSettings` |
  | `in_cookie[T: Codec, E]` | `fn(SessionSettings, Request, since: Option[fn(String) -> Option[Time] does E] = None, fn() -> Response does (Session[T], E)) -> Response does (Clock, Random, E)` |
  | `in_store[T: Codec, E]` | The same without `since`, and with `SessionStore` in its effects |
  | `in_memory[T, E]` | `fn(most: usize = 10000, fn() -> T does (SessionStore, E)) -> T does E` |
  | `in_database[T, E]`, `in_redis[T, E]` | `fn(fn() -> T does (SessionStore, E)) -> T does (Database, E)`, and with `Redis` |
  | `migration` | `fn() -> Migration`, the table of `in_database` |
  | `check_form[T]` | `fn(Request) -> Unit does (Session[T], Fail[Refusal])` |

- **[PRG-270]** **What a session holds:** A session begins with the first `Session.start`, `keep`, `update`, or `flash`, so a visitor who is not signed in can have one, and a browser for which nothing is kept has none.
  - **Signing in:** `start` gives the session a new name each time, so a name that somebody knew before is worth nothing. What was kept for a visitor stays, as a basket does, and also what the same person kept. What another person kept goes.
  - **Signing out:** `stop` ends the session with all that is in it.
  - **A value that does not fit `T` any more**, as after an update of the program, is `None` in `data`. The person stays signed in.
  - **Messages:** `take_flash` gives the messages of `flash` once. The last ten are kept.
  - **The cookie** is `__Host-session`, which only this host can set, with `Secure`, `HttpOnly`, and `SameSite=Lax`, and `session` without `Secure` if `https_only` is `false`. An answer that sets it has `cache-control: private` if it says nothing itself, and in place of `public`. An answer in parts begins after what changes the session, or the browser does not hear of it.
- **[PRG-271]** **Where a session is:** The routes do not know it.
  - **In the cookie:** `in_cookie` puts all of it into the cookie, sealed with a key that comes from that of the service. If a cookie would have more than 3900 bytes, the request gets 500.
  - **In a store:** `in_store` puts 32 random bytes into the cookie, and the session goes to `SessionStore`. A store sees only the SHA-256 digest of these bytes as `id`, so who reads it cannot sign in. With more than 64 KiB, the request gets 500.
  - **A store that does not answer:** Every operation of `SessionStore` can fail, so its handler stands in `main`, and only the request that needs it ends: with 503. The reason for it, as for a session that is too large, is for the log, as `Refusal.with_cause` keeps it.
  - **`in_database`** uses the table `web_sessions` in Postgres and SQLite, and each new session removes up to 100 that are over. **`in_redis`** lets Redis remove them at their end. In **`in_memory`**, one that is over makes room first, then that of a visitor, and then the one of a person that ends first.
- **[PRG-272]** **How long a session lives:** It ends when nobody used it for `idle`, and at the latest `longest` after the person signed in. That it was used is noted at most once in each 24th part of `idle`, so most answers set no cookie and most requests write nothing. A session that the settings of now would have ended is over, also if it was begun with longer ones. The key can have older ones behind it (`[PRG-171]`), and what they sealed still counts: sessions, and forms that are open.
- **[PRG-273]** **Two requests of one browser at the same time:**
  - `Session.keep` puts its value in place of what is there, so the one that comes later wins. In a store, `Session.update` gives its function what is there at that moment, and loses nothing: the function runs again if another request was faster. A message of one request and a value of another both stay.
  - In a cookie, each request has what the browser sent, and the browser keeps the answer that comes last. So a change of the other request is lost, also with `update`, and an answer that was on its way while the person signed out can bring the session back until it ends. A program for which this matters uses `in_store`.
  - What a request keeps in a session that another one ended meanwhile is gone with it, and brings nothing back.
- **[PRG-274]** **Signing a person out everywhere:** With a store, `SessionStore.remove_all(person)` ends all their sessions at once. With a cookie, the program keeps a time in the account and gives it with `since`: a session that began before it does not count. Nor does one that began more than a minute after now, because the clock was wrong then. Who signs in after it, also in the same request, is signed in.
- **[PRG-275]** **Forms:** `Session.form_token()` is a text for a hidden field `form_token`, and `check_form` refuses with 403 a form that does not have one for the same browser, in the field or in the header `x-form-token`. The text is another one each time. For somebody who is signed in it belongs to the session, and for a visitor to a cookie of their browser, so it does not count after signing in. `around.same_site` (`[PRG-61]`) needs no field, and is enough where the headers of browsers arrive.
- **[PRG-71]** **OAuth 2 and OpenID Connect:** `std/web/oauth` and the modules below it sign people in with an account at a provider, check the tokens of requests to an API, and get tokens for requests to other services, as RFC 9700 asks for. The rules from `[PRG-276]` to `[PRG-284]` say the rest:
  ```ml
  fn google(id: String, secret: Secret[String], key: Key) -> SignIn {
    let app = App.new(Provider.google(), id, secret: Some(secret))
    SignIn.new(app, "https://shop.example.com/in/back", key)
  }

  fn routes(google: SignIn) -> Array[Route[(OAuth, Clock, Random, Session[Unit])]] {
    sign_in.routes(google, "/in", fn(_, found) match found {
      Ok(found) => {
        Session.start(found.person.key())
        http.redirect(found.to)
      }
      Err(problem) => Fail.raise(sign_in.refusal(problem))
    })
  }
  ```

  | Function | Type |
  |---|---|
  | `Provider.google`, `github`, `apple` | `fn() -> Provider` |
  | `Provider.microsoft`, `auth0`, `openid`, `keycloak` | `fn(String) -> Provider` with a tenant, a domain, and an issuer, and `keycloak` with an address and a realm. An issuer or an address that is no URL with `http` or `https` is a panic, and so is `App.new` with an empty id |
  | `Provider.new` | `fn(String, start: String, tokens: String, keys: Option[String] = None, user: Option[String] = None, scopes: Array[String] = [], secret_in_form: Bool = false) -> Provider`, for one without OpenID Connect |
  | `App.new`, `with_key` | `fn(Provider, String, secret: Option[Secret[String]] = None) -> App`, and `fn(App, TokenKey) -> App`, whose issuer is the id |
  | `App.apple_app` | `fn(String, String, PrivateKey, String) -> Option[App]`, with the id, the team, the key, and the id of the key |
  | `oauth.client[T, E]` | `fn(fn() -> T does (OAuth, E)) -> T does (Http, Async, Clock, Random, E)`, the handler of `OAuth` |
  | `SignIn.new` | `fn(App, String, Key, scopes: Array[String] = [], more: Array[(String, String)] = [], renewing: Bool = false, lives: Duration = duration"10m", pushed: Bool = false) -> SignIn` |
  | `sign_in.routes[X: Display, E]` | `fn(SignIn, String, kept fn(Request, Result[Returned, OAuthError]) -> Response does (OAuth, Clock, Random, Fail[Refusal], Fail[X], E)) -> Array[Route[(OAuth, Clock, Random, E)]]` |
  | `sign_in.refusal`, `sign_out` | `fn(OAuthError) -> Refusal`, and `fn(App, Option[Secret[String]], String) -> Response` with the ID token and the address to go to |
  | `sign_in.check`, `person_of` | `fn(App, Secret[String], nonce: Option[String] = None) -> Person` for an ID token that somebody else asked for, and `fn(App, Tokens) -> Person`, which asks the provider |
  | `Guard.new`, `Guard.asking` | `fn(Provider, String, leeway: Duration = duration"60s") -> Guard` and `fn(App, String, lives: Duration = duration"30s") -> Guard`, with the name of the API |
  | `bearer.required[E]`, `needs`, `access_of` | `fn(Guard, Request, fn() -> Response does (Bearer, E)) -> Response does (OAuth, Clock, Fail[Refusal], E)`, `fn(String) -> Unit does (Bearer, Fail[Refusal])`, and `fn(Guard, Request) -> TokenAccess` |
  | `TokenService.new`, `token` | `fn(App, String, scopes: Array[String] = [], more: Array[(String, String)] = []) -> TokenService`, and `fn(TokenService) -> Tokens` |
  | `tokens.sent_to[T, E]` | `fn(TokenService, fn() -> T does (Http, E)) -> T does (Http, OAuth, Clock, E)` |
  | `Tokens.renewed`, `revoke` | `fn(Tokens, App) -> Tokens`, and `fn(Tokens, App) -> Unit` |
  | `Tokens.seal`, `Tokens.open` | `fn(Tokens, Key) -> String does Random`, and `fn(String, Key) -> Option[Tokens]` |
  | `tokens.on_device[E]` | `fn(App, Array[String], fn(DeviceCode) -> Unit does E) -> Tokens` |
  | `Pretend.new`, `pretend.oauth[T, E]` | `fn(App, Array[String], Array[Person], lives: Duration = duration"10m") -> Pretend` with the addresses to come back to, and `fn(Array[Pretend], instead: Option[fn(Request) -> Option[Response] does E] = None, fn() -> T does (OAuth, Http, E)) -> T does (Async, Clock, Random, E)` |

  - Only the native target has these modules, as with `std/crypto` (`[PRG-36]`).
- **[PRG-276]** **Secrets:** The secret of an app, the tokens, and the ID token are `Secret`, so no log, no failure, and no trace has them, and JSON with one does not compile. `Tokens.seal` makes a text of tokens for a store, which only `Tokens.open` with the key reads. A failure of a request to a provider has its address and its status, and never the form that was sent or the body that came. The address of a provider or of a service is shown without a password that somebody wrote into it (`[PRG-192]`), and nothing is asked there. An app with a key (`with_key`) sends no secret at all: it signs a token for one minute, for the issuer of the provider alone, or for the address at Microsoft, which takes nothing else.
- **[PRG-277]** **What is kept of providers:** `oauth.client` stands in `main`, and all requests share what it keeps, at most 10,000 answers. Tasks that ask the same at the same time share one request, and also its failure.
  - **What is old is renewed behind the requests:** the addresses of a provider after a day, its keys after an hour, and a token when a fifth of its life is left, or a minute if that is less. Meanwhile everybody gets the old one, so nobody waits for a provider that is slow. Addresses and keys are given for as long again without a new answer, and a token until shortly before its end. A token whose provider does not say when it ends counts for five minutes.
  - **An answer is not lost:** If the task that asked is cancelled, as the task of a request whose client went away (`[PRG-19]`), the question goes on, and the next one who asks the same gets its answer. What was sent, such as a `refresh`, may work only once.
  - **A provider that is away** is asked again every 10 seconds. Its addresses go on for seven days, and its keys for one.
  - **A key that is not known** is asked for at once, at most every 10 seconds, so a provider can change its keys at any time, and somebody who makes up names does not make us ask each time. A key checks only the tokens of its issuer, also where several issuers have their keys at one address. Within these 10 seconds, a token with a key that is not known is refused. If the provider cannot be asked then, nobody knows whether the token holds, and that is no refusal of the token.
  - **Limits:** A request to a provider takes at most 10 seconds, its answer has at most 1 MiB, and it goes to no other address than the one that was asked. Every address starts with `https://`, or with `http://` on this machine. The issuer that a provider tells of itself is the one that was asked, letter by letter; only for Microsoft it is the one that it tells, where `{tenantid}` stands for the claim `tid`.
- **[PRG-278]** **The way of a sign-in:** `Get` at the path leads to the provider with `state`, `nonce`, and a challenge of PKCE (`S256`), and the route of the address to come back to finishes it. The function that `routes` gets hears of every failure, also of the first route. What has to be known between the two is sealed in a cookie for 10 minutes, so the service keeps nothing. Each sign-in has its own one, whose name is `__Host-oauth-`, 8 digits for the provider, `-`, and 8 digits for the sign-in, so tabs that start at the same moment do not end each other. A start leaves the last 4 in the browser. Each works once, also while the key of the service is changed.
  - **What is refused:** an answer in another browser, a second time, or too late is `NotStarted`, and so is one that brings something twice. An answer that names another issuer, or none though the provider says that it always does (RFC 9207), is `WrongIssuer`. An ID token has to be signed with a key of the provider, and to have its issuer, this app as `aud`, no other `azp` than this app or one that `sign_in.check` got in `asked_by`, an end that is not over, by a clock that may differ by a minute, and the `nonce` of this sign-in. When it was made (`iat`) decides nothing (`[PRG-41]`). `none` and algorithms with a shared secret are never taken. A token that says that it is for requests to an API, with a `typ` other than `ID` or with `scp`, is no ID token. A person that the provider tells when it is asked has to be the one of the ID token.
  - **Where people go afterwards:** `to` of `/in?to=/orders` comes back as `found.to`. A text that is not a path of this service, that has more than 400 bytes, a space, or a `\`, counts as `/`.
  - **Who it is:** `person.key()` is the subject and the issuer, and the only thing that stays the same. `has_checked_email` says whether the provider checked the address for e-mail, and counts only for the address in the same answer. It is always `false` for Microsoft, whatever a token says, because everybody can have an organization there that says what they like.
  - **The answer** to the browser that comes back has `referrer-policy: no-referrer` and `cache-control: no-store`, because its address has the code in it.
  - **Failures** are the variants of `OAuthError`. `sign_in.refusal` makes the answer for the browser of them, which has no words of the provider: 403, or 400 for `NotStarted`, or 502 if the provider did not answer as it should or does not take this app. What went wrong is in its `cause` (`[PRG-61]`), for the log of the service.
- **[PRG-279]** **More about the start:** `more` of `SignIn.new` cannot change what the sign-in itself asks for. With `("max_age", "300")`, the ID token has to say that the person signed in at the provider within that time, and otherwise it is `TooLongAgo`. For a provider without an ID token, such as GitHub, that is a panic when the program starts. With `pushed`, and for a provider that says that it wants this, the start is sent to the provider first, and the browser gets only a name for it (RFC 9126).
- **[PRG-280]** **An API that takes tokens:** `bearer.required` takes a token only from the header `authorization`, never from the address. It answers as RFC 6750 says, with `www-authenticate`: 401 without a token, 401 with `invalid_token`, 403 with `insufficient_scope`, 400 with `invalid_request` for two tokens, and 503 if the provider cannot be asked. The token has to be for the API by its name. `Guard.new` checks signed tokens with the keys (RFC 9068), and `Guard.asking` asks the provider about each (RFC 7662), and again after 30 seconds. An answer that does not name the API is a refusal, too. A token that belongs to a key of the sender (`cnf`) is refused, because that key is not checked, and so is an ID token or one to renew with, also if the provider says that it holds, as Keycloak does.
- **[PRG-281]** **Asking other services:** `with tokens.sent_to(service)` gives each request below the address of the service a token in the name of the program (`client_credentials`), and no other request. Both addresses are compared in the form that is sent, so `/api/../admin` is not below `/api`. If the service answers 401 to a token of more than 10 seconds, the request goes once more with a new one. A service whose address does not start with `https://`, or with `http://` on this machine, gets no token.
- **[PRG-282]** **The tokens of a person:** `tokens.renewed(app)` gives them back, or new ones if they end within 30 seconds. Tasks of one program that do this at the same time, and for a minute after it, get the same new ones, also if the one that asked first was cancelled, and also from a provider that takes each `refresh` only once. Tokens that came with this answer and end soon as well are renewed once more, with the same `refresh`, if the provider gave no other one. Two programs need a lock that they share. `tokens.revoke(app)` ends them at the provider, and does nothing if they are over there already.
- **[PRG-283]** **A program without a browser:** `tokens.on_device` shows a code and an address, and asks the provider until somebody agreed there (RFC 8628). It asks no more often than the provider says, and less often if the provider is away.
- **[PRG-284]** **Tests:** `with pretend.oauth([there])` runs providers in the test, at the addresses of any `Provider`. It can also stand around a server, as while a service is developed. They check what real ones check: the app, the address to come back to, the verifier, and that each code and each `refresh` is used once, by the app that got it. An app without a secret gets no token in its own name there, and no answer about one, as with a real provider. Two of them with the same `Provider` are one that knows two apps. A second use ends all tokens of that sign-in. `instead` answers a request before them, for other services and for a provider that is away. `pretend.agree(answer, subject)` and `pretend.decline(answer)` are what the browser of somebody sends back, `pretend.with_cookies_of` gives a request the cookies of an answer, and `pretend.token_for` makes a token for an API.

## 12. Protocol Buffers and gRPC
- **[PRG-74]** **Protocol Buffers:** A package has the messages of `.proto` files as modules, which `asterion proto [<folder>]` makes. They are ordinary code that is kept in the repository, so that an editor, a reader, and a build see it without another step:
  ```proto
  message Order {
    int64 id = 1;
    optional string note = 2;
    repeated Item items = 3;
  }
  ```
  ```ml
  let order = { ..Order.empty(), id: 7, items: [{ ..Item.empty(), name: "tea" }] }
  let bytes = proto.encode(order)
  let same: Order = proto.decode(bytes)?
  ```
  - **The files:** The command reads the `.proto` files in the folder `proto` of the package and writes `src/<path>.ast` for each `proto/<path>.proto`. It needs no other program. `[proto]` in `asterion.toml` can name other `folders`, in each of which imports are looked for, and the `files` to make modules from, instead of all in the first folder. A file whose types they use gets a module as well. An import that is not there is a mistake only if a type is missing because of it, since many files import what only the options of other tools need. A module that is made from a file that is gone is removed. With `internal = true` in `[proto]`, what the modules declare is for the package only (`[MOD-10]`), so that an index can pass on what others need (`[MOD-33]`). `asterion proto --check` writes nothing and fails if a module is not what its file says, and `asterion build` and `asterion test` warn about it.
  - **The language of the files:** `proto3`, the editions 2023 and 2024, and of `proto2` what is still met: `required`, default values, which the comment of the field names, and groups. The fields of extensions are unknown ones in the program. Comments become doc comments.
  - **Types:** A message is a record, and an `enum` is a sum type with the variant `Other(i32)` for numbers that the program does not know. A type inside of a message has the name of the message before its own. The names of fields, variants, and operations have the form of the language, the variants without the name of the `enum` before them, and `_` stands after a name that is a word of the language or taken.

    | In the file | In the record |
    |---|---|
    | `double`, `float`, `bool`, `string`, `bytes` | `f64`, `f32`, `Bool`, `String`, `Array[u8]` |
    | `int32`, `sint32`, `sfixed32`, and those with `64` | `i32`, `i64` |
    | `uint32`, `fixed32`, and those with `64` | `u32`, `u64` |
    | A message, or a field with `optional` | `Option` of the type |
    | `repeated`, `map` | `Array`, `Map` |
    | `oneof` | `Option` of a sum type with one variant for each of its fields |

  - **Messages in the program:** Each implements the trait `ProtoMessage` of `std/encoding/proto`. `Order.empty()` is a message without anything in it, and `{ ..Order.empty(), id: 7 }` fills it, so that code still compiles when the message gets a field. `proto.encode(message)` gives its bytes, and `proto.decode(bytes)` the message, or fails with `DecodeError`. Fields that the program does not know are kept in the field `unknown` and written again, also those whose value has the form of another type, because the type of the field was changed. A message that comes in several parts is one message; in a `oneof`, only the parts after the last of its other fields are. What the made code itself calls is in `std/encoding/proto/coding`.
  - **Limits:** A message can have at most a million fields, and messages can be at most 100 deep inside of each other. Bytes that go beyond, or that are no message, are a failure and never a panic. The time to read a message grows with its length, whatever is in it.
  - `std/encoding/proto` and the modules below it work on both targets.
- **[PRG-235]** **The JSON of messages:** Every message has the JSON that `proto3` describes, which programs in other languages read. It is another form than that of `[PRG-298]`:
  ```ml
  let text = proto.encode_json(order)?                          // {"id":"7","items":[{"name":"tea"}]}
  let same: Order = proto.decode_json(text, strict: false)?
  ```
  - `encode_json(message, indent: 0, types: [])` and `decode_json(text, strict: true, types: [])` go to and from text, `to_value` and `from_value` to and from a value of `std/encoding`.
  - **Names that are not known** are a failure with their place, as the makers of the format want it. The types come from a `.proto` file and not from the program, so it is the call that says otherwise: with `strict: false` they are left out, and so are names of an `enum` that is newer: a service that is asked may have a newer `.proto` file than the program.
  - **What has no JSON** is a failure with its place, a `ProtoJsonError`: a `Timestamp` outside of the years 1 to 9999, a `Duration` of more than 315,576,000,000 seconds or with parts of different signs, a name in a `FieldMask` that would come back as another one, `NaN` or an infinite number in a `Value`, and an `Any` with a message whose type is not known. Reading refuses the same times, lengths, and names.
  - **The message in an `Any`** is found if its type is in the file of the message, in one that this file imports, or in one of `types`, which are the values that end in `_file` in the made modules: `types: [orders.orders_file]`.
  - Bytes are read with `+` and `/` or with `-` and `_`, with or without `=` at the end. A number of 64 bits is written as a text, and read as a text or as a number. A field of an extension has its whole name in brackets.
- **[PRG-236]** **Known messages:** `std/encoding/proto/well_known` has the messages of `google/protobuf` that files import: `Timestamp`, `Duration`, `Any`, `Struct`, `Value`, `ListValue`, `FieldMask`, `Empty`, and those around plain values, such as `StringValue`.
  - `Timestamp.from_time(time)` and `timestamp.to_time()` go between a `Timestamp` and a `Time`, `well_known.from_duration` and `to_duration` between a `Duration` and that of the library. `to_time` and `to_duration` give `None` for what the types of the library do not have, such as a `Timestamp` of the year 10000 or a negative length of time. What is smaller than a millionth of a second is left out.
  - `message.to_any()` puts a message into an `Any`, and `any.from_any()` takes it out: `None` if it is of another type, and a failure if its bytes are broken. `any.type_name()` says which type it is.
- **[PRG-75]** **gRPC:** `asterion proto` (`[PRG-74]`) makes an effect from each `service` of a `.proto` file. The caller performs it, a server handles it, and `std/net/grpc` carries each operation from one to the other, so that programs in all languages can be on the other side:
  ```ml
  pub effect Orders {
    fn place(request: PlaceRequest) -> Order does Fail[grpc.Status]
    fn watch(request: WatchRequest) -> grpc.MessageStream[Order]
    fn place_all(requests: grpc.MessageStream[PlaceRequest]) -> Summary does Fail[grpc.Status]
  }
  ```
  ```ml
  fn main() {
    if Env.arguments() == ["serve"] {
      with log.to_standard_error
      grpc.serve("0.0.0.0:50051", [orders.orders_service(taking.orders)])?
    } else {
      with orders.orders_at(Target.new("https://orders.example.com:443"))
      let order = Orders.place({ ..PlaceRequest.empty(), customer: "Ada" })?
    }
  }
  ```
  - **Two functions for each service:** `orders_at(target, body)` is a handler function (`[PRG-09]`) that sends each operation to a server. `orders_service(code)` is the service for `grpc.serve`, where `code` is the handler function that does the work. It is around each call, and can perform the effect `GrpcCaller`, whose operations give the `method`, the `headers`, the `address`, and the `name` in the certificate of the caller, and send headers before and after the answer. A test needs neither: it runs the code of the caller under the handler of the service, with `grpc.called_with(headers)` for `GrpcCaller`.
  - **Streams:** `MessageStream[T]` is a `Stream` of the library (`[PRG-120]`) that waits, and that fails with a `Status`. An operation that gives one does not fail itself: `for order in Orders.watch(request)? { .. }` ends when the call does, and the `?` passes on whatever went wrong, also before the first message. The call begins when the operation is performed. The code of a service gives any stream that needs no other effects, such as `requests.map(..)` or `channel.stream()`, `grpc.messages(scope, stream)` for one that does, which a task of the scope reads, and `grpc.failed(status)` for none. It is read as fast as the other side takes the messages, and closed when that wants no more.
  - **Failures:** An operation fails with a `Status`: a `Code`, such as `NotFound`, a message for people, and details for programs, which are messages. `status.with_detail(message)` adds one, and `status.detail()` finds one by its type. The package `grpc_extras` has those that all languages know, such as `BadRequest`. `Status.from_failure(error)` makes one of a failure of what the service needs, as a route does (`[PRG-18]`): `Unavailable` if the failure `is_temporary`, and otherwise `Internal`. Its message says nothing about why; its `cause` does, which is only for the log of the service and SHALL NOT be sent. If trying again is safe and the failure names a time, the status has it as a `RetryInfo`. A call that gets no answer fails in the same way, for example with `Unavailable`, so it ends that call and nothing around it.
  - **Time:** A call that sends one message and gets one fails with `DeadlineExceeded` after the time `within` of its target, which is 30 seconds. One with a stream has no limit of its own. `async.timeout` sets another limit for what is inside of it, and gives `None` when it is up, as around everything else. The server hears how much time is left, with a tenth more for one of `async.timeout`, so that the server does not end the call first. The code of the call is under an `async.timeout` of that length there, so calls that it makes itself have no more time either.
  - **Cancelling:** When the task of a call is cancelled, or its stream is closed, the server hears it, and the code there is cancelled (`[EFF-36]`).
  - **Targets:** `Target.new(address)` has the settings of the calls as parameters: `headers` for every call, `within`, a `certificate` for a server that asks for one, `roots` as for a `Client` of HTTP (`[PRG-186]`), `most_bytes`, and `compresses`. The URL starts with `https://` for TLS or `http://` without it. `grpc.request_headers(headers)` inside of `orders_at` adds headers to the calls after it. The text of a `Target` in a log is its URL, because headers can be secrets.
  - **Servers:** `serve(address, services)` answers each call in a task of its own. It has at most 10000 connections, and as many calls (`most`), and 100 calls on one connection (`most_calls`), `tls` as for `[PRG-18]`, and `most_bytes`. While somebody waits for a connection, it closes those without a call, as a web server does (`[PRG-183]`). A call above `most` is refused before it begins, so that its client can make it again. `health.with_health(services)` of `std/net/grpc/health` adds the service `grpc.health.v1.Health`, and `health.is_serving(target)` asks it. The code of `orders_service(code)` and of `Service.around` can fail in up to three ways of its own besides `Status`, each with a `Display` and a `CanRetry`. Such a failure SHALL end only its call, with `Status.from_failure` of it, and never the server. Its reason is in the log once: in the entry of `observed.logged`, or else in the entry `call failed` of the server, whose fields are `method`, `status`, and `failure`. A panic is the same with `calls` as well. `grpc.serve` says when it listens and stops to, as a web server does (`[PRG-18]`). `next` of `Service.around` gives the end of the call and does not fail, so a transaction stands in `code`, where a failure takes it back.
  - **Limits:** A message has at most `most_bytes`, 4 MiB, also after it was made larger again, and a longer one fails with `ResourceExhausted` before it is read. The headers of a call have at most 16 KiB, and those of an answer and of its end 1 MiB, because a failure can say much in its details. What comes of a call before the program takes it is at most 256 KiB at a server and 1 MiB at a client, and each call has this room for itself, so one whose messages nobody takes holds up no other one. A server waits at most 30 seconds for the message of a call that sends one. A client may take the messages of an answer as slowly as it likes. But while a server refuses calls because `most` of them are open, it ends for each of these the call whose client has taken nothing for longest, if that is at least 60 seconds.
  - **On the way** a call is one of gRPC over HTTP/2, with gzip if the caller uses it. Header names are in lower case, and the value of one whose name ends in `-bin` is base64. A header that cannot be sent is left out by a server, and is `InvalidArgument` for a caller. Both leave out what says something about a connection of HTTP/1.1, as `connection` and `te`, and `content-length`, so a program can pass on the headers that it got. The URL of a target has no path.
  - `Grpc` is the system effect of `std/net/grpc`. Only native programs have it (`[PKG-03]`): a page talks to its service as in `[PRG-20]`. What the made code itself calls is in `std/net/grpc/stubs`.
- **[PRG-237]** **The end of a server of gRPC:** When the system asks the program to stop (`[PRG-05]`), its servers of gRPC do as its web servers (`[PRG-18]`): they take no more connections, and their addresses are free. Clients hear that they should begin no more calls on the connections that are open, and make them elsewhere. A connection that the system took just before the stop can still begin, and make its first calls. The calls that run have up to 10 seconds to end (`ends_within` of `grpc.serve`), also those with streams. Then `main` is stopped, and what still runs is cancelled with it. If this takes longer than half a second, each server says for how many `connections` it waits, in an entry with the level `Info`.
  - **A panic** in the code of a call ends only that call, as `[PRG-100]` says of a request, and its client gets the code `Internal` without the text of the panic.
- **[PRG-238]** **The connections of gRPC:** The calls to one server share connections, which are kept. A client makes another one, up to eight, when the server lets the others have no more calls. When all eight are full, the calls wait in the order in which they came, and each gets the first place that is free. A connection without a call for five minutes is closed.
  - A connection is made for all calls that wait for it, and not only for the one that asked for it first: it goes on if that one is given up, and if the server cannot be reached within 20 seconds, all of them hear it. It is ready when the server begins to speak.
  - If a call was given up, as when its time was over, and nothing came on its connection for a second, the connection gets no new call, as one of HTTP/2 for requests (`[PRG-186]`). The calls that run on it go on.
  - A server asks each client once a minute whether it is still there, and a client the server every five minutes, because servers of others end the connection of a client that asks more often. Whoever does not answer within 20 seconds is gone, and its calls fail with `Unavailable`.
  - A client counts a server as gone as well if nothing that it sent was received within 20 seconds, which its system sees. So the calls to a machine that was switched off fail, and those after it go on a new connection.
- **[PRG-239]** **Making a call again:** `can_retry` of a `Status` (`[PRG-150]`) is true if no server began the call, which `repeatable` says, or if the server asks for another try, with the code `Aborted` or with a `RetryInfo` among the details, whose time `retry_after` gives. It is false for `Unavailable` alone: a connection that breaks during a call gives the same code, and nobody knows whether the server did what it was asked.

## 13. Pages
- **[PRG-200]** **Pages:** `std/web/page` makes web pages out of functions. It is the one module that a page is written with. `browser.run(app)` of `std/web/page/browser` shows an app in a browser, `server.pages` of `std/web/page/server` writes its first pages in a service, and `std/web/page/visit` uses it in a test:
  ```ml
  fn counter() -> Unit does View {
    let count = state(0)
    p { text("${count.get()} clicks") }
    button("Click") { count.update(fn(old) old + 1) }
  }

  fn main() { browser.run([route("/", counter)]) }
  ```
  - **Drawing:** A function with the effect `View` says what is on the page. It runs again after each change and changes nothing itself: `View` is the alias of `Drawing`, what is on the page, and `Reading`, what the page remembers. The changes of one event, and of everything that is ready to run after it, are drawn once.
  - **Elements:** Each element that pages often have is a function with a block for what is in it, and with `class:` and `id:`. `element(name)` draws any other one. A name has the form that a browser gives it, so `tabIndex` is `tabindex`, and `viewbox` is the `viewBox` of SVG. `attribute(name, value)` and the events of an element stand anywhere in it. Classes add up. Any other attribute that is there twice is a panic.
  - **The browser:** `Browser` of `std/web/page/browser` is the system effect of a page. It has no program but a page (`[PKG-03]`).
- **[PRG-201]** **Addresses:** An app is an array of `route(path, view)`. The path is written as on a server (`[PRG-61]`). An address has the form that a browser gives it, whoever wrote it: `/notes/ä b` is `/notes/%C3%A4%20b`, and `/notes/../list` is `/list`. If several fit an address, the one that says most counts, whatever their order.
  - `param("id")` is a part of the address with its percent signs decoded, as the type that it is read as. If the text is none of this type, there is no such page. A name that the path does not have is a panic.
  - `not_found()` ends a page that has nothing to show, as for a note that was deleted. The route `*` is what stands there then, and for an address that no route has. Without one, the page says `Not found`. A service answers with status 404 (`[PRG-211]`).
  - `link(label, address)` and `a(address)` go to a page of the app without loading. Every other address is left to the browser: that of another server, one that no route has, one for a new tab, and a download.
- **[PRG-202]** **States:** `state(first)` is a value that the page remembers from draw to draw, read with `get` in a draw and in the code of an event alike, and changed with `set` and `update`. In the code of an event, `get` gives the value at that moment, also after a wait.
  - A state is found by the place of its call in the code, inside of the part that is drawn. `each(items, key, body)` draws the items of a list, and `keyed(key)` anything else, as parts of their own. Two states of a part with the same place, and two items with the same key, are a panic.
  - A state that a draw does not make is gone. `state.piece(get, set)` is a part of the value as a state.
  - `query(name, first)` is a state in the address, as `?name=value`, and `stored(name, first)` one that the browser keeps for the next visit and shares with its other tabs. In the address, a value is written as a browser writes that of a field, and `first` is not written. A value that does not fit the type counts as `first`. One name with two first values is a panic. A service that writes a first page knows the query, and not what is `stored`.
  - `is_online()` is whether the browser has a network connection now, read in a draw and in the code of an event alike. A service that writes a first page assumes `true`. When the browser goes offline or comes back online, the page draws again.
  - `is_visible()` is whether the tab of the page is shown now, read in a draw and in the code of an event alike. A service that writes a first page assumes `true`. When the tab is hidden or shown again, the page draws again.
- **[PRG-203]** **Nothing on a page is code of others:** What `text` and `attribute` write is text. An address in an attribute such as `href` or `src` that is code, such as `javascript:`, becomes `about:invalid`, and a link or `go` to it does nothing. An attribute whose value is code, such as `onclick` or `srcdoc`, is a panic, and so are the elements `script`, `style`, and `base`, and a name that no attribute or element can have.
- **[PRG-204]** **Events:** The code of an event has the effect `Action`: it reads and changes states, calls a service with `ask`, goes to an address, moves the focus, waits with `Async`, and uses `Http`, `Clock`, and `Random`. Nothing else is in it, so a test can answer all of it.
  - The code of a button, a form, a key, or a click runs once at a time: while it waits, another press does nothing. The button then has `aria-disabled` and `aria-busy` and keeps the focus, also when its label changes meanwhile. The code of a field runs for each change.
  - The code of a button and of a form can fail. The reason stands after the button, or at the end of the form, until the next press.
  - `start` runs code beside that of the event. `on_appear` runs code when a part appears, and stops it when the part goes. `on_change(value, run)` runs `run(value)` when the part appears and each time `value` changes, stopping the earlier run first. `on_disappear` runs code once when a part that was drawn goes away.
  - `on_key(name)` hears a key while the focus is in the element around it. While the focus is nowhere, or still on the heading where it is after another page appeared (`[PRG-208]`), all elements of the page hear it, or all of the open dialog, but for those in an item of `each` or in `keyed`, because nothing says then which item is meant. Keys have the names of browsers, with `Control+`, `Alt+`, `Shift+`, and `Meta+` before them in this order. Another name is a panic. The innermost element hears a key or a click. A letter that is typed into a field is only text, and a key that ends a word of an input method, as for Japanese, is not heard.
  - `on_leave` runs when the focus goes from the inside of the element around it to something outside. `focus(label)` gives it to the field or button with that label which is nearest to what has it, once the page shows one. A button that made place for the field, and is gone, counts as if it still had the focus. A key or a pointer that is pressed before that ends the wish, because then the person is somewhere else.
  - `on_event(name, run)` hears an event with `name` dispatched on the element around it and gives its detail as text to `run`.
- **[PRG-205]** **Fields and forms:** `field`, `long_field`, `checkbox`, and `choice` each show a state and change it:
  ```ml
  form(add) {
    field("Title", title)
    field("Due", due, kind: Date, hint: "The last day")
    choice("Stage", stage, [Planned, Active])
    submit("Add")
  }
  ```
  - A field has one name for people, for programs that read the page aloud, and for tests: its label. Its hint and the reason why it is refused are bound to it with `aria-describedby`. It always shows its state: a change that the state does not take over is gone again. If the state takes a text over in another form, as in capital letters, the cursor stays where it was, and a word that an input method puts together is changed when it is ready.
  - The `kind` of a field tells the browser what it is for, so that it shows the right keys or a calendar and fills in a password. The value is the text that is there.
  - `form(run)` runs `run` when a person presses the button of `submit`, or Enter in a field for one line. A form never loads the page again. One whose `submit` is `disabled` is not sent.
- **[PRG-206]** **A form for a record:** `draft()` gives a `Draft[T]` for the record `T` that is sent. `draft.text(.title)` is what people type into one of its fields, a `State[String]` for a `field` or a `long_field`, whatever the type of the field is. `draft.field(.color)` is the value of the field, for a `choice` or a `checkbox`. `draft.ticked(.terms)` is whether the box is ticked, for a type around a `Bool` that takes only one of both. A field inside of another one, as `.address.city`, and one with a value that has no text or box, are a panic at the first draw.
  - The draft keeps what people type as a text, which is read as that of a form (`[PRG-61]`), and any other value, such as a variant with a field in a `choice`, as it is.
  - `draft.read()` gives the record, read as a service reads the fields of a form, with the checks of its types. If a field is wrong, it gives `None`, shows each reason beside its field, also for a `checkbox`, and moves the focus to the first one. A field with a reason is checked again with each change, so that the reason goes when the value fits. A person reads that an empty field is needed, and whether a number is no number, not a whole one, or too large or too small.
  - `draft.send(call)` reads the draft and gives the record to a call of a service. A value that the service refuses (`Invalid` of `[PRG-21]`) has its reason beside its field, and every other failure stands at the end of the form. `refuse` does this for a problem that the program has already.
  - `draft_from(value)` begins with the fields of a value, and `clear` makes them what they were at first.
- **[PRG-207]** **Data of a service:** `load` asks a service when the part appears and when its request changes: its method, its address, its headers, or its body. `load_from` asks one that has no API. `get` gives a `Load[T]`: `Loading`, `Loaded`, or `Failed`, where the first and the last have what was there before.
  - The answer to an earlier request is never shown as that to this one. `reload` keeps what is there until the new answer comes, and so does a load that fails.
  - `show(data, body)` draws the data, and says in words that it is on its way, or why it cannot be had, with a button that tries again. With `keeps: true`, the last answer stays while the request changes, as for a search.
  - `live` also follows a stream of changes (`[PRG-24]`). A change that the value has already is not applied twice, and one that comes before the value waits for it. If the versions say that a change did not come, the value is loaded again. When the stream breaks, the page says so and listens again after a second, then after twice as long each time, up to 15 seconds, and up to twice as long by chance. It then loads again what it missed.
- **[PRG-208]** **History, focus, and titles:** `go` and `link` make a new entry in the history, unless the address is the one that is shown. The change of a `query` puts another address in its place.
  - Going back shows a page with the states, the data, and the place that it had. Going to another path with a link begins fresh. An address with the same path and another query is the same page, which keeps its states. Both begin at the top, or at the element that the address names (`#comments`), as soon as it is there.
  - `title(text)` is the title of the window. Without it, a page has that of `index.html`. When another page is there, the focus goes to its first heading, so that a program that reads aloud says where the person is. `warn_before_leave(when)` asks the browser to warn a person who tries to close or reload the tab while `when` is true.
- **[PRG-209]** **Dialogs, and what is read aloud:** `dialog(label, state)` stands in front of the page while `state` is true. Nothing behind it can be used, Escape closes it, and the focus goes back to where it was. `problem` is an `alert`, which is read aloud when it appears, and `notice` a `status`, whose changes are read aloud.
- **[PRG-210]** **Files:** `file_field(label, run: ..)` gives `run` the files that a person chose, each with its `name`, `media_type`, and `size`. `bytes` reads one whole. `download(name, bytes)` gives the person a file, and `copy(text)` puts text into the clipboard.
- **[PRG-211]** **The first page:** `server.pages(app, folder, answer)` gives the routes of a service that writes the pages of an app. An empty `folder` is a panic, as in `[PRG-185]`. Each is `index.html` of `folder` with the page of the address in its element with the id `app`, its title, and the answers to the calls that it needs to begin.
  - `answer` answers those calls in the same process, each with the headers `cookie` and `authorization` of whoever asks. Only a call with the method `GET` is answered, because loading a page changes nothing. The others are left for the script. The header `set-cookie` of such an answer is not in the page, because a script could read there what the browser hides from it.
  - If `answer` fails, the page is a failure of its route (`[PRG-18]`), and the server goes on.
  - The status is 404 for a page that is not found. The answer has `cache-control: no-store`, because it holds what this person may see.
- **[PRG-212]** **A page in the browser:** The script takes over the elements that a service wrote, with the answers beside them, so nothing is drawn or asked for twice. What a person typed, took away, ticked, or chose before the script ran is kept, and the page hears it. If `index.html` has no element with the id `app` before the script, the page ends with a panic that says so.
  - A browser can translate the texts of a page while it runs. What the page changes later is in its own language, and nothing of the translation stays beside it.
  - A draw changes only what is different. The items of a list keep their elements, and with them the focus, when others come or go or their order changes. SVG and MathML are drawn as such. `foreign_element` updates the attributes of its element and leaves what is inside it untouched for scripts outside the page.
- **[PRG-213]** **Tests of pages:** `visit.open(app)` is a page as a value, and each step of a person gives the page after it: `page.type_into("Title", "Tea").press("Enter").shows("Tea")`.
  - A field is found by its label, or else by its `aria-label`, `placeholder`, or `name`, and a button and a link by their text or `aria-label`. `in_row:` is the key of the item of a list that they are in. If there is none, or more than one, the test fails with the names of those that are there. `press` presses a key where the focus is, and a key that nothing hears is a failure.
  - The focus goes where a browser puts it: into a dialog that opens and back, to the next element with Tab, and nowhere with a click on something that cannot have it. What a person cannot do is a failure, such as typing into a field that is `readonly`. Without a button, Enter sends a form with one field and not one with several. A link to a place on the page, to code, or to a download leaves the page as it is.
  - A file has the media type that a browser guesses from its name.
  - Waiting takes no time, the clock starts at noon on the first of January 2026, and random numbers are the same in every run. The code of `start` runs when the test lets time go by with `wait`.
  - `page.text()` has a line for each part of the page that has lines of its own, such as a heading, an item of a list, a cell, or a button. So `page.shows("10")` does not hold for two cells with `1` and `0`.
  - `click_until_call` runs the code of a button with answers that the test gives, and stops it at the call that has none. `hears` gives the page a change of a stream. `set_online` changes whether the page sees a network connection, `set_visible` changes whether the tab is shown, `is_warning_before_leave` says whether the page warns before leaving, and `send_event` sends a named event with text detail to an element with `on_event`.
- **[PRG-94]** **A page that has ended:** After a panic, nothing on a page works any more (`[MODE-26]`). The page then says `Something went wrong.` with a button that loads it again. Before that, the window gets the event `asterion-ended`, whose `detail` is the text of the panic with its calls. A listener that calls `preventDefault()` shows something else, or tells a service. While `asterion dev` runs, the text is over the page (`[PKG-22]`). The window gets the event in every program for the browser; only a page of `std/web/page` has the words and the button.

## 14. Values One After the Other
- **[PRG-120]** **`Stream`:** `Stream[T, E]` of `std/core/stream` is the one type for values that come one after the other and are read while the program uses them. `E` are the effects of reading one, a row (`[EFF-38]`), such as `(Files, Fail[FileError])`. A `for` loop goes through it (`[EXP-60]`).
  ```ml
  fn lines(path: String) -> Stream[String, (Files, Fail[FileError])]
  fn parse[E](parts: Stream[Array[u8], E]) -> Stream[Row, (Fail[DecodeError], E)]
  ```
  - **It does nothing until a value is read.** A function that gives a stream SHOULD NOT have a `Fail` of its own: what goes wrong while it is opened is the failure of the first value.
  - **It fits where more effects are needed:** A function of the library that gives a stream has a type parameter for more effects at the end of its row, as `lines[E]`, whose result is `Stream[String, (Files, Fail[FileError], E)]`. So the lines of a file go before the rows of a table with `concat`, and into `grpc.messages`. The tables of this chapter leave this `E` out. A program SHOULD do the same in a function that others put together with streams of another kind.
  - **It is a value.** Reading a stream does not change it. Two loops through the same one both begin at its start, and so do two tasks. So a stream of a file opens the file twice, and one of a query sends the query twice. Who reads once and needs the values twice puts them into an array.
  - **What comes only once:** Some things outside of the program cannot begin again. A second loop gets what is left there, or it is told:

    | Stream of | A second loop |
    |---|---|
    | a file, a folder, rows of a database, a topic of Kafka, keys and entries of Redis, objects, `events.listen` | begins again, and does everything outside again |
    | a channel, the messages of a web socket | gets what is still in it, and nothing after its end, as `receive` does |
    | the standard input, the output of a program, `files.watch` | gets what comes from then on |
    | the messages of a call of gRPC | fails after the first one has ended: they come only once |
    | the body of an answer or of a request, a `Feed` of another service | panics after the first one has ended: it comes only once |

  - **One value at a time** is in memory.
  - **`Iter` or `Stream`:** What is in memory implements `Iter` (`[TYP-34]`): an `Array`, `List`, `Map`, `Set`, or `Range`. Going through it has no effects. A stream can wait and fail, and has to be closed, which `next` of `Iter` can do none of. `Stream.from_items(items)` makes a stream of everything with `Iter`, and `to_array` goes the other way.
- **[PRG-121]** **Making a stream:** The effects of the functions that they take are `E`:

  | Function | Type |
  |---|---|
  | `Stream.new` | `fn(open: fn() -> S, next: fn(S) -> Option[T], close: fn(S) -> Unit) -> Stream[T, E]` |
  | `Stream.unfold` | `fn(start: S, next: fn(S) -> Option[(T, S)], close: fn(S) -> Unit) -> Stream[T, E]` |
  | `Stream.from_items` | `fn(I) -> Stream[I.Item, E]` for an `I: Iter` |

  ```ml
  // of something that is open outside of the program
  Stream.new(fn() files.open(path, Read)?, fn(file) file.read_line()?, fn(file) file.close())
  // of a calculation that remembers something
  Stream.unfold(1, fn(number) Some((number, number * 2)), fn(_) ())
  ```
  - `open` runs in each loop, when the first value is read. If it fails, there is nothing to close.
  - `close` runs once in each loop, however it ends (`[EXP-61]`), for what `open` gave. For `unfold`, it gets what `next` gave last, also if no value was read. So what is open before the stream is made, such as a connection, is the `start` of `unfold`.
  - If something fails, `close` of `unfold` MAY get what `next` gave some values before. So `next` SHOULD NOT open anything: that is what `new` is for.
  - **By hand:** `stream.next()` gives `Some((value, rest))` with the first value and the stream after it, or `None` at the end. It is for code that cannot be a loop, such as one that reads two streams in turns:
    ```ml
    let mut left = files.lines(path)
    defer { let _ = left.close() }
    while let Some((line, rest)) = left.next()? {
      left = rest
      print_line(line)
    }
    ```
    - Whoever reads by hand closes: once, the stream that they have at the end, also after `None` and after a failure. What `next` opened before it failed or found nothing, it closes itself.
    - Reading the same stream again gives the same values, as far as they do not come from outside. Of a stream from outside, only the last `rest` is good for anything.
- **[PRG-122]** **Working with streams:** These functions read a value when it is asked for, and give a stream or go through all of it. They have the names and the meaning of those of `Array`, and close the stream that they read from.

  | Function | What it gives |
  |---|---|
  | `map(change)`, `filter(condition)`, `take(count)`, `chunks(size)`, and `concat(after)`, which opens `after` when the first stream has ended | A stream |
  | `skip(count)`, `take_while(condition)`, `enumerate()`, `flat_map(change)`, where `change` gives an array, and `zip(others)`, which ends with the shorter one and closes both | A stream |
  | `map_err(change)` | The same values with another error |
  | `lines(most_bytes: 1048576)` | The lines of bytes in parts. What is no UTF-8 becomes `U+FFFD`, and a longer line comes in pieces |
  | `fold(start, add)` | One value of all |
  | `to_array(most: 100000)`, `to_bytes(most_bytes: 16777216)` | All of it together, or `None` if there is more |

  - **Stopping in the middle:** After a failure of `next`, or if a task stopped waiting for it, as with `async.timeout(limit) { stream.next() }`, the same stream can be asked again. A value that comes whole from outside, such as one of a channel or a line of `files.lines`, is not lost then. What was read for a part of a value is: the values in an unfinished array of `chunks`, the start of a line of `lines`, one half of a pair of `zip`, what `skip` passed over, and what the readers of JSON, CSV, events, and sealed bytes have of a value. To collect for a limited time, a program reads a channel itself, with `channel.receive()`.
  - `take_while` reads the first value that does not fit, which is lost, and nothing after it.
  - `take` reads no value more than it gives. Everything else that `Array` can do is there after `to_array`, or as a line in the loop.
  - The function that `map` and `filter` take has the effects of the stream. If it can fail in another way, its `Result` is the value: `for number in lines.map(fn(line) i32.parse(line))? { sum += number? }`.
- **[PRG-123]** **`Writer`:** `Writer[E]` of `std/core/stream` is the one type for bytes that are written in parts. A function that makes one passes it to a block, and what is written is whole when the block ends. `Writer.new(write)` makes one of the function that takes the next bytes, `out.write(bytes)` writes them, and `out.write_text(text)` writes a text as UTF-8. `Writer.in_memory(body)` gives all bytes that `body` writes, also if several tasks write at once: each part stays whole, and those of one task are in their order. A stream goes into it with a loop, where each side has its own `?`:
  ```ml
  for part in files.parts("report.pdf")? { out.write(part)? }
  ```

## 15. Formats
- **[PRG-140]** **The same words for every format:** `std/encoding/json`, `yaml`, `toml`, and `csv` have the same functions with the same options, and one failure, `DecodeError` (`[PRG-142]`). A program that knows one of them knows all:

  | Function | What it does |
  |---|---|
  | `parse(text)` | Reads a text whose form is not known, into a `Value` (`[TYP-56]`), and for CSV into rows |
  | `decode(text)` | Reads a type with `Decode` |
  | `encode(value)` | Writes a type with `Encode`, also a `Value`. That of TOML can fail (`[PRG-145]`) |
  | `decode_stream`, `encode_stream` | The same for values that come one after the other, for JSON and CSV (`[PRG-144]`) |
  | `decode_results` | Reads rows of CSV one after the other, also after one that is wrong (`[PRG-144]`) |

  - **The same on every target:** A text SHALL give the same value, or the same mistakes at the same lines and columns, in a native program and in JavaScript. Both begin with 1, and a column is counted in characters. For this, the readers go through a text by its units, which are bytes in a native program and 16 bits in JavaScript, and cut it only beside characters below 128.
  - **Text from outside is safe to read:** Lists and objects are at most 128 deep (`[TYP-42]`). The time and the memory that reading takes grow in proportion to the text. No text makes a program panic.
  - **A name twice:** In every format, a name that an object has twice is a mistake. Two programs that take different ones could be tricked with it. Of a `Value` that a program makes itself, `encode` writes what is there.
- **[PRG-298]** **The form of each type:** The documentation of the trait `Encode` of `std/encoding` has the form of every type of the library in one table, which `asterion doc Encode` shows and which is a part of this rule. These are the choices in it:
  - **A number is a number**, also an `i64`, a `u64`, and a `Decimal`, in every format. No digit is lost on the way (`[PRG-141]`). Some programs, as those in JavaScript, keep only about 15 digits when they read one. `Quoted[T]` is a number that stands in quotes for them: the type says so, and it is read from quotes only. So `{ id: Quoted[i64], price: Decimal }` is `{"id":"9007199254740993","price":19.99}`.
  - **`NaN` and the infinite numbers** are the texts `"NaN"`, `"Infinity"`, and `"-Infinity"` where a format has no number for them, as in `proto3`.
  - **Bytes** are a text in base64 with the letters of RFC 4648, section 4, and `=` at the end. For another alphabet, or without the `=`, a type has a `String`, and `base64.decode` reads it.
  - **A `Duration`** is a text of ISO 8601, such as `PT1H30M`, which others read too. `1h 30m` is for the code, and for people (`[PRG-136]`).
  - **A `Map`**, or a `SortedMap`, is an object if its keys are texts, numbers, or `Bool`s, or variants that all hold nothing. A key is its text, such as `{"7": "tea"}`, as everybody writes it. Two names that are the same key, such as `1` and `1.0`, are a mistake. Another type has no form as a key (`[TYP-26]`).
  - **A `Set`**, or a `SortedSet`, is a list. What stands there twice is in the set once.
  - **A type that can be `null`** is an `Option`, `Unit`, `Value`, and a type around one of these. Where a type with a type parameter has an `Option[T]` and is used with such a type, as only code without a known type can, writing it is a panic, and reading a `null` is a mistake.
- **[PRG-141]** **`Number`:** The number of a `Value` keeps what was written: `19.90`, `1e400`, and `9007199254740993` come out as they went in, and `1.0` is not `1`. So a `Decimal`, an `i64`, and a `u64` are read from a number without a loss, and a program can pass on numbers that none of its types has.
  - `Number.new(8080)` makes one of a whole number, `from_u64`, `from_f64`, and `from_decimal` of the others. `to_f64` gives the nearest `f64`, and `try_to_i64`, `try_to_u64`, and `try_to_decimal` the exact number or `None`. A whole number can be written as `5`, `5.0`, or `5e0`.
  - Two are equal if they are written in the same way.
  - A number that a type cannot hold is a mistake, and is never rounded, except for `f32` and `f64`, which are the nearest ones by their meaning. `NaN` and infinite numbers are `.nan` and `.inf` in YAML, `nan` and `inf` in TOML, and the texts `"NaN"`, `"Infinity"`, and `"-Infinity"` in JSON and CSV, which have none.
- **[PRG-142]** **Mistakes:** `DecodeError` has one field, `mistakes`, with every mistake that was found, in the order of the text, at most 50. A mistake in the form of the text is the only one, because what stands after it is not known.
  ```ml
  // line 12, column 9: services[0].port: expected a number, found a string
  type Mistake = {
    path: Array[String],
    line: Option[usize],
    column: Option[usize],
    problem: String,
    by_check: Bool,
    in_name: Bool,
  }
  ```
  - `path` has the names of the fields and the positions of the elements from the outside in, as `["services", "0", "port"]`, and `mistake.place()` is its text. A name that is no plain word is written as `["two words"]`. It is empty for a mistake in the form of the text.
  - The text of a mistake is one line: an end of a line in its problem, as in a name that somebody sent, is a space there.
  - `line` and `column` are those of the value, or of the name if that is what is wrong. For a field that is missing they are those of the object, and `path` ends with its name. They are `None` for a `Value` that did not come from a text.
  - `by_check` is `true` if the value has the form of the type, and the function that checks an opaque type refused it (`[MOD-21]`), and `in_name` if the name at the end of `path` is what is wrong, and not its value (`[PRG-143]`).
- **[PRG-143]** **Unknown names:** A name that a type does not have is a mistake in every format, at the place of the name: `line 3, column 1: prot: there is no field with this name. Did you mean `port`?`. A type with `unknown: Ignored` takes no notice of them (`[TYP-103]`), so what is read says it, and not the call that reads it. A `Map` and a `Value` take every name. For CSV it is a column of the header, once and not for each row.
  - What the library reads of others takes no notice of names that it does not use: the answers of clouds and of providers of accounts, CloudEvents, and what a page gets from its browser.
  - A row of a database is another case: a record takes the columns that it has a field for, and no notice of the others (`[PRG-216]`), because a table can get a column while an older version of the program still runs.
- **[PRG-144]** **Many values:** `json.decode_stream(bytes)` reads values that stand one after the other, with any space between them, such as a file with a value on each line. With `in_list: true` the text is one list, and its elements come one by one. `csv.decode_stream(bytes)` reads rows. Each has a `Stream` of bytes and gives one of values (`[PRG-120]`), holds only the value that it reads, and ends with the first mistake, whose line is that in the whole text. The parts can end anywhere, also inside of a character. A value comes as soon as its end is there, so a program can answer one before it gets the next; a number at the end of a part waits for what follows it. A value of more than `most_bytes`, 16 MiB if nothing is said, is a mistake. `encode_stream` writes one JSON value on each line, or one row.
  - `csv.decode_results(bytes)` does not end with a mistake in a row: that row is an `Err`, and the next one comes after it. A row whose quotes are wrong ends with its line. A mistake in the header, a row of more than `most_bytes`, and bytes that are no UTF-8 end the stream. Lines of JSON need no such function: each line is one value, so a program decodes the lines of `files.lines` or of `bytes.lines()` one by one.
- **[PRG-145]** **What a format does not have:** JSON and YAML have `null` for a `None`. TOML and CSV have none:
  - **TOML** leaves out a field that is `None`, which reads it back as `None`. A `None` in a list, and a value at the top that is no object, are an `EncodeError` with the path and the problem. Nothing is a panic.
  - **CSV** has one text for each field, and an empty one is `None` for an `Option`. So an empty `String` in an `Option` is read back as `None`. A list, a map, or a record inside of a row has no text. A type with one is a mistake in the program, and a panic that names the field, before a row is read or written and also if there is none. A `Value` is written if it is one text, and is read as a text, because nothing says what it is.
- **[PRG-146]** **Bytes as text:** `std/encoding/hex` has `encode` and `decode`. `std/encoding/base64` has `encode`, with `=` at the end, `encode_url`, with `-` and `_` and without `=`, and `decode`, which reads both, with and without `=`. A text that is something else is `None`: one with letters of both alphabets, with space, or with bits at its end that no byte has. So two texts that differ are never the same bytes, but for the alphabet and the `=`. What needs one form only, such as the parts of a token (`[PRG-41]`), compares the text with what `encode_url` gives.
