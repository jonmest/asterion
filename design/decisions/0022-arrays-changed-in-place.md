# 0022 — Arrays Changed in Place

**Date:** 2026-12-18

## Context
Arrays are values: `items[i] = x` and `items = items.push(x)` give the variable a new array, and everyone else who has the old one keeps it as it was (`[EXP-07]`). The compiler made a copy each time, so this ordinary code took time that grows with the square of the length:

```ml
let mut total: Array[i32] = []
for i in 0..100000 { total = total.push(i) }
```

Measured under Node 26, with the same loop for `items[i] = x`:

| Elements | `push` before | `items[i] = x` before | `push` now | `items[i] = x` now |
|---|---|---|---|---|
| 10,000 | 87 ms | 65 ms | 7 ms | 4 ms |
| 100,000 | 29,476 ms | 10,717 ms | 14 ms | 16 ms |
| 1,000,000 | about 50 minutes (not run) | about 18 minutes (not run) | 138 ms | 140 ms |

`[EXP-07]` already allows a change in place where nobody can tell the difference.

## Choice
The program marks, while it runs, the arrays that only one variable can reach, and changes only those in place. The compiler decides where the mark can be trusted:
- **Which variables:** a `let mut` variable that holds an array. Closures, clauses of handlers, `return` clauses, and `defer` may use it too: they are part of the same function, so the compiler sees every read and every change. No other function can reach the variable, and no other task (`[EFF-31]`).
- **Which changes:** `x = x.push(v)`, `x = x.set(i, v)`, `x = x.concat(other)`, `x = x.take(n)` (since the step for arrays in records in an array below), and `x[i] = v`, where nothing between the read of the old array and the change can change `x`. They become `array_push_owned` and the others like it: if the old array has the mark, it is changed and kept; otherwise the result is a copy with the mark. What "nothing can change `x`" means depends on who changes it:
  - Only the code of its own block: no change of `x` is inside.
  - Also clauses of a handler: in addition, no operation, no `resume`, no `handle`, no `defer`, and no call that has effects. A clause runs only for an operation, and a call without effects cannot reach one. A task that waits does so through an operation of `Async`, so two clauses cannot take turns between the read and the change.
  - Also closures or `defer`: in addition, no call that may get the closure. Since `[MODE-20]`, that is a call with effects, one of a function as a value that is not known, and one that gets such a function; a closure that is known is looked at itself.
- **Every other read** of such a variable goes through `array_share`, which takes the mark away: passing it to a function, putting it into a record or another array, giving it to foreign code or to `resume`, `let a = x`, and returning it. A read that only gives the array to `items[i]`, `len`, or a function that only reads elements or the length of that parameter, such as `get` and `contains`, keeps nothing and leaves the mark, if nothing can change `x` during that call by the same measure as above. Otherwise `items.any(fn(x) { items = items.push(x); false })` would see its own changes.
- An array starts without the mark, so the first change after the variable gets an array, from wherever, makes one copy.
- The mark is a `true` in a `WeakMap` of the runtime: a map of JavaScript that does not keep its keys alive. The arrays themselves get no extra field, so foreign code sees ordinary JavaScript arrays (`[FFI-23]`). Taking the mark away writes `false`. It was `delete` in a `WeakSet` until 2026-12-29: V8 never makes the table of one smaller, and goes through all of it after every few calls of `delete`. Once a page had 20,000 arrays with the mark, giving away 200,000 others took 7 seconds, and after 100,000 arrays 55 seconds. It takes 0.05 seconds now.

This is in `asterion-core/src/in_place/`, after a program becomes Core, so every target gets it. The tests in `tests/conformance/expressions/EXP_07_changes_in_place.ast`, `EXP_07_changes_in_place_by_handlers.ast`, and `tests/conformance/ffi/FFI_23_arrays_that_javascript_keeps.ast` change an array after it went to each kind of place, and three tests in `asterion-cli` fail if 200,000 changes, one of them from a closure, take too long.

### Handlers and closures
Added on 2026-12-19. A handler that collects into an array, as in

```ml
let mut items: Array[i32] = []
handle body() {
  Emit.item(n) => {
    items = items.push(n)
    resume(())
  }
}
```

copied the array at each operation, because the clause uses `items`. For 20,000 operations under Node 26 on a busy machine, the best of three runs:

| | before | now |
|---|---|---|
| this handler | 849 ms (849 to 982) | 5 ms (5 to 9) |
| the same handler with a `List` and `reverse` | 8 ms | 11 ms |
| a loop that pushes | 3 ms | 4 ms |

The same change made `items = items.push(x)` in place where a closure that only reads `items` exists, and it found a mistake: `items[{ items[0] = 5; 0 }]` read the element after the change, because the read of `items` kept the mark while the position changed it. Such a read now goes through `array_share`.

### Arrays in records
Added on 2026-12-19. State that a loop or a handler keeps in a record copied its arrays at each change:

```ml
let mut state = State { items: [], count: 0 }
state = { ..state, items: state.items.push(x) }
state.items = state.items.push(x)
```

Both lines give `state` a new record, and the new record got a copy of the array. The mark now also says that an array in a field can be changed in place:
- **What is owned:** an array in a field of the record in one of the variables above, or in a field of a record inside it, such as `state.items` or `state.inner.items`. The mark means what it meant: only one place can reach the array. That place is now either a variable or a field of the record in a variable.
- **When ownership passes:** in a step that gives the variable a new record made from the old one, such as `state = { ..state, items: state.items.push(x) }`, `state.items = state.items.push(x)`, `state.items[i] = x`, and `state.inner.items = state.inner.items.push(x)`, with `push`, `set`, `concat`, or `items[i] = x`. Each field of the new record is new code, the same field of the old record, or a change of the same field of the old record. The change is made by `array_push_owned` and the others like it, as for a variable. The old record is not the value of the variable any more, and nothing else has it, so the array goes from the old record to the new one. The step keeps the mark only if nothing in it can change the variable, by the same measure as above, and nothing else in it reads the field that it changes, other than the arguments of the change, which run before it: `state.items[0] = state.items[1]` is in place, but `{ ..state, items: state.items.push(1), count: state.items[0] }` copies. A step that only takes the field over, such as `state.count = state.count + 1`, keeps the mark.
- **When it is lost:** every other read that can reach a field that is changed in this way gives the array away, as a read of an array variable does: `let copy = state`, `{ ..state, count: 1 }` into another variable, `match state`, `fn() state`, passing `state` or `state.items` to a function that keeps it, and returning `state`. A read of the field goes through `array_share`. A read of the whole record, or of a record inside it that has the field, first gives each such field to `array_share`. Reading another field, as `state.count`, and giving the field to `len` or `get` keep the mark.

This needs no new built-in function and no change to the runtime, and code that changes no field of a record in this way gets nothing.

A step must also not be left after an array was changed in place and before the variable has the new record. `{ ..state, items: state.items.push(2), count: if done { break } else { 1 } }` in a loop, or `count: state.count + 1` that does not fit and panics in a test of `assert_panics`, left the old record in the variable with an array that had already changed. So nothing that can panic or leave the step, such as a calculation, a call, an operation, `break`, `return`, or `?`, may run after a change in place. A change with `push`, `concat`, or `take`, which cannot fail and whose arguments are only variables, fields, and constants, runs after the other fields instead: `{ ..state, items: state.items.push(i), count: state.count + 1 }` calculates `count` first, then changes `items`, as the order makes no difference there. A step where that does not hold copies.

Not covered:
- **A variant,** as `node = match node { Element(tag, children) => Element(tag, children.push(x)) }`. The pattern gives `children` to a new variable, which gives the array away, as `let a = items` does for a variable.

### Arrays in records in an array
Added on 2026-12-19. A handler that keeps the open elements of a page in a stack of records, as `examples/ui/src/tree.ast` would with arrays, copied the stack and the array of children at each change:

```ml
type Open = { name: String, children: Array[Node] }
let mut stack: Array[Open] = [Open { name: "", children: [] }]
stack = stack.push(Open { name, children: [] })                       // at each opening element
stack[last] = { ..stack[last], children: stack[last].children.push(node) }
let done = stack[stack.len() - 1]                                     // at each closing element
stack = stack.take(stack.len() - 1)
```

The stack itself is an array in a variable, as above. Its elements are records, and the arrays in their fields are now changed in place too:
- **What is held:** an array in a field of a record that is an element of the array in one of the variables above, where the step changed it in place. The runtime notes for such an inner array the outer array that holds it. The note does not name the outer array itself, but a small value that stands for it, in a second `WeakMap` from each outer array to that value. A map from the inner array to the outer array itself would keep every old outer array alive as long as an array that came from it lives, and through its elements the outer array before it, and so on.
- **When a change is in place:** in a step that puts a record made from the element at the same position back into the array, such as `stack[i] = { ..stack[i], f: stack[i].f.push(x) }`, `stack[i].f = stack[i].f.push(x)`, and `stack[i].f[j] = x`, with `push`, `set`, `concat`, or `f[j] = x`. The inner array changes in place only if its note names the outer array that the change of the stack gets, and that outer array has the mark of the variable. Otherwise the result is a copy with a note for that outer array, if it has the mark. As the change of the stack is in place by the rules above, the outer array stays the same, and the next change of the same inner array is in place.
- **Why the read of `stack[i]` there is different:** the step replaces the record at the same position, so the old record leaves the outer array, which only the variable has. Each of its fields goes to the new record or nowhere. That needs the same position in all reads: the index is a constant or a variable that does not change, as `last` above, and not `stack[next()]`, where each read is another element. Every read of the old record is a field that goes to the same field of the new record, the receiver of a change, or a field that no step changes.
- **What the step may not do,** as for records: change the variable or the index, read a field that it changes other than in the arguments of that change, give the stack away, or run code that can panic or leave the step after a change in place.
- **When the note is lost:** a read that gives an element away, as `let done = stack[top]`, gives each field that a step changes to `array_release`, which removes the note. So does a read of such a field that keeps it, as `stack[i].children` returned or put into a record. Reading another field, as `stack[i].name`, or giving the field to `len` or `get`, keeps the note. Giving the outer array away takes its mark, and with it all notes for it at once, as no note is valid for an outer array without the mark, and an array never gets the mark again. A function of the library that gives elements to someone, such as `get`, `first`, `find`, and `any` with a function, gives the outer array away, as it cannot say which elements it gives. Only `len` and `stack[i]` keep it.
- **`take`:** `stack = stack.take(n)` at each closing element copied the stack, and so lost the mark and all notes. `take` now only calls the new built-in function `array_take`, so that `items = items.take(n)` becomes `array_take_owned`, which shortens the array itself when it has the mark, as `push` makes it longer. This holds for every array in a variable or in a field of the record in a variable. The tree handler uses no other function that shrinks an array; the library has no `pop`.

Under Node 26 on a busy machine, three runs each, with 20,000 elements unless the row says otherwise:

| | before | now |
|---|---|---|
| `stack[0] = { ..stack[0], children: stack[0].children.push(i) }` in a loop | 850 to 889 ms | 7 to 8 ms |
| a handler with `push`, `take`, and 30,000 changes of inner arrays | 2,226 to 2,289 ms | 13 to 20 ms |
| `tree.ast` written with arrays, then `html.render` | 1,794 to 2,251 ms | 362 to 393 ms |
| `tree.ast` with lists, as it is | 323 to 409 ms | the same |
| 10,000,000 reads of elements, which compile to the same code | 239 to 257 ms | 242 to 256 ms |
| 10,000,000 updates of a record, the same code | 608 to 641 ms | 611 to 632 ms |

Core has five more built-in functions: `array_push_held`, `array_with_held`, and `array_concat_held`, which get the outer array as one more argument, `array_release`, and `array_take_owned`, and the library one more, `array_take`. Code that changes no array in a record in an array gets none of them, and compiles to the same code as before, other than in `take`.

Not covered:
- **Deeper:** an array in a record in an array in a record in an array, as `branches[0].leaves[0].values`. The middle array is changed in place, but the innermost one is copied.
- **A record inside the element,** as `stack[i].inner.items`, and a variant or a tuple as the element.

**Every way to write a position, and an array in an array.** Added on 2026-12-31. Two kinds of steps copied the whole array each time, although people write most loops over a table with them:
- **The position:** `rows[i].items = rows[i].items.push(x)` copied if `i` was a `mut` variable that counts, and so did `rows[n % 2]`, `rows[at.x]`, `rows[order[k]]`, and `rows[rows.len() - 1]`. The step calculates the position first and gives it a name, but the read of the old element calculated it once more, and only equal names counted as the same position. Now the name stands wherever the same calculation follows (`in_place/positions.rs`): numbers, constants, variables, fields, elements, and lengths. A variable that can change ends this where the code gives it another value, or where a call could do so because a closure or a clause shares it. The first calculation did not fail, so leaving out the second one loses no panic.
- **An array that is the element itself:** `grid[i] = grid[i].push(x)` copied the row, and `grid[i][j] = x` too. The note is about the element there, and not about a field of it. All else is as for a record.

In JavaScript, an array with fewer than 8 elements gets no note any more and is always copied: that costs less than looking for the note. On rows of three numbers, `grid[i][j] = x` took a quarter longer with notes than with copies, and from 8 elements on it never did.

| Steps | Native, before | now | JavaScript, before | now |
|---|---|---|---|---|
| `rows[i].items = rows[i].items.push(n)`, `i` counts, 40,000 steps | 276 ms | 4 ms | 826 ms | 33 ms |
| the same with `let at = n % 2` before it | 275 ms | 1 ms | 33 ms | 36 ms |
| `grid[at] = grid[at].push(n)`, 40,000 steps | 268 ms | 1 ms | 748 ms | 33 ms |
| `grid[a][b] = n`, rows of 64, 1,000,000 steps | 40 ms | 18 ms | 149 ms | 140 ms |
| `grid[a][b] = n`, rows of 3, 3,000,000 steps | 104 ms | 52 ms | 361 ms | 364 ms |
| `state.items = state.items.push(n)`, 2,000,000 steps | 72 ms | 12 ms | 88 ms | 90 ms |

The times are those of the whole program in user mode, the best of three runs. JavaScript ran under Node.

### On the native target
Added on 2026-12-22. The native target needs no mark: it changes an array in place if its reference count is one, and the variable has that one reference. But a variable that a closure or a clause shares lives in a **cell**, an object of its own, which kept its reference while the array changed, and so did the old record in `state = { ..state, items: state.items.push(x) }`. The count was two, so each change made a copy: 80,000 pushes from a closure took 16.4 seconds, and 40,000 pushes into a record 4 seconds.

Right before a change that the steps above allow, compiled code now calls `ast_empty_place` with the way from the variable to the array, such as "the cell, field 0, element `i`, field 1". If nothing else refers to the records and arrays on that way, the function takes the reference to the array out of its place and leaves an empty array there, which is one object for the whole program. So the array has only the reference that the change got. Otherwise it does nothing, and the change copies. After it, only the function that changes the array runs, which cannot fail, because a position is checked before, and then only code of the step that cannot fail or leave it, by the rule above. So neither a failure nor a panic leaves a variable without its array.

- **No second reference in the function itself.** A step keeps the old record in a variable, as `old` in `let old = state; state = { items: old.items.push(x), count: old.count }`, which would be one more reference. The pass in Core marks such a variable as a place (`Holds::Place`), and native code reads the place again instead of keeping it. That is right because nothing changes the variable during the step.
- **Arrays that tasks share.** Clauses of a handler around `async.scope` change arrays that are marked as shared between tasks. A task that has the only reference to such an array is alone with it, so it changes in place too, and what is added to it is marked as shared.
- **What it does not cover** is what the pass in Core does not cover either, on both targets.

The same change found a mistake in the pass: `let old = items; items = old.push(x); old.len()` in a loop changed the array of `old` as well on JavaScript. A copy that is read after the change, or by a closure, now makes the step copy.

| 20,000 changes, natively | before | now |
|---|---|---|
| `s.items = s.items.push(i)`, alone or in a clause of a handler | 700 ms | 1 to 2 ms |
| `s.items[i] = i` | 1,390 ms | 2 ms |
| `s.inner.items = s.inner.items.push(i)` | 700 ms | 1 ms |
| `stack[0].children = stack[0].children.push(i)` | 700 ms | 1 ms |

### Functions that read an array after another argument
Added on 2026-12-24. A function that only reads an array counted as one only if the array was its first parameter. So `if !has(names, fields, name) { fields = fields.push(..) }` gave `fields` away at each step, and reading an object in JSON copied all fields before each one in a browser. The compiler now looks at each parameter on its own.

The test about loops of the library that copy looked at a second run of this pass over the library, which no longer sees who gets the arrays that the first run changed in place. It looks at the first run now, and that showed more places. Each copied at every step, so the warning that users get for such code is right. They were written anew. Before and after, with 20,000 steps, or as many as the row says:

| | native before | native now | browser before | browser now |
|---|---|---|---|---|
| an object in JSON | 124 ms | 81 ms | 4,872 ms | 143 ms |
| a map in YAML | 529 ms | 194 ms | 3,299 ms | 304 ms |
| a line of text that comes in parts of 20 bytes | 44 ms | 23 ms | 47,387 ms | 78 ms |
| drawing a page with twice as many children | 32,401 ms | 76 ms | 19,747 ms | 96 ms |
| a query with 2,000 lists without items | 3,566 ms | 16 ms | | |
| 60,000 arguments of a program | 12,869 ms | 201 ms | | |

The machine was busy with other work, so only the size of the differences says something. The elements of a page are in a `List` now: the open elements around one wait in a stack, and an array of children that went there could not be changed in place any more. What the arguments of a program cost was not in the test: there, functions gave each other the array, and the pass looks at one function at a time.

### Functions of the library that change a field of a record
Added on 2026-12-25. `map = map.insert(key, value)` is in place because the code of `insert` is put into the step that calls it. `response = response.add_header(name, value)` was not: its value is a new record with a changed array, `{ ..response, headers: response.headers.push(..) }`, and the pass only knew functions whose value is the changed array itself. So each call copied all headers. The code of such a function is put into the step as well now, and after that, everything is as for a step that somebody wrote in this form. A function that calls another one of them, as `with_cookie` calls `add_header`, counts too.

This is for functions of the library that only calculate and have no loops, closures, or early ends. A function of a program is not among them: a panic lists the calls with their lines, and code that was put elsewhere this way has none. So `state = with_item(state, item)` still copies the array of `state`.

Others were quadratic for other reasons, and are repaired in the library:
- **Files in memory** kept each file as one array, and all files in another one. A file is in blocks of 1 KiB now, in a map, and what is in a folder is known without looking through all paths.
- **`kafka.collected`** kept the messages of a partition in an array that the state before the change had as well. They are in a map.
- **HTML** keeps its text in parts that get longer towards the front, so `html"${page}<li>..</li>"` in a loop joins short parts and leaves the long ones.
- **Settings, and a row of CSV by name,** looked for each name in all others.
- **`split_last` in a browser** compared a long separator at each place.

Time of the processor for 8,000 steps, natively, with `growing`, the program of the test. The last three rows are of programs of their own, by the clock.

| | before | now |
|---|---|---|
| 8,000 headers with `add_header` | 162 ms | 1 ms |
| 8,000 cookies | 171 ms | 9 ms |
| appending to a file in memory | 547 ms | 65 ms |
| writing one in parts | 525 ms | 13 ms |
| reading its lines | 60 ms | 11 ms |
| 16,000 files in two folders | 228 ms | 77 ms |
| `kafka.send`, one by one | 315 ms | 18 ms |
| settings with 8,000 names that nobody asked for | 519 ms | 84 ms |
| `html` in a loop | 47 ms | 17 ms |
| 100,000 fields of a row with 5,000 columns, by name | 1,191 ms | 16 ms |
| the same in a browser | 3,806 ms | 39 ms |
| `split_last` of 40,000 letters by 20,000 that almost fit, in a browser | 168 ms | 0.6 ms |

**The test does not measure time.** With `ASTERION_CHECK_OBJECTS=1`, a native program says how many bytes all of its objects had. `growing` does each of 20 things 500 and 4,000 times. Copying everything at each step takes 64 times as many bytes then, and without that it is about 8 times. It sees natively what is copied, but no search through all names, and nothing of JavaScript.

Later on the same day, the tool that looks for such functions went through the other modules. Lists, sorted sets, and streams of Redis in memory copied or sorted all they had at each command, and are trees by their places now. A pattern for paths with many `{` without a `}` looked at the rest of the text for each of them. Two packages, the labels of a metric, and the claims of a token had loops of the same kind.

`with_header` is still quadratic, on purpose: it looks at all headers for one with the same name, and gives a new array. With the few dozen headers of a request nobody can measure that.

**`fold` changes its state in place.** Added on 2026-12-25. `items.fold([], fn(all, item) all.push(item))` copied the array for each element, because the variable of the loop in `fold` and the parameter `all` were two names for it. In a language of this family that is what people write first. The code of `fold` and that of the closure now come to the place of the call before the step for arrays in place, as they did later for native programs, and `all` is the variable of the loop. Nobody can tell the difference, because `fold` reads that variable only for the next round and at the end. This is done for the functions of the library that have a step `state = combine(state, item)`, which are the two `fold`, and only if

- the closure is written in the call,
- the type of the state has an array or text in it,
- and no closure in it keeps the state for later. That one needs the state of its time.

32,000 elements:

| State | native before | after | in a page before | after |
|---|---|---|---|---|
| an array | 1,490 ms | 1.2 ms | 2,770 ms | 1.6 ms |
| an array in a record | 1,519 ms | 2.4 ms | 2,381 ms | 1.2 ms |
| a map | 19 ms | 4 ms | 13 ms | 7 ms |
| a set | 17 ms | 4 ms | 13 ms | 6 ms |
| text | 286 ms | 3 ms | 1.7 ms | 1.5 ms |

A state that a loop copies is copied here as well: an array that a pattern takes out of a record, and one that a function of the program changes. What a panic lists in a page now also has the calls that code came to the place of.

**Recursion changes its arrays in place too.** Added on 2026-12-25. `go(rest, all.push(x))` at the end of `go` copied the array in each call: 32,000 elements took 1,366 ms natively and 2,415 ms in a page, and take 0.5 ms and 1.3 ms now. With a map, 22 ms and 20 ms became 7 ms and 11 ms. Both targets went back to the start of the code for such a call (`[EXP-30]`), but each by itself, and after the step for arrays. Core now makes the loop before that step, and the parameters are its variables. The arguments keep their order: one whose variable a later argument reads waits until all are calculated. If a closure keeps a parameter, each round has a variable of its own, and an array in it is copied. For the same reason, an array in a parameter that is `mut` changes in place now. The first change copies it, because the caller can still have it, and in a page its mark is gone then.

This is only done if a parameter that changes can have an array or text in it, and if all of these calls pass the types that the function got. All other functions stay as they were, so the loops that the targets make are still needed: only they can pass other types, evidence, and handlers to the next round. A walk through a tree, as `visit(right, visit(left, all).push(value))`, still copies the array in each inner call, which is not at the end: the caller could still have it. A tree with 32,767 nodes takes 1.6 seconds natively and 3 in a page. That needs what a function of a program needs in a loop: a caller that says that it gives the array away.

**An array in a tuple changes in place too.** Added on 2026-12-25. `state = (state.0.push(x), state.1 + 1)` and `let (all, sum) = state` before `state = (all.push(x), sum + x)` copied the array in each step, because this step only knows fields of records. Core now gives each part of such a tuple a variable of its own before it (`whole/parts.rs`): that is what a person would write, and nothing else has to know about tuples. 32,000 elements took 2.6 seconds natively and 3.2 in a page, and take 1.4 ms and 2.8 ms now. The tuple is made again only where the program uses it as a whole. A variable stays one tuple if

- a closure, a clause, or deferred code has it as well,
- it gets a value that is not written as a tuple, such as the result of a function,
- or it gets one in code whose failure is caught in the same function, where a person could see one part changed and another one not.

If a later part can `break` or `continue` out of the step, or needs the old value of an earlier one, the earlier one waits in a variable, and is copied in the second case. A debugger shows `state.0` and `state.1` instead of `state`. A tuple with no array, map, or text in it stays as it is.

## What we did not choose
- **Only at compile time:** a change happens in place only where the compiler can prove that the array is fresh and nobody has it. That needs the order of all reads and changes through loops, `break`, and handlers, and a variable that gets its array from a call, as in `let mut grid = zeros.to_array()`, could never be changed in place, because nothing says that the result is fresh. The mark gets both with less code: the compiler only finds the reads that give the array away.
- **A mark per variable instead of per array:** a second hidden variable would have to change at every read that gives the array away. Core has no expression for "do this, then read", and a block in an argument becomes a function in JavaScript.
- **A count of the names for each array:** JavaScript cannot see when a name goes away, so the count would need code at every assignment of every array, also those that never change.
- **Another structure behind `Array`,** such as a tree with 32 elements in each node, whose old versions stay as they were: a change copies only one path of the tree, also when the array has many names. But reading an element gets slower, patterns over arrays and the generated code would change everywhere, and foreign code would need a conversion each time an array crosses (`[FFI-23]`).
- **Leaving it to `map` and `filter`:** a loop that builds an array is ordinary code, and many programs cannot be written with those.

## Costs
- **A warning says so.** Added on 2026-12-19. A change in a loop or in a clause that copies the array gets a warning from `[EXP-07]` with the reason and what to do, if the variable is declared outside of the loop or handler and the same code does not also shorten or replace the array, as a stack does. The pass for arrays in place records each change that it did not make in place, and why, and the compiler turns the record into the warning. There is none for tests, test files, other packages, or a change for which the pass has no reason. The shapes below that are not covered each have a reason: a variant, a deeper array, two positions, a position that the step changes or that a function calculates, and a value from a call that can change the variable.
- **The warning also sees functions.** Added on 2026-12-25. `state = with_item(state, item)`, where the program itself has `with_item`, copied the array in silence, although the same change in the loop gets a warning if it copies. The pass now knows which functions of a program change an array of a parameter, and the warning names the function. How often that happens was counted in the 41 packages of `examples/`, the 3 of `packages/`, and 609 programs of the conformance tests: in no loop, clause, `fold`, or recursion of the examples and tests, and in 6 loops of 2 packages, which are written anew. 10 functions of the examples are of this kind, but nothing repeats them there. `fold` and recursion with such a function copy as well and get no warning; the comment of `fold` says it.
- An array that is never changed in this way costs nothing: no mark, and no code.
- A variable that is changed in place pays a look into the set for each change, and a removal from it for each read that gives the array away.
- A loop that gives the array away in each round, as in `for i in 0..n { items = items.push(i); log(items) }`, still copies in each round. So does a change of an array in a variant, in a record in a record in an array, or in a record in an array in a record in an array. A loop or a clause that changes such an array copies it each time, and nothing says so; a warning could say it for exactly these shapes: `x = match x { V(.., a) => V(.., a.push(v)) }`, `s[i].r.a = ..` or `s[i] = { ..s[i], r: { ..s[i].r, a: .. } }`, and `s[i].a[j].b = ..`, each in a loop or a clause, and `s[i] = { ..s[j], a: s[j].a.push(v) }` with two different positions. The stack of open elements is not among them any more.
- A step that changes an array in a record in an array copies it if a function of the program calculates its position, as `stack[top(stack)].items = stack[top(stack)].items.push(x)`, or if the position is another one the second time. `let last = top(stack)` first makes it in place.
- A read of an element of such an array, as `let done = stack[top]`, pays a removal from the map of notes for each field that a step changes. `get`, `first`, `find`, and other functions of the library that give elements away take the mark of the whole array, so the next change copies it and the inner arrays once.
- A field after a change in place that can panic, such as `count: state.count + 1`, is calculated before the change instead, if the change is `push`, `concat`, or `take` with constants or variables that do not change as its arguments. Otherwise the step copies.
- A function that changes an array in a record in place pays a removal from the set for each changed field at each read that gives the record away.
- A change whose new value comes from a call with effects, in a variable that a clause changes, copies, as in `items = items.push(render(x))` where `render` performs an operation. So does every change of a variable that a closure changes, if the new value comes from a call. Writing `let next = render(x)` first, and then `items = items.push(next)`, makes it in place.
- A clause that reads the variable, resumes or waits, and then changes it, as in `let old = items; resume(()); items = old.push(n)`, copies, because `old` is given away.
- The compiler knows the functions that only read a parameter by looking at their Core, not at their type. A function of another kind, such as one that takes a `local` array, is treated as one that keeps it. Core has no modes, and a `local` parameter would not be enough by itself: the function may put the array into a `mut` variable of its own (`[MODE-05]`) and change that in place, which would change the array of the caller.
- Core has nine more built-in functions, which only this step makes, and the library one more, `array_take`. Every target needs them.
- **Other targets:** a target for machine code would count the names of each array and record, as Lean, Koka, and Swift do. An array is then changed in place if its count is one, and an array in a record in an array if the counts of the outer array, the record, and the inner array are each one. It needs no notes: `array_share` and `array_release` do nothing there, `array_push_held` ignores its first argument, and the compiler marks the same places. The steps of this decision still say where a target may change an array at all, and the rule that nothing may leave a step after a change holds for every target.

## Reconsider if
- A target for machine code arrives, which can count names exactly. It could keep the same built-in functions and decide differently inside them.
- Changes of arrays deeper in records and arrays turn out to matter in real programs.
