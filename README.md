# Asterion

A small, strictly typed language for applications, in which **every function says what it can do**.

```ml
fn total(order: Order) -> i32                                   // only calculates
fn load(id: OrderId) -> Order does Store                        // may use the store
fn pay(order: Order) -> Receipt does Payments, Fail[PayError]   // may take money, and may fail
```

**Status:** an early design. The compiler makes services and commands for Linux, and pages for a browser. Much of the language is still missing.

## Read in This Order
1. [The language](docs/1-language.md): what you write, with examples
2. [The compiler](docs/2-compiler.md): what happens to your code, step by step
3. [Words](docs/3-words.md): every technical word, explained in a sentence or two
4. [The library](docs/4-library.md): every type and function that a program can use
5. [The plan](design/plan.md): what happens next

The exact rules are in [`design/spec/`](design/spec/00-conventions.md). You do not need them to follow along.

## Try It
Install the compiler, and make a first program in a folder of your own:
```text
just install
cd ~
asterion new hello
asterion run hello
asterion test hello
```
`just install` also installs `ast`, a short name for the same program: `ast run hello`.
`asterion new hello --library` makes a package without `main` for other packages, and `asterion init` makes a program in the current folder.

More, from the root of the repository:
```text
cd compiler
cargo run -p asterion-cli -- fmt ../design/examples
cargo run -p asterion-cli -- explain MOD-05
cargo run -p asterion-cli -- test ../tests/conformance/expressions
```

A first page, which `asterion dev` shows at the address it prints, and loads again after each change:
```text
asterion new --page hello
cd hello
asterion dev
```
`asterion dev examples/counter` serves a page with a counter from the root of the repository, and `examples/cart`, a small shop with a cart, is started in the same way. `asterion dev examples/projects_board` starts a page together with its own service, with accounts and a list that stays current on every open page.

A web server, which then answers `curl 'http://127.0.0.1:8081/hello?name=Ada'` with `hello Ada`:
```text
asterion run examples/web_server
```

`just check` runs all checks and tests. `just tools` installs what they need.
