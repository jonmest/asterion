# Measurements and Experiments

Two experiments from before the design was made smaller. Their code was thrown away.

## Can Effects Be Inferred?
Checked on 2026-12-16 with a throwaway checker for a small part of the language: 29 programs that should be accepted and 28 that should be rejected, including the examples of `[EFF-08]`, `[EFF-30]`, and `[MODE-40]`.

- **It works.** All 57 programs get the expected answer. Ordinary calls of `map`, `fold`, `catch`, `Async.scope`, and `spawn` need no annotations.
- **Annotations are needed in three places:** when the code in `Result.catch` can fail in several ways, when a row has several versions of an effect and nothing decides between them, and for a closure that is stored in a variable and uses a field or method of its parameter.
- **How rows are inferred:** a row variable collects the effects of all callbacks that mention it, without those that the parameter names. Choosing between several `Fail` types waits until the end of the function. Rows as type arguments, as in `Scope[E]`, have to be connected, so that the effects of a task reach the function around its scope.
- **It found a hole:** `[MODE-40]` let the `tx` of a transaction and the `s` of `Async.scope` escape. The rule is corrected.
- **Not covered:** traits, `unique`, and whether people who do not know the language understand the messages.

## What Do Effects Cost in JavaScript?
Measured on 2026-12-16 with Node 26.1. These are small loops on one machine, so only the rough proportions matter.

| Operation | Time |
|---|---|
| `i32` addition in a loop, without and with overflow checks | 0.5 and 0.7 ns |
| `i32` multiplication, without and with overflow checks | 0.4 and 0.9 ns |
| `i64` addition with `BigInt`, without and with checks | 4.4 and 4.9 ns |
| Function call, without and with a stop signal | 3.2 and 5.2 ns |
| Call through a generator | 29 ns |
| Call through `async`/`await` | 48 ns |

**Conclusions:**
- Overflow checks (`[TYP-43]`) and stop signals (`[ARC-26]`) are cheap enough to have everywhere.
- Generators cost about nine times an ordinary call. Only functions that can really be paused may become generators, and `map` or `fold` with an ordinary callback must stay an ordinary function.
- `i64` is about nine times slower than `i32` on JS. The documentation should say so.
