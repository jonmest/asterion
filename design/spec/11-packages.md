# 11 — Packages

## 1. The File of a Package
- **[PKG-01]** A package is a directory with a file `asterion.toml`, and its modules are in `src/`.
  ```toml
  [package]
  name = "shop"
  version = "1.4.0"
  asterion = "0.1"
  description = "Orders and their prices"
  license = "MIT"

  [dependencies]
  shop_api = { path = "../shop_api" }
  ```
  A dependency also says what it may do (`[PKG-11]`). A path is relative to the directory of the file. The name of a dependency SHALL be the `name` of the package at its path. A directory without `asterion.toml` is a package without a name and without dependencies. A package that is reached by two paths is one package. Two different packages with the same name in one program are an error, and so are packages that depend on each other in a circle. A key that no rule describes is an error. `description` and `license` are texts for people, which nothing checks.

  A version is three numbers. Which of them a change to the package raises is in `[PKG-14]`. A version that is not finished MAY have a tag after `-`, such as `2.0.0-beta.1`. It comes before the version without the tag. Tags are compared part by part, numbers by their value and before text. The version MAY be left out, except in a package that comes from Git (`[PKG-13]`).
- **[PKG-33]** **The version of Asterion:** `asterion` under `[package]` says which versions of Asterion a package is for. It has the form of the version of a dependency (`[PKG-13]`): `asterion = "0.1"` is 0.1.0 or a later version before 0.2.0. `asterion new` writes it. The key MAY be left out, and then nothing is checked.
  - A program with a package that is for another version, itself or a dependency, is an error, and nothing is compiled. The message names the file, and both versions. So what a newer version changed does not look like mistakes in the code. If the file of such a package also has something that this version does not know, the message is the same one.
  - An `asterion` whose version has a tag after `-` counts as its three numbers. An earlier state of a package that is only compared (`[PKG-14]`) is not checked.
- **[PKG-32]** **Which package a command is about:** A command works on the package or the workspace whose `asterion.toml` is in the directory that it is given, or in the nearest directory above it. Without a path, that is the current directory. So a command does the same everywhere inside of a package, and `dist` is always next to its `asterion.toml`.
  - A file in `src/` or `tests/` of a package stands for this package. `asterion check` shows only the problems of this file (`[CMD-01]`), and `asterion test` runs only its tests. A command that starts the program accepts only `src/main.ast` (`[PRG-01]`), because the program starts nowhere else.
  - Any other file, and a directory that no `asterion.toml` is in or above, is a program of its own (`[PKG-01]`). If there are packages below such a directory, this is an error that names them, because their files do not belong together.
- **[PKG-18]** **Dependencies for tests:** `[dev_dependencies]` lists packages in the same way as `[dependencies]`. Only test files (`[MOD-03]`) MAY import them. A name SHALL NOT be in both tables. The `[dev_dependencies]` of a dependency are ignored.
- **[PKG-02]** Package names follow the rules for module names (`[LEX-07]`). `std` is not a name for a package or for a top-level module of one.
- **[PKG-03]** **What a package is for:** A package has one or both of two targets (`[ARC-18]`): `native`, which is machine code, for services and commands, and `browser`, which is JavaScript, for pages. The key `targets` under `[package]` names them:
  ```toml
  [package]
  name = "charts"
  targets = ["native", "browser"]
  browser_modules = ["main", "screen"]
  ```
  - Without the key, a package with a module `main` is for `native`, the page of an app (`[PKG-30]`) is for `browser`, and a package without `main` is for both, because it is a library. A single file, and a directory without `asterion.toml`, is for `native`.
  - Every module of a package SHALL work on each target of the package, whether a program uses it or not, and so SHALL its test files. Importing a module or declaring a foreign function that one of these targets does not have is an error where it is written. This table says what each target has. A module of the library that it does not name is where the nearest module above it is, so `std/net/grpc/status` is `native`, as `std/net/grpc`; a part that every target has is `everywhere` in the table. What has no such module above it works everywhere:

    | Part | Works in |
    |---|---|
    | `std/cloud/aws` | `native` |
    | `std/cloud/storage` | `native` |
    | `std/crypto` | `native` |
    | `Database` of `std/database` | `native` |
    | `std/database/observed` | `native` |
    | `std/database/postgres` | `native` |
    | `std/database/redis` | `native` |
    | `std/database/sqlite` | `native` |
    | `std/encoding/compress` | `native` |
    | `std/foreign` | `browser` |
    | `HttpServer` and `HttpStream` of `std/net/http` | `native` |
    | `std/net/http/around` | `native` |
    | `std/net/http/inner/frames` | `native` |
    | `std/net/http/inner/packing` | `native` |
    | `std/net/http/inner/upgrade` | `native` |
    | `std/net/http/socket` | `native` |
    | `std/net/http/static` | `native` |
    | `std/net/http/upload` | `native` |
    | `std/net/grpc` | `native` |
    | `std/net/kafka` | `native` |
    | `std/net/tcp` | `native` |
    | `std/observe/inspect` | `native` |
    | `std/system/args` | `native` |
    | `std/system/env` | `native` |
    | `std/system/files` | `native` |
    | `std/system/processes` | `native` |
    | `std/system/retry_env` | `native` |
    | `std/system/settings` | `native` |
    | `std/system/tar` | `native` |
    | `std/system/zip` | `native` |
    | `std/web/page/browser` | `browser` |
    | `std/web/page/server` | `native` |
    | `std/web/oauth` | `native` |
    | `std/web/sessions` | `native` |
    | Functions in `extern "js"` blocks (`[FFI-01]`) | `browser` |

    The traits for columns, such as `ToSql` and `FromColumn`, are in every target, so a type that a page shows and a database keeps is written once, in a package for both.

    What only one target has reaches a module for both in two ways, and each has its check:
    - **A module** such as `std/system/files` cannot be imported there, whatever is used of it. The import is the error.
    - **An effect** such as `HttpStream` or `Database` can be named, because the type of a function says that it needs the effect, and is checked as every other effect is: whoever calls the function has it in its own type, or puts a handler around the call. So a package for both can have the function that answers the calls of an API with a feed (`[PRG-24]`) beside what a page uses of it. A module that is only for the browser cannot name it, because nobody could call it there. A `main` that needs an effect which one target of its program does not have is an error at the call, which SHALL name the call, the effect, and the target. A test has no effects on any target (`[MOD-30]`).
  - `browser_modules` names modules that only the browser has, in a package for both, each with everything below it. So a library can have a part that shows its components in a page, and a service can write the same components as HTML. They are checked and compiled only for `browser`, and only modules like them can import them. If `main` is one of them, the package is a page whose other modules a service can use.
  - A module can import a module of a dependency only if that one has every target that the first one has. If the dependency is only for the browser and the imported module uses nothing of the browser, the message SHALL show the lines `targets` and `browser_modules` for the dependency.
  - `asterion run` and `asterion build` use the target `native` if `main` has it, and `browser` otherwise. `asterion test` uses `native` if the package has it, and `browser` otherwise. The tests of a library for both therefore run as machine code, while each command checks the library for both. `--target browser` runs them as JavaScript, too. Tests in `browser_modules` run only there.
  - `--target` chooses `browser`, `native`, or the name of a machine (`[ARC-18]`). A target that the package does not have is an error. If nothing but the first rule above says what a package is for, `--target` says it instead.
  - Node runs the JavaScript of `asterion run` and `asterion test`, so it is needed only by those who write pages, in version 20.11 or later. The JavaScript of a program is made for browsers, and is no way to run a service. It shows no page, so `asterion run` of a program that needs the effect `Browser` is an error that names `asterion dev`.
- **[PKG-04]** A **workspace** is a directory whose `asterion.toml` lists several packages. They share one lock file and one set of dependency versions.
  ```toml
  [workspace]
  packages = ["shop", "shop_api", "tools/check"]
  ```
  - Each entry is a directory inside the workspace that holds a package. The file of a workspace has this list and, for an app, `[app]` (`[PKG-30]`), and nothing else, so a workspace is not a package, and a workspace is not in the list of another one. A package in the list is not below another workspace inside of this one, because it would belong to that one.
  - A package belongs to the nearest workspace above it, if that one lists it. The `asterion.lock` of all packages of a workspace is the one next to the file of the workspace (`[PKG-08]`); they have none of their own.
  - A package from Git has one commit in the whole workspace. Packages of the workspace that name different commits of it are an error.
  - `asterion update` writes the lock file for all packages of the workspace, whichever of its directories it is started in.
  - `asterion check`, `asterion test`, `asterion build`, and `asterion audit` for the directory of the workspace run for each of its packages, in the order of the list. A mistake in a package that others of them use is shown once. The other commands need one package. For an app, `asterion build` and `asterion dev` do what `[PKG-30]` says instead.
  - The packages of a workspace use each other by `path`, like other packages. What each of them allows the others is in its own `asterion.toml` (`[PKG-11]`).
- **[PKG-20]** **A new package:** `asterion new <name>` makes the directory `<name>` with a package of that name in it. `asterion new .` makes one in the current directory, and the name of the directory is the name of the package. Either writes:
  - `asterion.toml` with `name`, the version `0.1.0`, the version of `asterion` (`[PKG-33]`), and no dependencies;
  - `src/main.ast` with a `main` that prints a greeting, and a test. With `--library`, `src/lib.ast` with a public function, an example in its comment (`[CMD-05]`), and a test instead, and no `main`. With `--page`, a page (`[PKG-21]`) instead, with `targets = ["browser"]`: `src/main.ast` with a page of `std/web/page` (`[PRG-200]`), a list of things to do that the browser keeps, with a form and boxes to tick, and a test that needs no browser;
  - `.gitignore` with `dist/`, which `asterion build` writes (`[PKG-19]`).

  A name that is not the name of a package (`[PKG-02]`) is an error, and so is a `<name>` that exists, or an `asterion.toml` in the current directory for `asterion new .`. Then nothing is written. `asterion new .` keeps every file that exists. Inside a workspace folder, `asterion new` adds the package's path to `packages` in the workspace's `asterion.toml`, keeping the file's formatting and comments (`[PKG-04]`). It does not use the network, and does not write outside the directory except for that workspace file.

  With `--app`, the directory becomes a workspace for an app (`[PKG-30]`) instead: it has `asterion.toml` with `packages = ["<name>_api", "<name>_page", "<name>_service"]` and `[app]` with `page = "<name>_page"`, `service = "<name>_service"`, `address = "<NAME>_ADDRESS"`, and `files = "<NAME>_FILES"`, where `<NAME>` is `<name>` in capital letters, and `.gitignore` with `dist/`. The API package declares the effect `Tasks` with `all`, which only reads, and `add`, which can fail, writes `api()` and the check of a title, and has a test. The page package depends on the API and makes a page of `std/web/page` (`[PRG-200]`): it loads the tasks and has a form that adds one. It has `index.html`, `style.css`, which `assets` names, and a test that uses the page with a service in the same process. The service package depends on the API, keeps the tasks in memory, sends the files of the page with `route.files`, and has a test. The lines of both say what the API may do (`[PKG-11]`). Each package has a `version` of `0.1.0`, and `--app` conflicts with `--library` and `--page`.

## 2. Importing from Packages
- **[PKG-05]** The first part of an import path may be the name of a dependency. `import postgres/pool` is the module `src/pool.ast` of `postgres`, and `import postgres` is its `src/lib.ast`. `std` is the standard library and always available. A dependency and a top-level module with the same name are a compile-time error.
- **[PKG-06]** Only declarations that are `pub`, or that an index passes on with `pub import` (`[MOD-33]`), can be imported from another package, and only from packages listed as dependencies. Dependencies of dependencies are not available. The tests of a dependency do not run with the tests of the package that uses it.

## 3. Layers
- **[PKG-09]** A package MAY declare layers. The compiler then rejects imports that cross them in the wrong direction, so the intended architecture cannot erode:
  ```toml
  [layers]
  domain = { modules = ["domain"], uses = [], packages = ["shop_api"] }
  app = { modules = ["app"], uses = ["domain"] }
  adapters = { modules = ["adapters"], uses = ["domain", "app"], foreign = true }
  ```
  - A name in `modules` covers that module and everything below it. Every module except `main`, `lib`, and test files SHALL be in exactly one layer.
  - A module may import from its own layer and the layers listed in `uses`. `main`, `lib`, and test files may import from all of them.
  - `packages` lists the dependencies a layer may import, besides the standard library. Without it, all are allowed.
  - Only layers with `foreign = true` may contain `extern` declarations. `main`, `lib`, and test files are in no layer, so they have none in a package with layers.

## 4. Where a Package Comes From
- **[PKG-13]** A dependency comes from a directory (`path`), from a Git repository in a version (`git`, `version`), or from a Git repository at a fixed commit (`git`, `commit`):
  ```toml
  [dependencies]
  charts   = { path = "../charts" }
  postgres = { git = "https://example.com/postgres.git", version = "2.1" }
  json     = { git = "https://example.com/json.git", commit = "4f2a9c0d4f2a9c0d4f2a9c0d4f2a9c0d4f2a9c0d" }
  ```
  A `version` is one to three numbers, and stands for this version and every later one that is compatible with it (`[PKG-14]`): `"2.1"` is 2.1.0 or a later version before 3.0.0. Before `1.0.0`, it has at least two numbers. A version with a tag after `-` stands only for itself, because it promises nothing. The versions of a package are the Git tags of its repository: `v2.1.3` is the version 2.1.3. If the package is in the directory `packages/json` of the repository, its Git tag is `packages/json/v2.1.3`. A Git tag on a commit where `asterion.toml` says another version is an error.

  A commit is given by its full ID. The name of a branch or a short ID is an error, because it can mean other content later. If the package is not the repository itself, `path` gives its directory in the repository. That directory, and every `path` dependency of a package from Git, SHALL be inside the fetched commit and not behind a link. Fetching a package runs nothing from it: its files are taken as they are in the commit, and no filter of Git changes them. The repository is reached by `http`, `https`, `ssh`, `git`, or as a directory, and in no other way, whatever the settings of Git say, because Git runs a program for every other one. A package from Git SHALL have a version. A package from Git in which the paths of two files differ only in upper and lower case is an error, because not every system can hold both.
- **[PKG-08]** `asterion.lock`, next to the `asterion.toml` of the program that is built, records the version, the commit, and the content hash of every package from Git, including indirect ones, and the Git tag of those that were chosen by version. Builds use it unchanged, and only add packages that it does not have yet; only `asterion update` changes what it says about a package. A package whose content does not match its hash is rejected before any of its files is used. The hash is SHA-256.
- **[PKG-07]** **One version of each package:** A program contains one version of each package, also if several packages need it. If they ask for versions that are compatible, they all get the same one, which is at least the highest that one of them asks for. If no version is enough for all of them, or one of them names another commit, the build fails. The message shows each package that asks, the way to it from the program, and what it asks for. The packages of a workspace count as one program (`[PKG-04]`).
- **[PKG-15]** **Versions are chosen once:** A package that is asked for by `version`, and that `asterion.lock` does not have yet, gets the newest version that `[PKG-13]` allows. Later builds use the version in the file, and do not look at the Git tags. If a package asks for a version that the one in the file is not enough for, the build fails and names the command that chooses again. `asterion update [<folder>] [<package> ...]` chooses again:
  - Without a package, all packages move to the newest version that is allowed. With some, only these move, and what they need in a higher version than the file has. If nothing moves, the command says so. A package that is given by its commit always moves to that commit.
  - `asterion update json@2` changes what the program asks for to `version = "2"`, in the `asterion.toml` of every package of the workspace that asks for a version of `json`, and moves there. Nothing else in the file changes.
  - If a package that the program itself asks for has a newer version that is not compatible, the command says so. It says it only for packages whose Git tags it had to read, and not for versions with a tag after `-`.
  - A Git tag that points to another commit than `asterion.lock` has for its version is an error, because a version never changes. A build that cannot fetch the commit any more says so too. `asterion update --accept json` uses the new commit.
  - An argument with `/`, and `.` and `..`, is a directory of the program (`[PKG-32]`), and every other one is a package.

  Every move is compared first (`[PKG-17]`). If one is refused, no file changes.

## 5. Trust
- **[PKG-10]** Fetching, checking, or building a package SHALL NOT run any code from it. There are no build scripts or install hooks. So a package from a stranger can be looked at and built, whatever its directory contains:
  - No program is started that a setting of the Git repository around the package names, such as a filter or a hook. Only `asterion publish`, which runs the tests of the package anyway, makes its Git tag with these settings.
  - Nothing is written, changed, or removed through a link in the directory of the package or its workspace. A link with the name of a file that a command writes is replaced by that file, and a directory for such a file that is a link is an error. `asterion fmt` leaves out links in a directory.
  - A build takes along only files of the package. Foreign code, a file of a page, or a file of an image that is behind a link out of the directory of the package is an error.
- **[PKG-11]** **What a package may do:** The line of a dependency says with `allows` which system effects (`[PRG-06]`) the package may use in this program. A line without `allows` allows none, as `allows = []` does: the package may only calculate.
  ```toml
  [dependencies]
  titles = { path = "../titles" }                      # may only calculate
  rates  = { git = "https://example.com/rates.git", version = "1.0", allows = ["Clock", "Http"] }
  charts = { path = "../charts", allows = ["IO"] }     # has JavaScript of its own
  ```
  If the program reaches something in a dependency that has another system effect, this is an error of `asterion check`, `build`, `run`, `dev`, and `test`, and nothing is built. The message names the dependency, the effects, for each of them the nearest function, value, or implementation that has it, the shortest way there from `main` or a test, and the line that would allow it.
  - **What has an effect:** A function has the effects of its row, and those of every function that it gives to its caller, in its result or inside of one, also in the fields of a type that is not `opaque`: `fn loader() -> fn() -> String does Files` has `Files`. It does not have those of a function that it gets: `fn fake(body: fn() -> i32 does Files) -> i32` can only handle `Files`, and never use it. The handler of an effect gives the caller what the operations of the effect give, so this counts as well. A value has the effects in its type in the same way, and an implementation those of all of its functions and of the types that it chooses. What a type parameter stands for is known where the function is used, and belongs to whoever uses it.
  - **What the program reaches:** It starts at `main` for `asterion build`, `run`, and `dev`, at each of its own tests for `asterion test`, and at both for `asterion check`. A package without `main` starts at everything public in it instead. The tests of its dependencies are not looked at. From there, the program reaches every function that reached code calls or uses as a value, also inside a closure or a clause of a handler; every top-level `let` value that reached code uses, and the code of that value; every function of an implementation that reached code needs, also for a bound of a type parameter, because the function with the bound can call any of them; and the function that writes a failure of `main` as text (`[PRG-05]`). So a call that is added to the program can make the next check ask for more.
  - **Foreign code** can do things that its type does not show. So a dependency needs `IO`, the effect that stands for foreign code (`[PRG-08]`), as soon as the program reaches one of its `extern` functions, also a private one, and one with `does ()`. A dependency that may use `IO` can do everything that the program can. A file of foreign code is loaded only when the program calls one of its functions.
  - **A line speaks for everything that comes with it:** A dependency has the effects of the packages that it needs itself, because they are in its own types unless it handles them, and their foreign code counts as its own. Each line is only about what is reached through its package, so two dependencies that need the same package can be allowed different things. If the program uses something of a package that it does not name, such as a function of a type that a dependency gave it, one of the dependencies that bring this package has to be allowed to do it.
  - **There is no exception** for a package from a directory, for one of the same workspace, and for those under `[dev_dependencies]`. The standard library is no dependency: what it does is in the types of those who call it.
  - Effects that a package declares, `Fail`, and `Test` are no system effects. They can do nothing outside of the program, so `allows` has no place for them, and a name in it that is no system effect is an error.
  - An effect that nothing public in the package, or in one that comes with it, has is an error in `allows`, so that a later version cannot use it without a word. An effect that the package has and that the program does not reach MAY be there, because `asterion test` and `asterion build` of the same program reach different code.
  - Only the `asterion.toml` of the program that is built counts, not those of its dependencies.
- **[PKG-12]** `asterion audit` says which system effects the program uses, if it has a `main` (`[PRG-78]`), and lists each dependency with the system effects that everything public in it has together, and whether it contains `extern` declarations. A package that the program does not name has the names of the dependencies that bring it. Below each other one are the effects that the program reaches in it, whether they are allowed, and the shortest way there (`[PKG-11]`), and those that are allowed without need. It follows the code from `main`, or from everything public in a package without `main`. The flag `--tests` makes it also follow the code from the tests of the package. If something is not allowed, the command also gives the errors of `[PKG-11]`, and fails.
- **[PKG-19]** **A build says what went into it:** `asterion build` writes the file `dist/build.json` next to what it built. The file names:
  - the version of the compiler, the target, and `library`: the SHA-256 of the standard library and of the code that the compiler adds to every program;
  - the name and the version of the program;
  - `effects`: the system effects in the row of `main`, which is everything the program can do to the outside world (`[PRG-03]`), and `foreign`: whether the build contains foreign code, which can do more (`[PKG-11]`);
  - every package in the program, with its version, the system effects that everything public in it has (`[PKG-12]`), whether it has `extern` declarations, and whether only tests use it. A package from Git also has its address, its commit, and its hash (`[PKG-08]`);
  - `input`: one SHA-256 of everything that the build read, which is the version of the compiler, its `library`, the target, and the name and the content of every source file and every file of foreign code;
  - `output`: the SHA-256 of every file that the build wrote into `dist`, except this one. A build removes the files that an earlier build wrote there and that it does not write itself, so `dist` is the same after the first build and after a later one.

  Two builds with the same `input` SHALL have the same `output` (`[ARC-25]`). So anyone can check a build that someone else made, by building it again and comparing. The file itself is the same for the same build, and contains no time and no path of the machine.

## 6. Changes to a Package
- **[PKG-14]** **Changes are compared:** `asterion publish --check --against <folder>` compares the public declarations of a package with those of an earlier state of it in `<folder>`. It reports which number of a version the change needs, and why, and publishes nothing. If both states have a version, it fails when the version of the package is lower than the change needs.

  | Change | Number |
  |---|---|
  | Removing or changing a public declaration, including any change to an effect row or to a name for the outside (`[TYP-67]`) or an `as _` (`[TYP-80]`) | first |
  | Adding a variant, a field of a record that is not `opaque`, an effect operation, or a trait function without a default | first |
  | Taking the default away from a trait function | first |
  | Containing `extern` declarations for the first time | first |
  | Taking away a target of the package or of one of its public modules (`[PKG-03]`) | first |
  | Moving to an incompatible version of a dependency whose declarations appear in the public ones | first |
  | Being for an incompatible version of Asterion (`[PKG-33]`) | first |
  | Changing, adding, or taking away the default value of a parameter, or adding a parameter with one to a function that has none, or as its first or last parameter | first |
  | Adding a parameter with a default value to a function that has one already, other than as its first or last parameter | second |
  | Public functions have a system effect for the first time (`[PKG-11]`) | second |
  | Adding a public declaration | second |
  | Everything else | third |

  A declaration that an index passes on (`[MOD-33]`) is compared as one of the index. So moving it to another file behind the same index changes nothing, and leaving it out of the index removes it.

  A change that the compiler cannot show to be harmless counts as a change of the first number. The names of parameters are part of a function, because a call can use them, and so are their default values, because a call can leave them out (`[EXP-08]`): a call that leaves out a parameter whose default changed means something else without a change in its code, which the compiler cannot show to be harmless. If the default value is the name of a top-level `let`, only another name is a change, so whoever gives that `let` another value says so in the notes about the version. A new parameter with a default value is harmless only where no call can notice it: a function with a default value already cannot be used as a value, arguments without names never go to a parameter with a default (`[EXP-08]`), and a block after a call goes to the last parameter (`[EXP-50]`). The names of type parameters and the order of the effects in a row are not. What `deriving (Remote)` writes is part of its effect (`[PRG-20]`), so a change of the effect is one change. An implementation is a public declaration if other packages can name its trait and its type. This table is about code that imports the package. What two programs that were built at different times can still send each other through an effect with `deriving (Remote)` is compared by `[PRG-26]`, with another table: an added operation breaks every handler of the effect, and no caller.

  A new function for a type can have the name of one that a program already has from a trait of its own. `value.name()` is then an error in this program that shows how to write each of them (`[EXP-39]`), and never calls the new one without a word. So it stays a change of the second number.

  After a change of the first number, the first number goes up, and the other two are 0. After a change of the second number, the second one goes up, and the third is 0. Two versions are compatible if they have the same first number, and before `1.0.0` the same first two. Before `1.0.0`, each number does the work of the one in front of it: `0.4.2` becomes `0.5.0` after a change of the first number, and `0.4.3` after one of the second. A version with a tag promises nothing until it is finished: from `2.0.0-beta.1` to a later version with the numbers `2.0.0`, every change is allowed. Compared with other versions, it counts as its three numbers.
- **[PKG-17]** **Updates are compared:** When `asterion update` (`[PKG-15]`) moves a package from Git to another commit, it compares the two commits by the table of `[PKG-14]`, and lists each change with the number it needs. The list also says when the public functions of the package have a system effect for the first time, and when it contains `extern` declarations for the first time. If a package then does more in the program than its line allows (`[PKG-11]`), nothing is updated either, and the message shows the line that would allow it. No flag accepts that: the line in `asterion.toml` is where it is said. The versions are read in the order of the move: the new commit needs the version that the changes ask for after the version of the old commit. So a package that changed, and that kept its version or moves back to a lower one, changed more than its versions say. If the package changed more than its two versions say, nothing is updated. `asterion update --accept <name>` updates such a package anyway.
- **[PKG-25]** **Publishing a version:** `asterion publish [<folder>]` makes the Git tag of the version in `asterion.toml` (`[PKG-13]`) at the last commit of the repository, and prints the command that sends it to others. It sends nothing itself. Before that, and in no way that can be turned off:
  - Every file is committed, or ignored by Git. The commit is read as others will get it (`[PKG-13]`), so a file or a dependency that others would not have is found.
  - The version does not exist yet, and is not too low by the table of `[PKG-14]`. It is compared with the nearest lower version that it is compatible with, and with the nearest higher one, because code that uses it can move there. For this, a version with a tag after `-` counts as its three numbers, and it is not compared with others that have such a tag. If the version is too low, the message says the smallest one that is allowed.
  - The tests of the package pass (`asterion test`).

  The versions before it are the Git tags that the repository on this machine has. `asterion publish --check` does everything but the Git tag.

## 7. Pages
- **[PKG-21]** **A page:** `asterion build` writes a page as `dist/main.js`, with its foreign code in folders next to it. It also writes `dist/index.html`, a page that loads `/main.js` from the root of its server, because a page also has addresses such as `/notes/3`, unless the directory of the package has a file `index.html`. That file is then the page, and the build leaves it as it is. So a program needs no HTML to run in a browser. This is about a build for the target `browser` (`[PKG-03]`).
- **[PKG-22]** **Working on a page:** `asterion dev [<directory>]` builds the package as `asterion build` does, and serves its directory at `http://127.0.0.1:<port>/` until it is ended with Ctrl-C:
  - The port is 8080, or the next one that is free. `--port <number>` chooses one, and it is an error if that one is taken. The address is printed once, when the server starts.
  - A path is a file in the directory. `/` is `index.html`, or the page that the build makes if the package has none (`[PKG-21]`). A path to a directory is its `index.html`. An address of the page that is no file, such as `/notes/3`, is the page of `/` when a browser opens it, so that it can be loaded again there. A path that leaves the directory, with `..` or through a link, is refused with the status 403, and a file or directory whose name starts with `.` is not served. The type of a file is said by its extension, and the browser is told not to keep a copy.
  - Every HTML file is served with a short script added, which no file on disk contains. It keeps a connection open to the server, so that the page loads again after each good build, and shows the messages of a failed build over the page. A tab that nobody sees closes its connection, because a browser has six for all tabs of a server together, and loads the page again when somebody looks at it, if there was a good build meanwhile. The panic that ends the program of a page is shown there too, with its calls (`[PRG-94]`).
  - The server watches `asterion.toml` and the files in `src/` of the package and of every dependency from a directory (`[PKG-13]`), and the files directly in the directory of the package, such as `index.html`. Files whose names start with `.` or end with `~`, as editors keep them, are not watched. It compares their times of change and sizes many times a second. After a change it builds again. A good build loads open pages again. A failed build prints its messages as `asterion build` does and shows them in open pages until the next good build; meanwhile the files of the last good build are served.
  - `--api <url>` names a server, such as `http://127.0.0.1:8082`, that gets every request that the directory has no file for, and every request other than `GET` and `HEAD`, with the path of the request after the path of `<url>`. Its answer is passed back as it is, each part as it comes, so that a stream (`[PRG-24]`) arrives while it is open. So a page can use relative URLs (`[PRG-16]`) for both its files and its server. Without `--api`, such a request gets the status 404 or 405. If the server cannot be reached, the status is 502.
  - The command is for one package whose `main` is for the browser (`[PKG-03]`), or a workspace that is an app (`[PKG-30]`), and no other workspace (`[PKG-04]`). A native program is run instead (`[CMD-08]`), and a package without `main` is an error. For a page, it starts no other program. When it ends, nothing is left of it but what the builds wrote into `dist`.
- **[PKG-23]** **Only the runtime that is used:** The JavaScript that the compiler writes for a program, for `asterion build`, `run`, `dev`, and `test`, contains only the parts of the runtime that the compiled program can use, without the comments of the runtime. A program that starts no task has no scheduler of tasks, and one without `Http` has no web client, so a page with a button is small. The parts follow from the compiled program alone, so the output stays the same for the same program (`[ARC-25]`), and what a program does is the same as with the whole runtime. Foreign code (`[FFI-01]`) cannot reach the runtime, only the values that the program passes it, so it needs no part of its own.

- **[PKG-30]** **A page and its service:** A workspace whose file has `[app]` is an **app**: one of its packages is a page, another one the service that the page talks to, and the two are built and started together.
  ```toml
  [workspace]
  packages = ["board_api", "board_page", "board_service"]

  [app]
  page = "board_page"
  service = "board_service"
  address = "BOARD_ADDRESS"
  files = "BOARD_FILES"
  assets = ["icon.svg", "images"]
  ```
  - `page` and `service` are two entries of `packages`, each with a `main`. The page is for the browser without a line about it, and the service is a native program (`[PKG-03]`). The page needs a file `index.html` in its directory, because the service sends that file too.
  - `address` and `files` are the names of two variables of the environment that the service reads (`[PRG-12]`): the address to listen at, such as `127.0.0.1:8082`, and the directory with the files of the page. They are two different ones. Whoever starts the service sets them, and nothing else is passed to it. The service serves the files itself, `/` as `index.html`, as any other route.
  - `assets` MAY name more files and directories in the directory of the page that belong to it. The files of the page are `index.html`, the JavaScript in `dist`, and these. A file or directory inside of an asset whose name starts with `.` is left out, and the build says so.
  - `asterion build <workspace>` writes a directory `dist` in the workspace that can be put on a server as it is: the executable of the service, named after its package, and `page` with the files of the page. The service is a native program, for this machine or the one that `--target` names. The command prints how to start it. The two packages have their own `dist` as well, with `build.json` (`[PKG-19]`).
  - `asterion dev <workspace>` serves the files of the page as `[PKG-22]` says, starts the service at a free port of `127.0.0.1`, with the workspace as its working directory, and passes every other request on to it. An HTML answer of the service gets the script of `asterion dev` too. `--api` cannot be given, because the app has its own service.
  - After a change, only the package is built again that the changed file belongs to, itself or through its dependencies, and the service is started again only when its build gave another program, in the way of `[CMD-08]`. Files in the directory of the service outside of `src/`, such as its data, are not watched. The errors of both builds are shown over the page. A service that ends by itself is a problem that is shown there too, and it starts again after the next good build of it.
  - When the command ends, in whatever way, the service gets the signal `SIGTERM`, and is ended after five seconds if it still runs. After Ctrl-C, the command waits for that.
- **[PKG-31]** **A container image:** `asterion build --image` writes the image of a native program (`[ARC-18]`) as one file, `dist/<package>.tar`, instead of the executable. It needs no other program and no rights of root, and `docker load`, `podman load`, `skopeo`, and `crane` read the file. `[image]` says what the image needs besides the program, and all of it MAY be left out:
  ```toml
  [image]
  name = "ghcr.io/acme/shop"
  files = ["templates", "prices.json"]
  ports = [8080]
  environment = ["SHOP_ADDRESS=0.0.0.0:8080", "DATABASE_URL"]
  ```
  - The image has the executable `/bin/<package>`, which gets the arguments of the start, the `files`, and nothing of any system: no shell and no other program. A program that can open connections with TLS also gets the root certificates of the machine that builds, as `/etc/ssl/certs/ca-certificates.crt`: those in the file that `SSL_CERT_FILE` names, or else in the usual place of the system. Only the certificates in the file are taken, so a private key beside them stays out. A machine without any is an error.
  - `files` are files and directories in the directory of the package. They have the same path in `/app`, which is the working directory. A path out of the package, also through a link, is an error, and so are a name that is not UTF-8 and something that is no file, such as a named pipe. A file or directory inside of one of them whose name starts with `.`, such as `.env` or `.git`, is left out unless `files` names it too, and the build says which these are.
  - The program runs as the user and the group 65532, not as root. It can write nothing in the image, and the image works with a file system that is only for reading. All files belong to root.
  - `ports` are the TCP ports that the program listens at. `environment` lists the variables that it reads (`[PRG-12]`): `"NAME=value"` is set in the image, and `"NAME"` has to be set by whoever starts it. A name consists of letters of English, digits, `_`, `.`, and `-`, and does not start with `-`. The commands that the build prints to load and start the image can be copied as they are, whatever the package names. The label `asterion.environment` names the latter. A value in an image can be read by everyone who has the image, so it is no place for a secret.
  - The name of the image is `name`, or the name of the package, and its tag is the version of the package, or `latest` without one. Its labels say the name and the version of the package, and the commit of the repository around it. If a file of the repository differs from that commit, or the commit does not have a file of the packages or of `files`, for example because Git ignores it, the image names no commit, and the build says why.
  - The image is for each machine whose runtime library is installed, `linux/amd64` and `linux/arm64`, or for the one that `--target` names. An image for both has one index. `--target browser` is an error, and so is a package that is only for the browser (`[PKG-03]`).
  - An app (`[PKG-30]`) gives one image in the `dist` of its workspace: that of its service, by the `[image]` of the service, with the files of the page in `/page`. The variable that `files` of `[app]` names is set to that directory. The one that `address` names is set by `environment` or by whoever starts the image.
  - The same input gives the same bytes: every time is the start of 1970, and the files are sorted. `build.json` (`[PKG-19]`) also has `image`, with the name, the digest that a registry shows, the digest for each machine, the commit, and the variables to set. The files, the certificates, the settings, and the commit are part of `input`.

## 8. Editors
- **[PKG-24]** **A language server:** `asterion lsp` is started by an editor, which speaks the Language Server Protocol with it over the standard input and output until it sends `exit`. The process ends with the code 0 after `shutdown` and `exit`, and with 1 otherwise. Positions count bytes of UTF-8 if the editor offers that, and code units of UTF-16 otherwise.
  - The package of a file that is open in the editor is found as the other commands find it: the nearest directory above the file with an `asterion.toml` (`[PKG-32]`), with the dependencies that it names (`[PKG-05]`). A file outside of any package is a program of its own. For a file that is open, the text in the editor counts, not the one on the disk. `asterion.lock` says which versions are used, and is not written. The server chooses no versions, so a package that is asked for by version and is not in the file yet is an error that says how to choose one.
  - After a change, the server shows the errors and warnings that `asterion test` shows for the package, at the same places and with the IDs of their rules, also in its files that are not open, and removes those that are gone. Problems in `asterion.toml`, such as a dependency that does more than its line allows (`[PKG-11]`), are not shown.
  - The other packages of the workspace that use the package are checked as well after its declarations changed, or after it was saved. An editor that offers to watch files is asked to do so, and everything that is open is checked again after a file changed on the disk.
  - For a place in a file, it shows the type of the code there and, for a name, the declaration that the name refers to with its doc comment (`[LEX-05]`). It leads from a name to its declaration, also to one of the standard library. It lists the declarations of a file, and formats a file as `asterion fmt` does (`[ARC-24]`), unless the file does not parse.
  - The sources of the standard library that the program brings are written into the folder `<version>-<hash>/stdlib` in the folder for files that can be made again: `ASTERION_CACHE` if it is set, and otherwise `asterion` in `XDG_CACHE_HOME`, or in `~/.cache` if that is not set either. `<version>` is that of the program, and `<hash>` the first 12 hexadecimal digits of the SHA-256 of all modules of the library, so that a program with other sources uses another folder. They are written when the server starts, as files that cannot be changed, and a file that is missing or differs is written again.
  - A server that writes a new such folder removes the older ones that nobody used for a day, so that updates do not fill the disk. A server uses the folder of its own version for as long as it runs, and one of another version from the moment that the editor opens a file of it. It says so with a lock on the file `used` in `<version>-<hash>`, whose time is that of the last use. A folder without this file was used when its `stdlib` was made. A folder that another program has locked stays, and so does everything else in the folder around them, such as `git` with the packages that were fetched, and every link. What is removed by mistake is written again when its server starts.
  - A file of the standard library is a module of it and no program, wherever it is: a file in or below a folder that has `prelude.ast`, `core/compare.ast`, and `core/iter.ast`, unless that folder or the one around it has an `asterion.toml`. The modules that are in this folder count, and not those inside the program, so that the folder of another version is read as what it is. The server gives the same answers in such a file as in a program and leads from one file of the folder to another, but it renames nothing there. It gives no hints about code that can stop the program, which are for the code of programs.
  - The errors and warnings of the library are shown like those of a package, so that people can work on it. After a change, those of the changed files come first. If a declaration changed and not only the code in it, the whole library is checked once the editor waits for nothing else. In a folder `<version>-<hash>/stdlib`, no errors and warnings are shown, because nobody changes the library there.
  - It offers the names that `import` can write after `import`: after a `/`, the modules below the part before it, and in the parentheses after the path, the names that the module makes visible to the file. Inside the braces of a record, also after `..order,`, it offers the fields of the type of the record.
  - `textDocument/inlayHint` gives what the code does not say, for the editor to show beside it: the type of a `let` without one, the effects of a function or closure without `does`, and at the end of each `with` the effects that it handles, as `handles Database` or `handles Async, Clock` (`[EXP-51]`). These are the effects that the function gives to its last argument and does not have itself, so they come from its type, also for a function of the program. One that handles nothing, such as `async.scope`, has no hint. Whether the hints are shown is a setting of the editor.
  - From a name, it lists every use of its declaration, `textDocument/references`, and renames it, `textDocument/rename`. Both find the same places: in the files of the package that declares it, of the package that asks, and of the packages of their workspaces, with their tests. This includes the clauses of `handle` for an operation, the implementations for a function of a trait, imports, fields by their names (`[EXP-67]`), fields and arguments that are written as one name with a variable, and names in `${...}`, but never comments. `textDocument/implementation` leads from an operation to the clauses that handle it, and from a trait or its function to the implementations.
  - The name of a module is that of its file, so renaming a module in an import renames the file as well, or the folder of a `lib.ast`, if the editor allows that. If the editor moves a file or folder itself (`workspace/willRenameFiles`), the server changes the imports.
  - The server compiles the changed code before it answers. A rename is refused if a name anywhere would then stand for another declaration, or if there would be a new error, and the message says where. It is also refused for a name that is not valid there, one that something next to it has already, the name of a package, that of a foreign function (`[FFI-01]`), and for declarations of the standard library or of a package from a Git repository.
  - While code is typed, it offers what can be written at a place. After `value.`, it offers the fields of the type of `value` and the functions that `value.name()` can call (`[EXP-39]`), each with its declaration and its doc comment. After the name of a module and a dot, it offers what the module makes visible to the file; after the name of a type, the functions that `Type.name()` can call (`[EXP-40]`); after the name of an effect, its operations and what `deriving (Remote)` wrote for it. After a dot with nothing before it, where a field is needed (`[EXP-67]`), it offers the fields of the record. On a new line of the arms of `match value {`, it offers the variants of the type of `value`. Elsewhere it offers the variables and parameters that the place can use, the latest first, then the declarations and imports of the module with the variants of its types, then the names of the prelude, and at the start of a line the keywords that can start a statement there, or a declaration outside of all braces.
  - It answers from the latest analysis even if the text changed after it, as long as the text before the place on its line is the same in both, and otherwise from the analysis before it. If neither knows the code before a dot, it analyzes the package again, and then the text without the dot and the name after it, without showing what that analysis finds.
  - In the parentheses of a call, it shows the declaration of the function that is called, its parameters, and its doc comment, and marks the parameter that the place is in. The value before the dot of `value.name(` counts as the first argument.
  - Where a name can stand that uses something, it also offers what the file does not import yet: the modules, and the public names, of the standard library, of the package, and of the packages that it uses, that begin with what was typed or have a word that does. They come after everything else, and choosing one adds the import, or the name to the import of the same module. A type, trait, or effect is written by its name, and a function or value with that of its module, unless the file imports functions of that module by name. A function that is called on a value is offered only after a dot. After a dot, what stands before it can be a name that needs an import, and the functions of traits that the file cannot name yet come last. Nothing is offered in comments, in text, and where a new name is written.
  - A message that says what to write carries the change of the text. `textDocument/codeAction` offers it, laid out as `asterion fmt` does if the file has that form: an import that is missing, wrong, or not used (`[MOD-31]`, `[ARC-21]`), a name that is misspelled or called something else here (`[MOD-32]`), an effect that the type of a function does not say (`[EFF-06]`), `?` after a call that can fail (`[EFF-19]`), arms of a `match` and clauses of a `handle` (`[EXP-15]`, `[EFF-39]`), fields (`[TYP-06]`), a bound or `deriving` for a trait (`[TYP-20]`), a conversion (`[TYP-15]`), a type (`[TYP-16]`, `[TYP-41]`), `mut` (`[EXP-07]`), and a new line (`[GRM-01]`). What the person has to write is `todo()` until then. A change of the kind that is safe to repeat, which is that of imports that are not used, is also offered for the whole file.
  - A message that it cannot use gets an error, and the server goes on. It writes nothing to the standard output but messages of the protocol, and no file except the sources of the standard library and `used` beside them.
