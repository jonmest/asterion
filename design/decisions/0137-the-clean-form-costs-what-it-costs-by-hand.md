# 0137 — The Clean Form Costs What It Costs by Hand

**Date:** 2026-12-31

**Status:** decided. It checks `[TYP-84]` for more than functions with bounds, on the native target.

## Context
People should write clean code and not pay for it: a chain of functions, an effect, a record that changes, an opaque type. `[TYP-84]` says so for functions that get other functions. Nothing checked it. Benchmarks compare with other languages, and their times differ from run to run, so a clean form that gets slower is seen late or never.

## Choice
**Each abstraction stands beside the same thing written by hand, and both are counted.** `tests/abstractions/` has a file for each subject. `map_clean` is what people like to write, and `map_by_hand` is what a good programmer writes to be fast, in Asterion and without a trick. A test runs both, compares what they give, and counts the instructions and the objects for one more element.

- **The clean form may take a twentieth more,** and no object more. If it takes no more instructions but makes more objects, its line says why, and there may never be more of them than that.
- **What costs more today is a debt.** Its line in `costs.txt` has the numbers and says why. It may only get smaller. So the test is green from the first day and tells the truth.
- **What gets cheaper passes everywhere,** so that nobody turns the tests red for others with something good. `just test` shows it, and `just check`, which runs before a release, asks for new numbers: `just costs-write`.
- **A new abstraction of the language or the library gets a pair.**
- **The same holds in a program with a server.** There a panic ends only a request, so every call can be stopped, and more has to be kept for it. Compiled code differs in all functions, so each line has the numbers of both kinds of program, with the same rule for both.

**Instructions, because they are the same each time.** The processor stops after each one, and a small tool counts (`asterion-steps`). So a number does not depend on how fast or how busy a machine is. It works where a system refuses `perf`. A program says with a mark where a count begins and ends, and runs at full speed elsewhere.

What would make the numbers of two machines differ:

| | |
|---|---|
| Another processor | Compiled code and the runtime library take the same way on each x86-64 processor of the level that native programs need (decision 0122). On arm64 the test does not run |
| Threads | The tasks run in `async.simulated`: one thread, in a fixed order |
| A runtime library that was built fast, for tests | It takes other numbers of instructions. Then a debt is compared by its objects only, and the relation of both forms as always |
| What is done once, such as the start | Two sizes are counted, and only the difference is divided |

## What it does not say
Instructions are not time. A jump that the processor cannot guess, or memory that is far away, costs more than its instruction. The benchmarks measure time (decision 0107).

## What we looked at
- **Times, as in the benchmarks.** They need minutes and a quiet machine.
- **A counter in the start program.** Everybody would get code that only this test uses. So the tool is a crate of its own, which is built with the runtime library and is not a part of a release.
- **A comparison with the numbers of the last version only.** It shows what got worse, and not what was never good.
