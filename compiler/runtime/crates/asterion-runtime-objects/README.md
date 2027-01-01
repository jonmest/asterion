# `asterion-runtime-objects`

The lowest layer of the runtime library of the native target (decision 0030): the memory of
objects. Every other crate of the runtime library uses it; it uses only `asterion-abi` and `libc`.

## What is in it

- **`memory.rs`** turns the addresses that compiled code hands over into pointers, and is the only
  place that does: reading and writing words, the count and other words as atomic numbers, the
  bytes of text, and the word with which an object keeps a value of Rust behind an `Arc`.
- **`objects/base.rs`** makes objects in the layout of `asterion-abi` (`layout.rs`: one header word
  with the count and the kind, variant, number of fields, and mask of the first four fields, then
  the fields; an object with more than 511 fields has a word with its full shape before the header;
  text and arrays keep their shape word, length, and, for arrays, the address of their first
  element), and holds their reference counts. A count above zero belongs to one task and changes
  with plain writes; a count of `-n` means `n` references of objects that tasks share, which change
  atomically; `STATIC` (0) is never freed. A count at its largest value stays there for ever. An
  operation on a cell whose count is above zero reads or writes its one field plainly; a shared or
  static cell empties the field with an atomic exchange while it works, so other tasks wait and
  never see half of it. A cell whose field is a number uses `objects/cells.rs`, which does not
  reserve a value as that sentinel and does not retain or release the number.
- **`objects/release.rs`** lets go of an object and frees what nobody else has, in the order of the
  check: the object first, then those that it holds from the last to the first. An object's fields
  or arrays of leaves are freed without a stack; other objects use a stack of 16 on the stack and
  the rest on the heap.
- **`objects/header.rs`** reads and writes the header word, the masks, and the word before a wide
  object, so that both compiled code and the runtime library agree on its layout. Reads of words
  that tasks change at the same time use atomic loads, also when they only look.
- **`objects/arrays.rs`** has the memory of arrays, and `Own`, without which nobody can write into one.
  `Own::of` is the one place that says whether an array may change (decision 0121), and `Own::at_once`
  asks the common case with the bits of `SHAPE` from `asterion-abi` that compiled code asks too.
- **`objects/parts.rs`** has the arrays that are a part of another one, which has the elements. `Behind::of` gives
  the free places behind an array that others have too to the first one who asks, `some_of` a part of an array for
  `slice` and `take`, and `less_of` lets a part that nobody else has begin later.
- **`objects/natives.rs`** makes the objects that only the runtime library knows from inside, such as an open file,
  from the list of them in `asterion-abi`.
- **`entries.rs`** makes the entry of each runtime function, through which the program calls it:
  it notes the call for the thread, so that a signal handler finds the calls of the program from
  anywhere in the runtime library (PRG-55, PRG-56). It also asks for room on the stack, so that no stack ends while a
  lock is taken (EXP-48), except for functions that only calculate and read (`RuntimeFunction::is_pure`).
- **`left.rs`** says which objects one leads to: those in its fields, and for handlers also those around
  them. It also shares objects and makes them static, and has the lists of those that are left to visit
  meanwhile.
- **`samples.rs`** keeps a few of the objects that live, with the calls that made them, for the
  profile of the memory (PRG-57). Only a program that can make one asks for it (`objects::sample`).
- **`reuse/`** is the memory of all objects, and with `Allocator`, which the start program installs as
  the global allocator, that of the Rust code. The `malloc` of musl has one lock for the process, so
  each thread keeps the blocks that it freed for the next ones that it needs (`blocks.rs`). `take` and
  `put` are the usual case of that, a few instructions without a question (decision 0128). Blocks of up
  to 32 KiB are cut from slabs, which each have blocks of one size (`slabs.rs`): the small ones in steps
  of 8 bytes from 16, and above that four steps for each doubling. Larger ones come from
  `malloc`, and the eight that were freed last wait for the next request of about their size
  (`large.rs`), because it takes ten times as long to fill new pages as to copy an array.
  What nobody used for some seconds goes back to the system (decision 0135): `idle.rs` looks for it,
  `pages.rs` knows which pages are gone, and `aside.rs` has the free blocks of threads that rest.
- **`dumps.rs`** leaves memory that is only reserved out of the file that the system writes after a
  crash, which would otherwise take minutes.
- **`pair.rs`** is the result of a function that can stop: a value and a stop signal, in two
  registers.
- **`upward.rs`** holds the functions that the start program hands down, because objects and
  fibers must panic and freeing a value of the tasks must tell the tasks, and both live in higher
  crates. If nothing was installed, as in a test of a lower crate that forgot to, a call writes
  the message and that the upward calls are missing to standard error, and ends the process with
  the exit code of a panic, 101.

## What callers rely on

- An address from compiled code is the address of a live object; nothing here checks that except
  `ASTERION_CHECK_OBJECTS=2`, which puts a mark before every object, poisons freed ones, and stops
  the program as soon as a count changes on a freed object. `ASTERION_CHECK_OBJECTS=1` only counts
  the objects that are alive (`objects::alive`), for the check at the end of a program.
- `objects::share` marks an object and everything it holds as shared; only the task that owns the
  object calls it, before another task can reach it.
- `upward::install` runs once, before any other code of the runtime library.

## Tests

From `compiler/runtime`: `cargo test -p asterion-runtime-objects --target x86_64-unknown-linux-musl`.
The tests of counts that need records are in `asterion-runtime-values`.
