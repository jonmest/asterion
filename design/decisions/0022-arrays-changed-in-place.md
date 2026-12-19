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
- **Which changes:** `x = x.push(v)`, `x = x.set(i, v)`, `x = x.concat(other)`, and `x[i] = v`, where nothing between the read of the old array and the change can change `x`. They become `array_push_owned` and the others like it: if the old array has the mark, it is changed and kept; otherwise the result is a copy with the mark. What "nothing can change `x`" means depends on who changes it:
  - Only the code of its own block: no change of `x` is inside.
  - Also clauses of a handler: in addition, no operation, no `resume`, no `handle`, no `defer`, and no call that has effects. A clause runs only for an operation, and a call without effects cannot reach one. A task that waits does so through an operation of `Async`, so two clauses cannot take turns between the read and the change.
  - Also closures or `defer`: in addition, no call at all, because any call may get the closure.
- **Every other read** of such a variable goes through `array_share`, which takes the mark away: passing it to a function, putting it into a record or another array, giving it to foreign code or to `resume`, `let a = x`, and returning it. A read that only gives the array to `items[i]`, `len`, or a function that only reads elements or the length of its first parameter, such as `get` and `contains`, keeps nothing and leaves the mark, if nothing can change `x` during that call by the same measure as above. Otherwise `items.any(fn(x) { items = items.push(x); false })` would see its own changes.
- An array starts without the mark, so the first change after the variable gets an array, from wherever, makes one copy.
- The mark is membership in a `WeakSet` of the runtime: a set of JavaScript that does not keep its members alive. The arrays themselves get no extra field, so foreign code sees ordinary JavaScript arrays (`[FFI-23]`).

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
state = { state with items: state.items.push(x) }
state.items = state.items.push(x)
```

Both lines give `state` a new record, and the new record got a copy of the array. The mark now also says that an array in a field can be changed in place:
- **What is owned:** an array in a field of the record in one of the variables above, or in a field of a record inside it, such as `state.items` or `state.inner.items`. The mark means what it meant: only one place can reach the array. That place is now either a variable or a field of the record in a variable.
- **When ownership passes:** in a step that gives the variable a new record made from the old one, such as `state = { state with items: state.items.push(x) }`, `state.items = state.items.push(x)`, `state.items[i] = x`, and `state.inner.items = state.inner.items.push(x)`, with `push`, `set`, `concat`, or `items[i] = x`. Each field of the new record is new code, the same field of the old record, or a change of the same field of the old record. The change is made by `array_push_owned` and the others like it, as for a variable. The old record is not the value of the variable any more, and nothing else has it, so the array goes from the old record to the new one. The step keeps the mark only if nothing in it can change the variable, by the same measure as above, and nothing else in it reads the field that it changes, other than the arguments of the change, which run before it: `state.items[0] = state.items[1]` is in place, but `{ state with items: state.items.push(1), count: state.items[0] }` copies. A step that only takes the field over, such as `state.count = state.count + 1`, keeps the mark.
- **When it is lost:** every other read that can reach a field that is changed in this way gives the array away, as a read of an array variable does: `let copy = state`, `{ state with count: 1 }` into another variable, `match state`, `fn() state`, passing `state` or `state.items` to a function that keeps it, and returning `state`. A read of the field goes through `array_share`. A read of the whole record, or of a record inside it that has the field, first gives each such field to `array_share`. Reading another field, as `state.count`, and giving the field to `len` or `get` keep the mark.

This needs no new built-in function and no change to the runtime, and code that changes no field of a record in this way gets nothing.

Not covered:
- **An array in a record in an array,** as a stack of open elements: `stack[last] = { stack[last] with children: stack[last].children.push(node) }`. The record in `stack[last]` is reachable through every array that has the same records, such as a copy made by `stack.take(n)` or `let copy = stack`, and the mark of the inner array cannot be removed from all of them when the outer array is given away without going through every element. A sound way: the mark of an inner array names the outer array that holds it (a `WeakMap` instead of the `WeakSet`), and an inner change is in place only if that outer array is the one in the variable and has the mark itself. Giving the outer array away then takes the mark from all inner arrays at once. A read that gives an element away, as `let done = stack[top]`, gives each changed field of it to `array_share`. That needs three more built-in functions with the outer array as an argument, a map instead of the set in the runtime, and a pass over paths through elements. It also needs `stack = stack.take(n)` in place, because the handler in `examples/ui/src/tree.ast` takes the top off the stack at each closing element, and `take` copies the stack and gives the old one away: after that, the next change of the inner array would copy it again. `take` is a function of the library that is not only a call of a built-in function, so it would need a built-in function of its own. Together about twice the code of this step, and a change to the library.
- **A variant,** as `node = match node { Element(tag, children) => Element(tag, children.push(x)) }`. The pattern gives `children` to a new variable, which gives the array away, as `let a = items` does for a variable.

## What we did not choose
- **Only at compile time:** a change happens in place only where the compiler can prove that the array is fresh and nobody has it. That needs the order of all reads and changes through loops, `break`, and handlers, and a variable that gets its array from a call, as in `let mut grid = zeros.to_array()`, could never be changed in place, because nothing says that the result is fresh. The mark gets both with less code: the compiler only finds the reads that give the array away.
- **A mark per variable instead of per array:** a second hidden variable would have to change at every read that gives the array away. Core has no expression for "do this, then read", and a block in an argument becomes a function in JavaScript.
- **A count of the names for each array:** JavaScript cannot see when a name goes away, so the count would need code at every assignment of every array, also those that never change.
- **Another structure behind `Array`,** such as a tree with 32 elements in each node, whose old versions stay as they were: a change copies only one path of the tree, also when the array has many names. But reading an element gets slower, patterns over arrays and the generated code would change everywhere, and foreign code would need a conversion each time an array crosses (`[FFI-23]`).
- **Leaving it to `map` and `filter`:** a loop that builds an array is ordinary code, and many programs cannot be written with those.

## Costs
- An array that is never changed in this way costs nothing: no mark, and no code.
- A variable that is changed in place pays a look into the set for each change, and a removal from it for each read that gives the array away.
- A loop that gives the array away in each round, as in `for i in 0..n { items = items.push(i); log(items) }`, still copies in each round. So does a change of an array in a record in an array, or in a variant. A handler that keeps open elements in a stack of records, as `examples/ui/src/tree.ast` would with arrays, therefore still copies: the array version of it took 1,061 ms for 20,000 elements, against 152 ms with lists.
- A function that changes an array in a record in place pays a removal from the set for each changed field at each read that gives the record away.
- A change whose new value comes from a call with effects, in a variable that a clause changes, copies, as in `items = items.push(render(x))` where `render` performs an operation. So does every change of a variable that a closure changes, if the new value comes from a call. Writing `let next = render(x)` first, and then `items = items.push(next)`, makes it in place.
- A clause that reads the variable, resumes or waits, and then changes it, as in `let old = items; resume(()); items = old.push(n)`, copies, because `old` is given away.
- The compiler knows the functions that only read their first parameter by looking at their Core, not at their type. A function of another kind, such as one that takes a `local` array, is treated as one that keeps it. Core has no modes, and a `local` parameter would not be enough by itself: the function may put the array into a `mut` variable of its own (`[MODE-05]`) and change that in place, which would change the array of the caller.
- Core has four more built-in functions, which only this step makes. Every target needs them.

## Reconsider if
- A target for machine code arrives, which can count names exactly. It could keep the same built-in functions and decide differently inside them.
- Changes of arrays in records in arrays turn out to matter in real programs, such as a stack of open elements in a handler.
