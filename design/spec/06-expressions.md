# 06 — Expressions, Pattern Matching & Control Flow

## 1. Expression-Oriented Semantics & Blocks
- **[EXP-01]** Asterion is expression-oriented: blocks, `if`/`else`, `match`, and `handle` evaluate to a value.
- **[EXP-02]** A block `{ stmt1; stmt2; expr }` evaluates each statement in order and yields the value of its final expression; if the block ends with a statement or is empty (`{}`), it yields `()` (`Unit`). A separator after the final expression changes nothing.
- **[EXP-45]** **No ignored results:** An expression used as a statement, other than the final one, SHALL have type `Unit` or `Never`. If the expression is an `if`, a `match`, or a block, this holds for the value of each branch. To discard a value on purpose, write `let _ = expr`. Only the value of `echo(value)` may be left alone (`[PRG-77]`). So a `Result` that nobody looks at is a compile-time error, and a failure never gets lost without a word. For a call that can fail (`[EFF-19]`), the message says to pass the failure on with `?`, or to write `let _ =` if it does not matter.
- **[EXP-63]** **A task that gives nothing** may stand alone as a statement, also at the end of code whose value is `Unit`, so `scope.spawn { ... }` needs no `let _ =` if it gives a `Task[Unit]` or a `Task[Never]` (`[EFF-21]`), or a task whose value is one of these, as `scope.spawn { async.scope(fn(inner) { inner.spawn { ... } }) }` does. Nothing gets lost: the scope waits for the task and passes its failure on (`[EFF-35]`). Any other `Task` has a result that somebody wants, or it would not make one, so `[EXP-45]` holds for it. If that is the `Result` of a call without a `?`, as in `scope.spawn { save(note) }`, the message SHALL say to write the `?`, so that the failure is not lost.
- **[EXP-03]** Evaluation order is strictly left-to-right for function arguments, tuple elements, record fields, binary operands, and pipeline stages.

## 2. Bindings & Local Mutability
- **[EXP-04]** `let pattern = expr` introduces immutable bindings scoped to the enclosing block; irrefutable patterns (identifiers, tuples, records, single-variant ADTs) are permitted directly. Any other pattern needs an `else` (`[EXP-53]`).
- **[EXP-53]** **`let` with `else`:** In a block, `let pattern = expr else { block }` takes a pattern that may not fit. When it fits, its names hold in the rest of the block around the `let`, and otherwise `block` runs. It can use neither the names nor the value that did not fit.
  - `block` SHALL have type `Never`, so it leaves: with `return`, `break`, `continue`, a failure, or a `panic`. It runs with the effects of the function around it, and leaving runs the pending `defer` expressions per `[EXP-33]`.
  - A pattern that always fits, with an `else`, gets a warning.
  - An `else` after the block of an `if` belongs to that `if`.
  - The rest of the block counts as one level of nesting for the limit of `[ARC-20]`.
```ml
let Some(user) = find(id) else { Fail.raise(NoUser) }
```
- **[EXP-05]** `let mut ident = expr` introduces a locally mutable binding; `mut` is restricted to local bindings and parameters and SHALL NOT appear on module-level bindings.
- **[EXP-06]** Shadowing an existing local binding in the same or inner scope with a new `let` is permitted.
- **[EXP-07]** Assignment has type `Unit` and requires its leftmost variable to be declared `mut`. `[GRM-10]` defines where it may appear.
  - `x = v` replaces the value of `x`.
  - `x.f = v` means `x = { ..x, f: v }`, and `x[i] = v` replaces `x` with an array that has `v` at index `i`. Other holders of the old value SHALL NOT see the change. The compiler MAY change the value in place if nobody can tell the difference.
  - **Changes that copy:** A change of an array that the compiler cannot change in place gets a warning if it is in a loop (`for`, `while`, `while let`) or in a clause of a handler, and the variable is declared outside of that loop or handler. The changes are `x = x.push(v)`, `x = x.concat(v)`, `x = x.set(i, v)`, `x = x.insert(i, v)`, `x = x.remove(i)`, `x = x.take(n)`, and `x[i] = v`, also through fields and elements, as in `x.f = x.f.push(v)` and `x[i].f = x[i].f.push(v)`, and `x = f(x, v)` where `f` is a function of the program that makes such a change of its parameter, directly or through another one. The warning says that each step copies the whole array, so that the time grows with the square of its length. It says in one sentence why this change is not in place, such as when the position can change during the step, that the array is inside a variant, that a function makes the change, which cannot know that nobody else needs the old array, or that the value comes from a call that can change `x`, and what to do about it, such as keeping the position in a `let` before the change. It is about time only: the program means the same either way. A function that calls itself other than at its end with the array that it changed, and gives the array back, as in `visit(right, visit(left, all).push(value))` over a tree, gets the warning as well, unless it needs the old array for another call. There is no warning for a change that is in neither a loop, a clause, nor such a function, for an array that the loop or handler makes new in each round, for an array that the same loop or handler also makes shorter or replaces, as a stack does, for the code of a `test` or of a test file (`[MOD-03]`), for the code of other packages, or if the compiler has no reason to give. Loops that run a few times get no exception, because a change that copies in such a loop is rare. A native program changes more in place than one for the browser, because it knows while it runs whether somebody else needs the array, and its `push` and `concat` share the elements with the old array, so they get no warning there unless something in the elements is closed as soon as nobody uses it, as a file is, which the warning then says. So the warning is about the targets of the module (`[PKG-03]`), or about the target that a command builds, and about native programs if neither says one. If a module is for both and only a page copies, the warning says that it is so in the browser.
- **[EXP-54]** **Assignment with an operator:** `a += b` means `a = a + b`, and `-=`, `*=`, `/=`, and `%=` mean the same with their operator. The place `a` is worked out once, so in `counts[next()] += 1`, `next` is called once. Everything else follows `[EXP-07]` and the operator (`[TYP-23]`): the variable is declared `mut`, other holders of the old value do not see the change, the old value of the place is read before `b` is evaluated, and `a` and `b` have one type, whose trait does the calculation. There is no `++`, `--`, `&&=`, or `||=`: the message says what to write instead.
  ```ml
  state.count += 1
  counts[word.char_len()] += 1
  ```

## 3. Function Calls, Labeled Arguments & Pipelines
- **[EXP-08]** Function parameters MAY be called positionally or by label (`transfer(from: a, to: b, amount: 100)`); once a labeled argument is used in a call, all subsequent arguments in that call SHALL be labeled. Every parameter SHALL be given exactly once, unless it has a default value (below). A function name cannot be overloaded. Renaming a parameter of a `pub` function is a breaking change.
  - **Default values:** A parameter of a function MAY have a default value after `=`, which a call that leaves the parameter out gives it:
    ```ml
    type Kind = | Main | Danger

    fn button(label: String, kind: Kind = Main, disabled: Bool = false, run: fn() -> Unit) -> Unit {
      if !disabled { run() }
    }

    fn actions(busy: Bool) -> Unit {
      button("Add") { add() }
      button("Delete", kind: Danger, disabled: busy) { delete() }
    }
    ```
  - A parameter with a default value is given only by its name, also if it is the first one: `files.in_memory(contents: [("a.txt", "old")]) { main() }`. Only the value before a dot goes to the first parameter without it (`[EXP-39]`). Arguments without a name go to the parameters without a default value, in their order, so a reader counts only those, and the meaning of a call does not depend on which parameters with a default it leaves out. A block after a call goes to the last parameter (`[EXP-50]`).
  - A default value SHALL be a value of the type of the parameter. `[EXP-65]` says what can be one.
  - `caller` is the place of the call as a `String`: the path of the file in its package, its line, and its column, as `src/app.ast:42:15`. The parameter has the type `String`. A library uses it to tell calls apart by where they are written, as `state` of `std/web/page` does (`fn state[T](first: T, at: String = caller)`). A function that passes its own place on writes it as an argument: `state(first, at: at)`.
  - The default values are filled in after the arguments that the call writes, which are evaluated first, in the order of the code (`[EXP-03]`). Only a call by the name of the function, or as a method (`[EXP-39]`), fills them in. A function that has a parameter with a default value SHALL NOT be used as a value, as in `items.map(format)`, because the type of the value would have to say which parameters it can leave out: the error says to write a closure, `items.map(fn(item) format(item))`.
  - Only functions declared with `fn`, also in an `extern` block or a trait, have default values. Those of a function of a trait hold for all types that have it, so an implementation that writes the function gets every argument and repeats none of them. The parameters of an operation of an effect have none, because its handlers get every argument; a closure and a function type have no names for their parameters.
  - The formatter writes `name: Type = value`. Hover and the signature of a function show the default value as it is written. Which changes of default values other packages notice is in `[PKG-14]`.
- **[EXP-65]** **What a default value can be:** One word or one text, so that a signature stays readable and shows all of it:

  | Default value | Example |
  |---|---|
  | A literal as `[TYP-16]` lists them: a number, also with a minus sign, a text without `${}`, `true`, `false`, or a character | `most: usize = 100` |
  | A text with a tag (`[EXP-29]`), without `${}`, between two `"` | `since: Date = date"2027-01-31"` |
  | A variant without fields of the type of the parameter, by its name alone (`[TYP-40]`) | `only: Option[T] = None` |
  | `[]`, for an array or a list without elements | `headers: Array[Header] = []` |
  | The name of a top-level `let`, alone or after its module | `limits: Limits = usual` |
  | `caller` (`[EXP-08]`) | `at: String = caller` |

  - Any other value gets a name first: `let usual: Limits = Limits { most: 100, wait: 5 }`. That `let`, or the function of a tag, SHALL be visible to everyone who can see the function (`[MOD-12]`), so that they can look it up. Another parameter is no default value.
  - The function of a tag SHALL have no effects and no type parameters, and take two arrays, the first of `String`. If the compiler checks the texts of a tag, as for `date"..."` (`[PRG-58]`), it checks this one too. So a default value has no effects, and is the same value at every call.
- **[EXP-09]** Shorthand punning is permitted when the variable name matches the parameter label (`transfer(from:, to:, amount:)`).
- **[EXP-10]** **Pipelines:** `x |> f` means `f(x)`, and nothing more. On the right of `|>` stands a function, and the value on its left is the one argument that it gets. No other argument is ever added.
  ```ml
  text |> json.parse?                 // json.parse(text)?
  entries |> most_requested(_, top)   // most_requested(entries, top)
  3 |> (fn(n) n * n)                  // 9
  ```
  - The function is written as a name, alone or after `.` (`xml.read`, `Order.new`), as a call with a gap (`[EXP-11]`), or as any expression in parentheses, such as a closure. A name is called as it is in `f(x)`: parameters with a default value get it (`[EXP-08]`), and `x |> order.add` is the call `order.add(x)` (`[EXP-39]`).
  - A call without a gap is what stands for the function then: `x |> f(y)` means `f(y)(x)`. If `f(y)` gives no function, it is a compile-time error, and the message SHALL show the call with the gap, `f(_, y)`. For `x |> f()`, it shows `f`.
  - The value on the left is worked out first, then what stands on the right, from left to right, and then the function is called. So the steps happen in the order in which they are read (`[EXP-03]`).
  - A `?` after the function is about what the call gives (`[GRM-16]`).
  - `x |> f(_, y)` makes no function: it is compiled as `f(x, y)` is.
- **[EXP-11]** **A gap:** `_` as an argument of a call is a gap, and the call is then a function that waits for this argument: `f(_, a)` means `fn(value) f(value, a)`. It stands wherever a function can.
  ```ml
  numbers.map(clamp(_, min: 0, max: 10))
  names.filter(title.contains(_))
  let greet = message(_, from: "Ada")
  ```
  - A gap MAY have the name of a parameter, `f(a, key: _)`, and MAY be in the call of a method, `text.replace(_, "b")`, of a variant, `Some(_)`, and of an operation of an effect. There is none for the value before a dot: `_.name` is a compile-time error, and the message says to write `fn(value) value.name`.
  - It belongs to the innermost call around it, so `f(g(_))` means `f(fn(value) g(value))`. A call has at most one. For two, the message says to write a closure.
  - **What is worked out when:** The other arguments, the value before the dot, and the function, if it is an expression, are worked out once, from left to right, when the function is made. `f(_, next())` means `{ let second = next(); fn(value) f(value, second) }`. A default value is that of the call.
  - The types, the effects, and the modes are those of this closure: what the other arguments do belongs to the code around the gap, and what `f` does belongs to whoever calls the function. If `f` can fail, the function gives a `Result`, as every call without a `?` does (`[EFF-18]`), and `[EFF-60]` says where that is an error. A `?` in another argument leaves the code around it, and `f(_, a)?` is a compile-time error, because the function was not called yet. The message says so.
  - A block after a call (`[EXP-50]`) is an argument like the others, so `f(_) { body }` waits for the argument before the block. The call of a `with` has no gap (`[EXP-51]`), because it is made at once.
- **[EXP-50]** **A block after a call:** `f(a, b) { body }` means `f(a, b, fn() { body })`. The block is a closure without parameters (`[EXP-26]`), and it is the last argument. When it is the only argument, the parentheses are left out: `f { body }`.
  ```ml
  lock.run {
    let count = load()
    save(count + 1)
  }
  div {
    class("add-form")
    h2 { text("New note") }
  }
  ```
  - Without parentheses, the function SHALL be named by a lower-case name, alone or after `.`: `div`, `html.div`, `Ui.section`, and the method call `lock.run` (`[EXP-39]`). `Name { ... }` with an upper-case name creates a record. `f() { body }` is a compile-time error, because `f { body }` says the same.
  - The `{` SHALL be on the same line as the end of the call. A `{` at the start of a line begins a new statement (`[GRM-02]`).
  - Between `if`, `while`, `match`, `handle`, or `in` and their `{`, a block never follows a call (`[GRM-13]`): `if ready(x) { a }` runs `a` when `ready(x)` is true.
  - The block is the argument of the last parameter of the function, whatever the arguments before it are, with names or without: `button("Add", disabled: busy) { ... }` gives the block to `run`, the last parameter of `button`, and the other arguments go to the parameters before it as `[EXP-08]` says, so that parameters with a default value between them can be left out. An argument with the name of the last parameter as well as a block is the error that the parameter is given twice. A function whose last parameter does not take a function cannot have a block after a call, as before.
  - The block follows every rule of a closure: what it may use from outside (`[MODE-20]`), `local` and `kept` (`[MODE-41]`), and its effects, which the type of the function's parameter allows and passes on to the caller. Its value is its last expression. `return`, `break`, and `continue` SHALL NOT leave it, because they would look as if they left the function or loop around the call (`[EXP-22]`). `?` and `Fail` leave it as from any closure, and then the call can fail and is treated as every call that can (`[EFF-19]`): `database.transaction { ... }?`.
- **[EXP-51]** **`with`:** `with` at the start of a statement passes the rest of its block to a call, so that functions that each take a block, such as handlers, do not nest one inside the other. `with f(a)` followed by the statements `rest` up to the end of the block means `f(a) { rest }` (`[EXP-50]`). With names of parameters before `=`, the rest becomes a closure with these parameters: `with x = f(a)` means `f(a, fn(x) { rest })`, and `with x, y = f(a)` means `f(a, fn(x, y) { rest })`. A parameter is a pattern and may have a type, as in a closure (`[EXP-26]`): `with (key, value): (String, i32) = f(a)` has one parameter, a tuple.
  ```ml
  fn main() {
    with log.to_standard_error
    with storage.in_folder(folder)
    with routes.requests
    with scope = async.scope
    http.serve(address(), routes())?
  }
  // means
  fn main() {
    log.to_standard_error {
      storage.in_folder(folder) {
        routes.requests {
          async.scope(fn(scope) {
            http.serve(address(), routes())?
          })?
        }?
      }?
    }?
  }
  ```
  - It is only another way to write the nested form, and it means exactly the same, except that a failure of the rest needs no `?` at each call around it: the types, the effects, the modes, and the order of evaluation are those of the nested form. The call is the last statement of the block, so its value is the value of the block, and the value of the rest is its last expression, which the call gets from the closure.
  - What follows `with` (and `=`) SHALL be a call with its arguments in parentheses or a function named by a name, alone or after `.`, as before a block (`[EXP-50]`): `with f(a)`, `with f`, `with lock.run`, `with Ui.section`. `with f()` is a compile-time error, because `with f` says the same. The rest is the argument of the last parameter, as a block after a call is (`[EXP-50]`), so it MAY follow arguments with names, as in `with framed(before: "<", after: ">")`. The call SHALL NOT have a block after it, because the rest is its block, and no gap (`[EXP-11]`), because it would not be made. A `?` may follow the call, as in `with postgres.database(url)?`. Anything else after `with`, such as `with x + 1`, is a compile-time error.
  - **`?` after a `with`** is about the function that is called, and not about the rest. If the effects that this function declares name a `Fail`, as those of `postgres.database` do, the call SHALL have a `?`, and otherwise it SHALL NOT. The failures that only the rest passes on, through a type parameter for effects, were marked there with a `?`, and go on without another one. So the call of a `with` never gives a `Result`: `with` is the one place where a failure of a call is not in its value, because the value is that of the block around the `with`. To look at a failure of the whole, put the `with` and the rest into a block of `attempt` (`[EFF-49]`).
  - A `with` SHALL have at least one statement after it in its block. Otherwise it is a compile-time error, because it would pass nothing to the call.
  - The rest follows every rule of a block after a call (`[EXP-50]`), also with parameters: `return`, `break`, and `continue` SHALL NOT leave it, because they would look as if they left the function or loop around the `with`. `?` and `Fail` leave it as from any closure.
  - A `with` may be in any block with statements: the body of a function or test, a branch, a loop, a closure, a block after a call, and the rest of another `with`. A `defer` before a `with` belongs to the block around it, and runs after the call has ended (`[EXP-34]`). A `defer` after a `with` belongs to the rest, and runs when the rest ends, while the function that was called still runs.
  - A message about the call, such as a function that takes no function as its last parameter, or a function whose last parameter takes another number of parameters than `with` gives, names the line of the `with`. A message about the rest names the line in the rest.
  - The formatter keeps each form as it is written; it never turns one into the other.

## 4. Pattern Matching & Exhaustiveness
- **[EXP-12]** `match scrutinee { pat1 => expr1, pat2 => expr2 }` evaluates arms top-to-bottom and executes the first matching arm.
- **[EXP-13]** Supported patterns:
  - Literals (`0`, `"ok"`, `true`, `'a'`), wildcards (`_`), and variable bindings (`x`).
  - Tuples `(p1, p2)` and records `{ field1: p1, field2, .. }` (`..` ignores remaining fields).
  - ADT variants (`Some(x)`, `Err(NotFound)`).
  - Lists and arrays (`[]`, `[a, b]`, `[first, ..]`, `[first, ..rest]`), per `[EXP-49]`.
  - Or-patterns (`Pending | Retrying => ...`); every alternative in an or-pattern SHALL bind the exact same set of variable names with identical types and modes.
  - As-patterns (`x @ Some(_)`), binding the whole matched value alongside inner destructuring.
  - Texts with a tag (`path"/orders/${id}"`), per `[EXP-68]`.
- **[EXP-49]** **Lists and arrays:** `[a, b]` creates a `List` where one is expected, and otherwise an `Array`. `[a, ..rest]` creates a `List` that starts with `a` and continues with the list `rest`.
  - In a pattern, `[a, b]` fits exactly two elements, and `[a, ..]` fits one or more. `[a, ..rest]` fits a `List` with one or more, and `rest` is the list without the first one.
  - `..rest` SHALL NOT be used with an `Array`, because it would copy all elements.
- **[EXP-68]** **A text with a tag as a pattern:** Where a tag (`[EXP-29]`) makes steps, such as the path of an address, the same text takes them apart again:
  ```ml
  match (request.method, request.path()?) {
    (Get, path"/orgs/${org}/apps") => active_apps(org)?
    (Get, path"/files/${..}") => file(request)?
    _ => http.not_found()
  }
  ```
  - The tag is a function, found as for an expression. Its result SHALL be an `opaque` type around an `Array[String]` that has the trait `Steps` of `std/core/steps`, and the value has that type. `Steps` has no functions: it says that the tag puts each value into one step of its own.
  - The text begins with `/`, and is cut at each `/`. A step of it is a fixed text, which the step of the value has to equal, or one `${ }` alone, with a new name for the whole step, a `String`; with `_`; or, as the last one, with `..` for all steps that are left, also none. `/` alone has no steps.
  - `..` MAY have a new name after it, as in `path"/orders/${..rest}"`. `rest` has the type of the whole value, with the steps that are left, so the same tag takes it apart again. For `/orders`, it is `/`.
  - The pattern means the same as `[ ]` with these elements (`[EXP-49]`), also for `[EXP-15]`.
  - **For a tag with such a result, in a pattern and in an expression,** these are compile-time errors: a text that does not begin with `/`, an empty step, a `/` at the end, a step `.` or `..`, a `?` or a `#`, and a `${ }` that is not a whole step.
  - The compiler SHALL warn about a fixed step that looks like a name in another language, as `:org`, `*rest`, `$org`, `{org}`, and `<org>`; about a `%` with two hexadecimal digits after it, because the text is written without codes; and about a name in a pattern that a variable there has already.
  - In an expression, `${ }` SHALL NOT have a `..`.
  - A text without a tag SHALL NOT have a `${ }` in a pattern.
- **[EXP-14]** Arms MAY carry boolean guards (`pat if cond => expr`). Guards SHALL be pure.
- **[EXP-15]** Every `match` expression SHALL be statically checked for **exhaustiveness** (all reachable values covered) and **redundancy** (unreachable arms emit a warning).
- **[EXP-16]** Guarded arms (`if cond`) are NOT assumed exhaustive by the compiler unless an unguarded fallback covers the remaining cases.

## 5. Control Flow
- **[EXP-17]** `if cond { a } else { b }` requires `cond: Bool` and unifies the types of both branches; it desugars to `match cond { true => a, false => b }`.
- **[EXP-18]** `if cond { a }` without an `else` branch requires `a: Unit` and evaluates to `()`.
- **[EXP-46]** `if let pat = expr { a } else { b }` runs `a` when the pattern matches, with its variables bound, and otherwise `b`. It desugars to a `match`, and `[EXP-18]` applies when `else` is missing.
- **[EXP-47]** `&&` and `||` evaluate the right side only when the left side does not decide the result.
- **[EXP-19]** `for pat in items { body }` iterates over any type implementing the `Iter` trait `[TYP-34]`; `body` has type `Unit`. `a..b` and `a..=b` create a `Range` of integers, or of days (`[TYP-100]`), without and with the upper end; if the start is greater than the end, the range is empty. `[TYP-66]` has the functions of a range. A stream has its own rules (`[EXP-60]`).
  - `for pat: T in items { body }` says the type of each value, as `let pat: T = value` does. It decides what `items` leaves open, such as what a row or a line is read as. The type is that of the whole value, also for a pattern with several names: `for (name, count): (String, i32) in pairs { ... }`.
  - The values SHALL have this type, and nothing is converted on the way. If they have another one, the message is at `items` and shows the type.
  - If nothing says what the values of a stream are, the message SHALL say to write the type there.
  ```ml
  for sale: Sale in database.query_stream(sql"select item, cents from sales")? { cents += sale.cents }
  ```
- **[EXP-60]** **`for` through a stream:** `for pat in stream { body }` goes through a `Stream` of `std/core/stream` (`[PRG-120]`): the values that come one after the other from a file, a query, or another task. It reads one value, runs `body` with it, and then reads the next one, so the function has the effects `E` of the `Stream[T, E]`.
  - Each loop begins at the start of the stream. Two loops through `files.lines("server.log")` open the file twice, and what is read twice from outside can be different. An array is for values that are read once and used twice: `let lines = files.lines("server.log").to_array()?`.
  - If `E` names a `Fail`, reading can fail, and a `?` SHALL follow the stream: `for pat in stream? { body }`. It passes on what goes wrong at any value, also at the first one, and stands there because the loop reads the values. If `E` names none, there SHALL be no `?`. A `Fail` that only a type parameter of the function hides is not seen, as with a call (`[EFF-19]`).
  - A function that gives a stream does not fail itself (`[PRG-120]`), so there is one `?`, whether the stream is made in this line or before it. If a call gives a stream and can fail as well, each has its own: `for pat in open(name)?? { body }`.
  - `for pat in channel { body }` goes through `channel.stream()` (`[EFF-23]`).
  ```ml
  for line in files.lines("server.log")? {
    if line.contains("ERROR") { print_line(line) }
  }
  ```
- **[EXP-61]** **The loop closes its stream** (`[PRG-121]`) once, however it ends, so nothing stays open after a `break`:
  - After the last value, `break`, or `return`, the stream is closed, and then the program goes on. If closing fails, that failure goes on through the `?` of the loop. After a `return`, it takes the place of the value.
  - If a failure, a cancelled task (`[EFF-36]`), or a panic in a request (`[PRG-100]`) ends the loop, the stream is closed as well, and that goes on. A failure of closing is then left out: the first one says what went wrong, and only one can go on.
  - A task that is cancelled while it closes a stream does so to the end, as with `defer`, and stops then.
  - The value of a `return` is worked out before the stream is closed, and the pending `defer` expressions of `body` run before that too.
  - A stream that the program goes through with `next` itself is closed with `close`.
- **[EXP-20]** `while cond { body }` and `while let pat = expr { body }` repeat while the condition or pattern holds; `body` has type `Unit`.
- **[EXP-21]** `break` exits the innermost enclosing loop; `continue` advances to the next iteration; both have type `Never` and run pending `defer` expressions per `[EXP-33]`.
- **[EXP-22]** `return expr` exits the enclosing function or closure immediately (type `Never`) and runs pending `defer` expressions per `[EXP-33]`. `return expr` can leave a `handle` body. In a clause of a `handle`, it answers the operation (`[EFF-12]`), and `break` and `continue` SHALL NOT leave the clause. `break` and `continue` SHALL NOT leave a closure.

## 6. Record Updates & Field Access
- **[EXP-23]** `{ ..base, f1: v1, f2: v2 }` constructs a new record of the same type as `base`, overriding only the specified fields; all specified fields SHALL exist on the record type and match their declared types. As in a record creation, a field without a value takes the variable of its name: `{ ..base, total }` means `{ ..base, total: total }`.
  - `base` is any expression. There is one, and it comes first, before the fields that take the place of its own. The message for another place, for a second one, for `...` in place of `..`, and for the name of a type before the `{` SHALL show how it is written.
  - There SHALL be at least one field. `{ ..base }` alone says the same as `base`.
- **[EXP-25]** Tuple elements are accessed by zero-based index (`pair.0`, `pair.1`).
- **[EXP-67]** **A field by its name:** `.title` names the field `title` of a record. It is a value of the type `FieldOf[R, V]` of `std/core/record`, where `R` is the record and `V` the type of the field. Any function can take one:
  ```ml
  fn doubled[R](record: R, number: FieldOf[R, i32]) -> R {
    number.set(record, number.get(record) * 2)
  }

  doubled(order, .total)               // `FieldOf[Order, i32]`
  settings.default(.pool.size, 5)      // `FieldOf[Config, u32]`
  let title: FieldOf[Order, String] = .title
  ```
  - **What it has:** `field.get(record)` is the value of the field in a record, `field.set(record, value)` the record with another value in it, and `field.names()` the names of the code, from the outside in. `"${field}"` is these names with a `.` between them. The three belong together, because only `.title` makes a `Field`.
  - **A path:** `.pool.size` is the field `size` of the record in the field `pool`. Every name but the last one is that of a field that always holds a record. What is in an `Option`, an array, or a variant has no path, because it may not be there.
  - **Which record is meant** follows from the place alone: the parameter, the type after the name of a `let`, or the type of the field or the result that it is a value for. The code after it counts as well (`[TYP-41]`). If nothing says it, the message SHALL say to write the type at a `let`. There is no other form with the type in it.
  - The record SHALL have the field, and the code SHALL see it: outside of its module, an `opaque` type has no fields (`[MOD-14]`), and a type parameter has none anywhere. The message for a name that the record does not have names the one that is most like it. Where a text stands and a `Field` is needed, the message shows the field.
  - **It is no function.** `orders.map(.total)` is a compile-time error, whose message shows `fn(order) order.total`. Nothing turns the one into the other by itself. A function that got a `Field` makes one with a gap (`[EXP-11]`): `records.map(field.get(_))`.
  - It is neither a value with a name before the dot nor a call. `.title.trim()` is a compile-time error, whose message shows the closure, and so is `.Paid`, because a variant is written without a dot.
  - A line that begins with `.` goes on with the line before it (`[GRM-01]`). So `.title` never begins a statement.

## 7. Closures
- **[EXP-26]** A closure is written with `fn`, as the type of a function is: `fn(x, y) x + y`, `fn() 0`, or `fn(x: i32) -> i32 { ... }`. Its body is one expression or a block. With a result type, it is a block. A declaration has a name after `fn`, and a closure has `(`. The body of a declaration is a block, or `=` and one expression, which means the same as a block with only that expression: `fn double(x: i32) -> i32 = x * 2` is `fn double(x: i32) -> i32 { x * 2 }`. The expression may start on the line after `=` and ends where the value of a `let` would (`[GRM-01]`). The result type is still written (`[TYP-16]`). A `test` has a block, and a function without a body, in an `effect` or an `extern` block, has no `=`.
- **[EXP-27]** Closure parameter types, return types, effect rows, and modes are inferred from context and captured bindings per `[MODE-20]`. Each is inferred on its own: a closure with a result type and without `does`, as `fn(text: String) -> Unit { print_line(text) }`, has the effects that its code has. `does ()` says that it has none.

## 8. String Interpolation & Tagged Templates
- **[EXP-28]** Plain interpolated strings (`"Hello, ${name}!"`) require each interpolated expression to implement `Display`, and evaluate to `String`. `value.display()` gives the same text as `"${value}"`. There is no third way, such as `to_string()`, and the message for a call of `to_string` that does not exist names these two.
- **[EXP-29]** A tagged template calls the function named by its tag with two arguments: an `Array[String]` of the static fragments and an `Array[V]` of the interpolated values, where the function's second parameter determines `V`. There is always one more fragment than there are values. The two SHALL NOT be joined before the call.
  - A tag that is the name of an imported module calls the function of that name in the module, so `import std/text/regex` is enough for `regex"[0-9]+"`.
  - A tag is a function of the file or an import, also where a variable has the same name: `time < time"2027-01-31T08:30:00Z"` compares the variable with the moment in the text. Only if there is neither, the tag is a variable with a function in it.
  - Between `"`, a `\` that begins none of the escapes of `[LEX-16]` stays as it is, together with the character after it, because it can mean something to the tag: `regex"\w+@\w+\.com"` has the fragment `\w+@\w+\.com`. `\u` begins an escape only before a `{`.
  - The escapes mean what they mean in every string. So `\\` is one `\`, and `regex"\\$"` is the pattern `\$`, which matches a dollar sign, while `regex"\$"` is the pattern `$`, which matches the end of the text.
  - **Values of several types:** Without more, every value has the type `V`. `from` and a trait after the type of the second parameter say that each value has a type with this trait, whose function makes the `V` of it. So the signature says what can stand in a `${}`:
  ```ml
  trait ToSql { fn to_sql(self) -> SqlPart }

  fn sql(text: Array[String], values: Array[SqlPart] from ToSql) -> Query { Query { text, values } }

  sql"select * from users where id = ${id}"
  // calls sql(["select * from users where id = ", ""], [id.to_sql()])
  ```
  - The trait has one function without a body, which takes `self` alone and has the result `V`. It MAY have effects, which the template then has. `from` stands only after the second of two parameters, whose type is an array, and not in a trait, an implementation, or a closure. It is a part of the signature (`[PKG-14]`). A call of the function with `( )` gives it an array of `V`, as if `from` were not there.

## 9. Tail-Call Optimization
- **[EXP-30]** **Self-Tail-Calls:** Direct self-recursive calls in tail position SHALL execute in constant stack space. If they pass the types that the function got, the parameters are the variables of a loop, so `collect(rest, all.push(item))` changes the array in place where that loop does (`[EXP-07]`), except in a parameter that a closure keeps. That is also so if the new value has a name before the call, as in `let more = all.push(item)` and then `collect(rest, more)`, and nobody needs the old one after that.
- **[EXP-48]** Running out of stack or memory is a `panic`, never undefined behavior.

## 10. Cleanup with `defer`
- **[EXP-32]** `defer expr` is a statement that schedules `expr`, of type `Unit`, to run when the enclosing block ends. It takes effect only once execution reaches it.
  ```ml
  let tx = Db.begin()
  defer tx.rollback_if_open()
  let user = find_user(id)?   // if this fails, the rollback still runs
  tx.commit()
  ```
- **[EXP-33]** Deferred expressions SHALL run however the block ends: normally, through `return`, `break`, `continue`, or `?`, or because a handler stopped it per `[EFF-13]`. A `panic` that ends the program is the only exception, per `[MODE-26]`.
- **[EXP-34]** Deferred expressions in a block run in reverse order, last declared first, after the block's result has been computed. In a loop body they run at the end of each iteration.
- **[EXP-35]** A deferred expression runs with the same effect handlers in scope as its block, and its effects count toward the enclosing function's effect row.
- **[EXP-36]** A deferred expression SHALL NOT fail outward:
  - An operation returning `Never` (e.g., `Fail.raise`) SHALL be handled inside the deferred expression; otherwise it is a compile-time error. The same holds for calling a function with such an effect, or with a row variable that does not have the bound `NoFail` (`[EFF-45]`).
  - `return`, `break`, `continue`, and `?` SHALL NOT exit the deferred expression. A failure that does not matter there is left out on purpose: `defer { let _ = Files.remove(path) }`.
  - If a handler outside the deferred expression stops any other operation it performs, the program panics.
- **[EXP-38]** A call made while its function has pending deferred expressions is not a tail call, so `[EXP-30]` does not apply to it.

## 11. Method Calls & Indexing
- **[EXP-39]** **Calling a function of a type:** Each type has one module: the one that others import it from (`[MOD-34]`). A type that every module knows without an import, such as `Option`, has the module that gives it to the prelude. A function belongs to the type of its first parameter, whatever is in the brackets, or to every type if that is a type parameter. `value.name(args)` calls the function `name` of the type in this module (`[MOD-45]`), with `value` as the first argument, and arguments that do not fit it are an error. If the type has none there, the call is of the function `name` of a trait that the type implements and that the calling module can name. Nothing else is looked at, also in the library, and no import of the module is needed. So `tx.commit()` and `Tx.commit(tx)` are the same call.
  - **A type and a trait with the same function:** If the type has the function, and so does a trait that the calling module can name and that the type implements, the call is a compile-time error. The message shows both: `Order.total(order)` and `Priced.total(order)`. Otherwise a new version of the package of `Order` could bring a function `total`, and `order.total()` would call that one without a word. If the package of the type implements the trait itself, it knows both, and the function of the type is meant, as with `items.max()`.
  - The type of `value` SHALL be known at that point; otherwise the compiler asks for an annotation, at the parameter if `value` is a parameter of a closure (`[TYP-41]`). A type parameter, a tuple, and a function have no module, so only traits give them functions.
  - **The traits that a module can name** are those that it declares, those that it imports, directly or through an imported module whose name can be written before that of the trait, as in `shapes.Area`, and those of the prelude, also if the module has something else with their name. If several of them have the function, the call is a compile-time error that lists them and shows the call for each, `Trait.name(value, args)`. But a trait whose name the module hides comes after the others.
  - **No such function:** The message SHALL say what to write, and not how the function was searched for. It gives the first of these that fits:
    1. `name(value, args)`, if the calling module or one that it imports has a function `name` for such a value.
    2. The name that the function has here, or one that is close (`[MOD-32]`).
    3. The `import` of a trait that has the function.
    4. The trait that has it and that the type does not implement, with the `deriving` or the implementation to add, if this package can add it.
    5. For a type of this package, the start of the declaration, `fn name(value: Type)`, and the file that it belongs in, which is that of the type.
    6. For any other type, a function of the program, `name(value)`. It can also be written `value |> name` (`[EXP-10]`).
- **[EXP-64]** **A function for something else:** If neither the module of the type nor a trait has a function `name` for `value.name(args)`, but the module has one that belongs to something else, the message SHALL name it, what it takes first, and how it is called. In `http`, `fn text(status: i32, text: String) -> Response` does not belong to `Response`, so `response.text()` has this message, and calls the function `text` of a trait if there is one. A package can thus add a function for one of its types, or for none, without a change for calls on the others. If the type has a function that people may call by this name (`[MOD-32]`), or one whose name has it as a word, the message SHALL name that one instead: `page.text()` names `read_text`.
- **[EXP-40]** `Type.name(args)` calls the function `name` that the module of `Type` has for it, as in `[EXP-39]`, if that function takes or gives a `Type`: one of its parameters or its result has the type, or contains it, as `Option[Type]` does. If the module has none like this, it is that of a trait. So `Duration.parse(text)` and `Date.parse(text)` are two functions, although one import has both types. The name before the dot says what a call is about, also when a module has several types:
  ```ml
  Duration.seconds(5)          // fine: `seconds` gives a `Duration`
  Time.seconds(5)              // error: it neither takes nor gives a `Time`
  ```
  - **After an effect stands an operation:** `Effect.name(args)` performs the operation `name` of the effect, which is what a handler answers. Every other function is called after its module, also one that uses the effect, or by its name alone where it is declared or imported. So a call tells apart what a handler answers and what is only code:
    ```ml
    Files.remove(path)           // fine: an operation, which a handler of `Files` answers
    files.read_text(path)        // fine: a function of `std/system/files`, which uses `Files`
    files.read_text(path)        // error: write `files.read_text(path)`
    files.remove(path)           // error: write `Files.remove(path)`
    ```
    The messages for the last two SHALL say what to write.
- **[EXP-41]** To call a function stored in a record field, put the field access in parentheses: `(button.on_click)(event)`.
- **[EXP-42]** `items[i]` reads the element at index `i` of an `Array`, where `i: usize`. An index out of range is a `panic`. `items.get(i)` returns an `Option` instead.
- **[EXP-52]** **A position that is not in the array in the code:** `[1, 2, 3][3]`, an array written in the code with an index that is a number written in the code and is not less than the number of its elements, always panics (`[EXP-42]`). The compiler gives a warning at it (`[ARC-21]`), which says how many elements the array has and names `get` as the function that gives `None`. It is a warning and not an error, because the program is valid.
