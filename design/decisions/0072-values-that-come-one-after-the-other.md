# 0072 — Values That Come One After the Other Are One Type

**Date:** 2026-12-23

**Status:** That `for` goes through a stream with a `?` is decided by the owner. The rest is proposed.

**Changed by [0119](0119-a-stream-is-a-value.md):** a stream keeps no state and has no cell. It is a value, `next` gives the stream after the value beside it, each loop begins at the start, and a stream can stand outside of functions. One type, the meaning of `for`, and how it closes are still as here.

## Context
The library had seven ways to give many values one after the other: a `Stream` in `std/files`, others in `std/remote`, `std/http`, and `std/grpc`, channels, functions that call a block for each value, and parsers that are fed by hand. Nothing written for one worked with another. `for` knew two of them, by name, and closed neither: after a `break`, a file stayed open until nobody used it any more, and a task that sent into a channel waited forever.

## Choice
**One type, `Stream[T, E]` of `std/core/stream`** (`[PRG-120]`). `E` is a row with the effects of reading a value, also its failures. `Writer[E]` is the same for bytes that go out.

**One meaning of `for`** (`[EXP-60]`). `for value in stream? { ... }` passes on what goes wrong at any value. A function that gives a stream does not fail itself: a file is opened with the first value. So the `?` always stands at the loop, and what `[EXP-19]` said since decision 0071 is gone: there, the `?` was that of the call, and a failure of a later value went on without a mark. A missing `?` and one too many are errors that say what to write.

**The type of a value stands in the loop** (`[EXP-19]`): `for sale: Sale in Database.query_stream(query)? { ... }`. A row, a line of JSON, and a message are read as what the program asks for, so something has to name it. Before, that was a `let` with the type of the whole stream, `Stream[Sale, (Database, Fail[DatabaseError])]`, whose effects the compiler knows anyway, or a second `let` in the loop. `let` can name a type after its pattern, and people try the same in a `for`. It works for everything that a loop goes through, and not only for streams. An annotation of an argument, as in `query_stream[Sale](query)`, stays out of the language (`[GRM-14]`).

**The loop closes the stream, however it ends** (`[EXP-61]`). This is the reason why `for` knows the type: a function cannot do it for code with `break` and `return` in it.

**A failure of closing goes on, unless something went wrong already.** After the last value, `break`, and `return`, closing is a step of the program like others, and the `?` at the loop is its mark. After a failure, a cancelled task, or a panic, only one thing can go on, and the first one says what went wrong. We looked at three other ways:
- *It is always left out*, as Rust does. Then a program does not learn that its cursor or process ended badly.
- *It cannot be written*, because `close` gets the bound `NoFail`. A row cannot say "the same effects without the failures", so `Stream` would need a third parameter in every signature.
- *It takes the place of the first failure*, as in Python. Then the cause is lost.

**A stream keeps its state itself.** A closure that is kept cannot use a `mut` variable (`[MODE-20]`), so a stream made of two functions, as our design had it, could only read what is kept outside of the program. `Stream.new(open, next, close)` is for that. `Stream.unfold(start, next, close)` passes on what `next` remembers, and `csv`, `tar`, and others can be written with it. The state is in a cell that only this module can use. Each `next` takes it out and puts it back, so two tasks that ask one stream at the same time get a panic and not each a part of the values by chance.

**`Iter` stays.** `next` of `Iter` has no effects and gets its state as an argument. So a loop through an array can be repeated, is checked without a `?`, and becomes a loop over positions in machine code. None of this is possible for a file. A stream of an array is `Stream.from_items(items)`, whose `next` is that of `Iter`.

**A channel is gone through as `channel.stream()`** (`[EFF-23]`), so a `break` closes it, and the tasks that send get `Closed`.

**An operation of an API gives a `Feed[T]`** (`[PRG-24]`). It was a `Stream` of `std/remote`. The two sides read it with different effects, which a `Stream` has in its type: the service waits for a channel, and the caller asks `Http` and can fail. `Feed.new(stream)` makes one, and `feed.values()` gives the stream of the caller.

**`Files.lines(path)` keeps its `Files`** although the function only makes a stream, because the effect is in the type of the result (`[EXP-62]`).

## Costs
- **Time**, measured with 10 million numbers on a desktop: see the table. A value costs two calls of a closure, a look into the cell, and one to four small objects. That is much for adding numbers, and little beside reading a line, which takes 140 ns by hand and 205 ns as a stream.

  | A loop through 10 million numbers | Machine code | JavaScript |
  |---|---|---|
  | `0..n` | 0.01 s | 0.7 s |
  | `Stream.new`, with the same value each time | 0.6 s | 1.2 s |
  | `Stream.unfold` | 1.2 s | 1.8 s |
  | `Stream.from_items(0..n)` | 2.0 s | 2.7 s |
  | Each `map` or `filter` more | about 0.4 s | about 0.1 s |

- **A second failure needs another type.** `lines.map(fn(line) i32.parse(line)?)` is an error if the stream fails with a `FileError` only, because a row has one variable (`[EFF-08]`). The closure gives the `Result`, or the loop does the work.
- **For the same reason, `out.write_all(stream)` does not exist**: the effects of the writer and of the stream are two rows. The loop is one line and has a `?` for each side.
- **A stream without effects changes, although its type does not say so.** `Stream[i32, ()]` can be read in a pure function. One outside of all functions would be a value that changes for the whole program, so `[PRG-04]` forbids it. An effect for it would stand in the type of every function that uses `Stream.from_items`, and could not be handled in a loop. `[EFF-06]` names the exception, so the compiler never shares or leaves out such a call.
- **`Core` has two more kinds of `defer`.** One is for closing after a failure, and a second failure in it is left out. The other is for closing after the last value, `break`, and `return`, and a failure in it goes on. Both are deferred code, because a task is not cancelled in it: without that, a time limit that ends while a connection is closed would leave it half closed.
- A program that read a channel in two loops one after the other now uses `receive` for the first one.

## Not done
`std/http`, `std/grpc`, CSV, and the others keep their own types until their modules are written anew. `std/core/stream` is the first module below a folder, and has its place already.

## Reconsider if
- Reading is so fast that the time above matters. Then a stream should give an array of values at a time inside, and the loop go through it.
- People often need `map` with a second failure. Then rows need a way to be joined.
