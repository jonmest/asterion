# 0127 — What a Call of the Runtime Library Costs

**Date:** 2026-12-31

**Status:** decided. It is about the native target. What is built is listed at the end, and later steps are added there.

## Context
Compiled code called 339 functions of the runtime library when this was written. Adding a number to an array took 84 instructions, of which about 11 are the work. The rest is the call itself and questions whose answers the compiler has: whether elements are numbers, how large an object is, which type a number has.

The functions were counted one by one, by kind. How often our own programs call them played no part, because that says only how we write.

| | Functions | |
|---|---|---|
| The work is much less than the call | 40 | a step on a number, one element of an array, the first question about two texts, a value whose place in a map is known, making and freeing an object, counts, handlers, shared variables |
| Most of it is work | 73 | moving many elements, searching and making texts, maps, mathematics, converting |
| Nothing to gain here | 226 | what waits, takes a lock, runs code of the program, asks the system, or panics |

## Choice
1. **A call asks for nothing that the compiler knows.** This comes first everywhere: it gives most of the gain and needs the least. For `push`, it is 88 % of what can be gained (84 to 28 instructions).
2. **Where the work is still much less than the call, it is done in place, in MIR.** A few raw operations, such as reading a word of an object, are put in place of the call after the simplifier and before the reference counts. The call stays for the rare case, and for programs for a debugger, which do not go through the simplifier.
3. **An operation that a few machine instructions do is an operation of MIR,** and the runtime library has no function for it.
4. **Making and freeing objects stay calls.**
5. **One line for every function.** `compiler/runtime/border.txt` has each function under its kind, with the instructions of a call in its usual case. `just border` counts them again, and fails if a function has no line, or if a number is another one by more than a twentieth. A number that goes up needs a reason that a person accepts (`[GRD-15]`).

**Who may write into an array** stays one question. What is asked for will be data in `asterion-abi`, which both `Own` of the runtime library and the compiler read. The check of MIR will refuse a raw write that did not ask. This comes with the first raw write.

**How it is counted.** The processor stops after each instruction, and a signal handler counts. So a number is the same on every machine, however busy it is. The numbers are those of x86-64.

## What was tried and not taken
Counted are instructions for one step, with the loop around it.

| | Before | A call that asks less | In place, by the code generator | In place, in MIR |
|---|---|---|---|---|
| Add a number to an array | 84 | 28 | 20 | 24 |
| Compare with a text | 25 | 24 | 21 | 20 |
| Put a new record in the place of an old one | 338 | 246 | 243 | |
| A tree of small objects, in thousands | 56.2 | 46.9 | 47.5 | |

- **Making and freeing objects in place.** It saves 3 of 246 instructions, and none in the tree. For that, the code of `app_registry` gets 39 % larger, and a build takes 14 % longer, because nearly every function makes or frees something. It also needs the memory of the thread, which the code generator (Cranelift) cannot reach. So a register would be lost in the whole program, and would have to be set again after each call that can wait, because the task may go on in another thread.
- **In place by the code generator.** It is as fast as in MIR and compiles as quickly. But each case would be written by hand for Cranelift, and the check of MIR would see nothing of it.
- **In place before the simplifier.** The result is the same, and a build takes 6 % to 10 % longer. Other passes could no longer see that there was a `push`.
- **Written in Asterion, in a module that only the library sees.** This was thought through and not built. It ends in the same MIR, but the raw operations would have to go through the type checker too, JavaScript would need a second text, and each type would get a copy.
- **Asking once for a loop who has the array.** It saves 3 more of 20 instructions. It can come later, after the reference counts, which decide the answer.
- **A register that keeps the memory of the thread, a table without a note for profiles, and direct calls** each save one to four instructions.

## Built so far
- **Numbers and characters.** Counting bits, `round`, the bits of a floating-point number, and the number of a character are operations of MIR. `Char.from_code` asks its one question in place, and the simplifier then takes the `Option` away. `is_letter` answers for ASCII in place and calls for the rest. Seven functions are gone.

| Instructions for one round of a loop | Before | Now |
|---|---|---|
| `count_ones` | 54 | 9 |
| `leading_zeros` | 42 | 9 |
| `round`, with a conversion and a multiplication | 72 | 36 |
| `to_bits`, with a conversion | 26 | 9 |
| `Char.from_code(…) == Some('x')` | 285 | 22 |
| `is_letter`, over the characters of a text | 41 | 28 |

The hash of a number stays a call. The runtime library makes nearly all hashes itself, so compiled code seldom needs one.

- **The line for every function,** with numbers for 101 of them. The others have none, for the reason under their heading.
- **Pure functions ask for no room on the stack.** A function that only calculates and reads leaves nothing begun if the stack ends inside of it, so its entry no longer touches four pages below the stack (EXP-48). Text comparisons and searches, number checks, hashing, map places, and `ast_rested` each take four instructions less on x86-64, and the questions that remain share one base register on arm64: five instructions instead of eight. Every entry still notes its call for signal traces.

- **A change of one element of an array.** `asterion-mir-simplify::in_place` replaces the calls `ArrayWithOwned`, `ArrayWithOwnedWide`, `ArrayPushOwned`, and `ArrayPushOwnedWide` with the MIR statements `TrySet` and `TryPush` after the simplifier. They ask in place what `Own::at_once` asks, with the bits of `SHAPE` that both the runtime library and the compiler read from `asterion-abi`, and also the kind, the room or the position. They write one or two words in place, and for an element that is an object they keep a reference to the new one and let go of the old one. When any question is answered no, they change nothing and give zero, and the branch keeps the call of the runtime library. The statement takes the array over and gives back the changed flag and the array, so the reference counts give a borrowed array a reference of its own before it, and the call copies it. A program for a debugger does not go through the pass and keeps the calls. Its tests are in `asterion-mir-simplify`, `asterion-mir-counts`, `asterion-codegen-native`, and `tests/conformance/expressions/EXP_07_array_changes_fast_paths.ast`.
