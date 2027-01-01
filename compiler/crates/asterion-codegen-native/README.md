# `asterion-codegen-native`

`asterion-codegen-native` turns verified MIR into machine code for Linux, on x86-64 or arm64, and
lays out the image of the program.

It uses Cranelift for instruction selection. The result is an image that `asterion-abi` defines
and that the prebuilt native runtime library loads. This crate does not run programs, find the
runtime library, or read files.

## The entry points

- `compile(&Program, Machine) -> Result<Vec<u8>, Problem>` compiles every MIR function, applies
  relocations, and lays out the header, code, runtime function table, globals, static objects,
  tests, and fixup list into one image.
- `executable(start: &[u8], image, machine) -> Vec<u8>` joins the bytes of the runtime start program,
  the image at a page boundary, and the trailer that says where the image is.

- `executable_for_debugger(&Program, start, machine) -> Result<Vec<u8>, Problem>` does both for a
  program that was lowered with names, without optimization, and adds what a debugger reads
  (PRG-76).

`asterion-cli` calls `compile`, reads the runtime binary, calls `executable`, and writes or runs
the result.

## How it works

- **Translate functions (`function/`, `values.rs`).** Each MIR local becomes a Cranelift
  variable, each statement and value becomes Cranelift IR, and each function returns a value and
  a stop signal as two words. A value that only panics goes on to the statements before its check,
  so that they let go of what they hold. Calls, closures, fields, arrays, globals, and runtime calls follow
  the layout in `asterion-abi`.
- **Numbers (`numbers/`, `conversions.rs`).** Arithmetic checks overflow and division by zero
  and panics through the runtime. A check is left out when local facts (`facts/`) from constants,
  conversions, array lengths, and comparisons show that it cannot fail. A comparison or branch
  that those facts prove is left out too, and two lengths of the same unchanged array are the
  same value. The facts at the start of a loop come from its entry and from the end of its body,
  so a bound that holds each round proves the next count and an index. A calculation that is
  made again with the same values shares its facts, and a comparison gives a bound that the
  loop can widen to. A call that changes an array in place forgets its length and the comparisons
  about it, also when the call is in a loop body. A division or remainder whose divisor the facts
  know, but which is not a constant in the code, uses a multiply and shift instead of a division
  instruction. Conversions, wrapping operations, bit operations, and floating-point operations
  follow the language's number rules, including `NaN` ordering.
- **Numbers with a point (`function/kinds.rs`, `function/locals.rs`, `function/floats.rs`).** `kinds.rs` finds the
  locals that are an `f32` or `f64` for certain. They stay in the registers for such numbers, and become words only
  for calls, `f32` also for objects. The value beside a stop signal can be of any type, so an `f32` never has it.
- **Reads that never change (`function/loads.rs`, `values.rs`).** An element or length of a static array, and the table of runtime functions never change while a function runs. Their loads are marked as such, so Cranelift can reuse them and move them before a loop. The address of the elements of another array is read as never written only in a function without a call, because a call can make a part that only its caller has begin later (`parts::less_of`). Field loads, cell fields, and arrays that can change in place keep plain loads, because a new object may be filled in the same function.
- **Objects and counts (`objects.rs`, `counts.rs`).** New records, variants, tuples, closures,
  and arrays allocate through the runtime and fill the object header. `Dup` and `Drop` change
  counts inline while one task owns an object (positive count) or for static objects (count
  zero), and call the runtime for shared objects and final release. Changes use the same rules
  as the count pass of `asterion-mir-counts`.
- **Array changes in place (`function/arrays.rs`).** `TrySet` and `TryPush` read the count and
  shape of the array, ask the same question as `Own::at_once` with the constants of `asterion-abi`,
  and write one narrow or two wide words in place when the array has room and the right kind. For
  an element that is an object, they keep a reference to the new one and let go of the old one as
  `ast_array_with_owned` and `ast_array_push_owned` do. They give 1 when they changed the array and
  0 otherwise, and then the MIR `If` calls the runtime function for the copy or the growth.
- **Cells (`cells.rs`).** A read, swap, or checked replace of a cell whose count is positive
  reads or writes field 0 plainly and keeps the counts of the value with the same inline code as
  `Dup` and `Drop`. A shared or static cell, code that is rarely run, and a program for a
  debugger call the runtime library instead, where the shared steps are atomic. Cells whose
  values are numbers use the runtime's word operations, which have no references to count and
  no value reserved as a sentinel.
- **Symbols and image (`symbols.rs`, `image/`).** Code refers to functions,
  static objects, the runtime function table, and globals by symbols. The image lays them out,
  resolves supported relocations, and records fixups for addresses that need the loaded image
  base. Static text and objects get their reference counts set so they are never freed.
- **For a debugger (`debug/`).** `watch.rs` notes while a function is translated where its
  variables are and which code belongs to which place and scope. `code.rs` joins that with what
  Cranelift says about the finished code. `lines.rs`, `info.rs`, `looks.rs`, `types.rs`, and
  `frames.rs` write the sections of DWARF, `describe.rs` puts them together, and `executable.rs`
  writes the ELF file. A program that is not for a debugger has no `Watch`, and its code is the same
  as without all this.
- **Errors (`problem.rs`).** `Problem` is for failures inside the compiler: Cranelift refusing
  code, a broken MIR invariant, an unsupported relocation, or a program too large. Unsupported
  language features are refused earlier, by `asterion-mir-lower`, with `Problem::NotYet`.

- **Further words (`Function::further`).** A function can give back more words after the value and the stop signal. It then
  has the convention `Tail` of Cranelift, whose calls have more registers for results (`Machine::result_registers`); all others have `SystemV`. Nothing
  but code from here calls such a function.

## Heads-up when changing it

- **Code for x86-64 uses what `X64_NEEDS` of `asterion-abi` says, and nothing else** (decision 0122). The runtime
  library looks for the same things before any compiled code runs. Never turn on another feature here alone.

- **The ABI comes from `asterion-abi`.** Object offsets, shape words, number codes, runtime
  function order, header fields, and fixup format must match it exactly. Do not duplicate
  constants here.
- **Code is placed so that speed does not depend on other code.** Every function starts at a
  multiple of 32 bytes, and a function with a loop starts with no-operation instructions that put
  the header of its innermost loop at a multiple of 32 bytes, because Cranelift aligns neither
  and the same loop runs at very different speeds at different places. Costs: about 16 bytes
  per function, plus at most 31 bytes for a function with a loop. On arm64 every instruction has
  4 bytes and no such instructions are added.
- **Relocation support is deliberately small.** `image/references.rs` resolves PC-relative x86-64
  calls and branches, `bl` and `adrp` with `add` of arm64, and absolute 8-byte addresses. A new instruction shape that produces another
  relocation must be handled or refused with a clear `Problem`.
- **Inline counts must match the runtime.** The fast path for a positive count is part of the
  memory contract; when a count is shared, negative, or reaches zero, the runtime owns the
  decision.
- **Counts of shared objects are only looked at here.** Compiled code reads a count with a plain
  load of 8 aligned bytes, which both machines do in one step, and uses only whether it is
  negative; the runtime changes a negative count with atomic instructions. A new access to a word
  that another thread changes at the same time needs an atomic instruction, which x86-64 does not
  show when it is missing (decision 0031).
- **All failures are `Problem`, not panics.** Cranelift errors and internal inconsistencies are
  reported as values so the caller can show a compiler bug instead of crashing.
- **Keep code generation deterministic.** Functions, static objects, tests, and fixups follow
  the order of the MIR program and stable symbol order.
- **Cranelift checks what it gets, in every build.** The code of a function is checked once before
  Cranelift changes it, because a mistake there is one of ours. A debug build of the compiler has it
  checked again after steps of Cranelift (decision 0113). Our tests use a debug build.
- **Functions are compiled on several processors.** The code of one depends only on the program and
  not on other machine code, and the image puts them in the order of the program. Whoever adds
  something that all functions share, such as a table that grows, would make the image depend on
  which one was ready first.

## Tests

This crate has no large test suite of its own. Its output is tested end to end by the native
tests in `asterion-cli` and by the runtime library's checks, including conformance programs,
differential tests against JavaScript, and deliberately broken counts. To exercise it:

```text
just runtime
cargo nextest run -p asterion-codegen-native --locked
```

For native programs:

```text
asterion run <folder>
ASTERION_DEBUG_MIR=1 asterion build <folder>
```
