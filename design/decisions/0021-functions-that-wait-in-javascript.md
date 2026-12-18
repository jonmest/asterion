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
- A function with a row variable is in the output twice if the program uses it in both ways.
- A call in code that waits is slower than an ordinary call.
- Calls between functions that wait can be about 4,000 deep before the stack is full, which is less than for ordinary functions. A function that calls itself as its last step becomes a loop and has no such limit.
- A clause of a `handle` for another effect than `Async` cannot wait before its `resume` if the code that called the operation is an ordinary function. The program panics there and says so. A handler for a database that waits for the network needs this, so it is the next thing to build: a function is then also compiled in the second way for each of its effects whose handler waits.
- Foreign code cannot call a function that waits, because it would get a generator. Such a function cannot be passed to it.

## Reconsider if
- JavaScript gets a way to continue ordinary functions later that can be ended from outside.
- The second copies make programs for the browser too large.
