# 0119 — A Stream Is a Value

**Date:** 2026-12-31

**Status:** Decided. The owner decided that a function without `does` gives the same for the same values. The form of the type is decided here. Rules: `[EFF-06]`, `[EXP-60]`, `[EXP-61]`, `[PRG-04]`, `[PRG-120]` to `[PRG-122]`. It changes 0072, where a stream kept its state itself.

## Context
A stream kept what it remembers in a cell. So `numbers.next()` of a `Stream[i32, ()]` gave another value each time, although its type names no effect, and `[EFF-06]` had to name it as an exception. The compiler could never join two equal calls, and no reader of a type could rely on it.

It also looked like the reason why reading CSV in parts took 7.8 µs for a row where `csv.parse` takes 1.4. It was not. The reader counted the lines from the start of its window again for each row, and that is repaired on its own.

## Choice
**A stream is a value that says how to go on.** Inside, it is one function that is asked for the next step or to close. A step is one of these:

| Step | What it means |
|---|---|
| `Item(value, rest)` | A value, and the stream after it |
| `Same(value)` | A value, and the same stream goes on: its place is outside of the program, as with a file or a channel. Nothing is made for the way on |
| `Later(opened, rest)` | No value yet. `opened` was opened, and `rest` goes on with it |
| `After(over, rest)` | No value yet. `over` is over and has to be closed, and `rest` goes on, as in `concat` |
| `Over` | The end |

A `for` holds the stream that a step names, and closes that one, once. There is no cell.

**One type, and `next` as that of `Iter`.** `stream.next()` gives `Some((value, rest))`. We looked at a second type for a stream that is open. It would have needed a name, a function to get from one to the other, and an answer for each function which of the two it takes.

**Each loop begins at the start.** This follows from "the same value, the same result". A second loop through `files.lines(path)` opens the file again, where it found nothing before. What cannot begin again gives what is left of it, as a channel does, or says that it comes only once: the body of an answer and of a request, a `Feed` of another service, and the messages of a call of gRPC. `[PRG-120]` has the table.

**A stream may stand outside of functions.** `[PRG-04]` forbade it, because reading would have changed it for the whole program.

**Who reads by hand closes.** `next` does not close at the end any more. With a function that sometimes closes, code that puts streams together could not know what is still open. What `next` opened and the caller never saw, it closes itself.

**`Later` names what was opened, and `After` what is over.** The first form only said "go on with this stream". A test that tries every step of every function with a failure and with a cancelled task found that `zip` closed its first stream twice then.

## What we gave up
- **A step that is stopped in its middle loses what it had read from outside.** `lines`, `chunks`, `zip`, `skip`, and the readers of JSON, CSV, events, and sealed bytes kept it for the next `next`. A value cannot do that: the caller has only the old stream. A second function that returns after each part would have kept the promise. We counted who needs it: `async.timeout` stands nowhere around the `next` of a stream in the library, the packages, and the examples. Only tests did it. So it is not there, and `[PRG-122]` says what is lost.
- **The same mistake again, and not the end.** Who asks the same stream again after a mistake in JSON or CSV gets the same mistake.
- **Two tasks with one stream are no panic.** Each one begins at the start. Of a channel, each value goes to one of them, as with `receive`.
- **`close` of `unfold` can get a state from some values before**, if something fails in the middle of `filter`, `chunks`, or another function that reads several values. So `next` opens nothing; `new` is for that. The library has two ways of its own for streams that open something in the middle, as after a lost connection (`std/core/stream/moves`). A package has them not yet.
- **A watch of files ends with its last reference**, and no longer with `close`.
- **By hand, a stream can be closed twice** in one case: if closing the first part of `concat` fails. A loop never does it.

## Costs
How many objects each value makes, counted in a native program with 200,000 of them, and how long it takes. The times are the least of nine runs in turns on a machine that did much else, so they are about twice as long as on a quiet one, and a difference below a tenth says little.

| | Objects before | now | Time before | now |
|---|---|---|---|---|
| `Stream.unfold` | 4 | 4 | 212 ns | 231 ns |
| `.map` | 5 | 6 | 289 ns | 346 ns |
| `.filter` that leaves out half | 5.5 | 5 | 355 ns | 321 ns |
| `.chunks(100)` | 4.1 | 4.1 | 224 ns | 242 ns |
| `.zip` | 11 | 11 | 583 ns | 610 ns |
| `.enumerate` | 9 | 7 | 506 ns | 405 ns |
| `.take` | 8 | 6 | 439 ns | 362 ns |
| `.flat_map` with two for each | 16 | 9 | 908 ns | 563 ns |
| `Stream.from_items(..).fold` | 5 | 5 | 377 ns | 370 ns |
| `files.lines` | 3 | 4 | 408 ns | 410 ns |
| `files.parts(..).lines()` | 11 | 8 | 1054 ns | 821 ns |
| `channel.stream().map` | 6 | 3 | 619 ns | 470 ns |
| rows of `query_stream` in SQLite | 9 | 8 | 904 ns | 845 ns |
| `csv.parse_stream`, which counts its lines on in both | 36 | 31.5 | 2436 ns | 1877 ns |
| `csv.decode_stream` | 90 | 85.6 | 5697 ns | 5564 ns |
| `json.decode_stream` | 86 | 82 | 6004 ns | 5716 ns |

What a step gives is one object more than the `Option` that it was, and the stream after a value is a new one. In return there is no cell, and nothing in it that is put back at each value. Small values without objects of their own would take both away.

The compiler knows the names of four steps now, beside `read` and `end`, because the loop takes them apart (`asterion-spec/src/library.rs`).

## Where the promise does not hold yet
Six files have no cell any more: `core/stream/state`, which is gone, `core/stream/stream`, `database/redis/topics`, `database/redis/streams/entry`, `encoding/inner/parts`, and `net/http/inner/event_reading`. What is left near streams:

- **`system/zip/inner/state` (for tar) and `net/http/inner/multipart`:** The list of files and the content of each one go on in the same bytes, so they share a place. Each loop makes its own.
- **`std/encoding/compress`:** `compress_add` and `compress_take` change a worker of the runtime library and say `does ()`. It is no cell, but the same untruth. In a loop nobody sees it, because each loop makes its own worker. Who reads `unpack_stream` by hand and asks the same stream twice gets something else the second time.
- **The other files of record 0118** that use `std/core/cell` for what tasks share, for handlers, and for objects and connections that are read.
