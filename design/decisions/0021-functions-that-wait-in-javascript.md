# 0021 — Functions That Wait in JavaScript

**Date:** 2026-12-18

## Context
`Async.sleep` and every network call have to give the processor back to JavaScript and go on later. Decision 0014 compiles all code to ordinary functions, which cannot do that: an operation there has to be answered before JavaScript does anything else. That decision named this as the point to reconsider.

## Choice
- A function whose effects include `Async` becomes a generator, which is a JavaScript function that can stop in the middle and go on later. It calls another function that waits with `yield*`. All other functions stay ordinary functions.
- The runtime starts `main` and continues it. A generator gives the runtime a request, such as "wake me in 20 milliseconds", and the runtime continues it when the request is done.
- A function with a row variable, such as `map`, is compiled in both ways. A call uses the generator if its effects there include `Async`, and the ordinary function otherwise. The compiler knows this at every call.
- A function value can be an ordinary function where the type allows one that waits. So a function that waits is marked when it is made, and code that waits looks at the mark before it calls a function value.
- A `handle` or `try` around code that waits is a generator as well. Its clauses work as decision 0014 says, and a failure still uses `throw`, which passes through generators.
- `defer` becomes `finally`, as before. A generator that is ended from outside runs it, which is what cancelling a task will need.

## What we did not choose
- **`async` and `await` of JavaScript:** Such a function cannot be ended from outside, so a task could not be cancelled, and its `defer` could not be run. Each step also waits for a turn of the platform, even if nothing has to wait.
- **Generators for all code:** One way to compile is simpler, but every program would be slower, also one that never waits.
- **Only one copy of a function with a row variable, as a generator:** `map` and `fold` are in the inner loops of most programs.
- **Finding out at run time whether a called function waits, everywhere:** Only code that waits pays for the look at the mark.

## Costs
- A function is in the output more than once when the program uses it in more than one way: both with and without a waiting row variable, or with different sets of its effects handled by clauses that wait. Only the copies that the program uses are in the output.
- Any clause that can wait (including one that waits only after `resume`) makes its whole handler count as waiting, so code under that `handle` calls every operation of that effect through the waiting copy, even if another operation of the same effect never waits.
- A function value or closure whose row names an effect with a waiting handler in code that `main`, a test, or a top-level value can reach, without also naming `Async`, carries both an ordinary function and a generator behind its mark, because a function uses the handlers around the place where it is called, not where it was created. Nesting such closures without `Async` in their rows repeats the inner closure inside both parts of the outer one. When no handler in the program waits for an effect, or when `Async` is in the row, only one part is emitted.
- A trait function that uses a waiting effect or row variable gets an extra entry on each implementation for each waiting copy that the program uses, and using a declared function with such an effect as a value wraps its two copies in a small function.
- The object of an implementation with a row parameter, as in `impl[E] Debug for Job[E]`, serves every row. Its functions that make closures with that row are therefore the copies whose closures carry both parts, also where the row never waits.
- A call in code that waits is slower than an ordinary call.
- The scheduler for tasks is in the runtime of every program, also of one without tasks: about 27,000 bytes more. Leaving out the parts of the runtime that a program does not use would remove this.
- A task that never reaches an operation of `Async` cannot be cancelled, and no other task runs meanwhile.
- Calls between functions that wait can be about 3,400 deep before the stack is full on Node 26, and about 1,900 deep when they go through a function value, both less than for ordinary functions. A function that calls itself as its last step becomes a loop and has no such limit.
- Foreign code cannot call a function that waits, because it would get a generator. Such a function cannot be passed to it.
- The real `Files` and `Console` input handlers wait only when `main` names both `Async` and the effect; otherwise they block, while `Http`, `HttpServer`, and `HttpParts` wait whenever `main` names them.

## Reconsider if
- JavaScript gets a way to continue ordinary functions later that can be ended from outside.
- The second copies make programs for the browser too large.
