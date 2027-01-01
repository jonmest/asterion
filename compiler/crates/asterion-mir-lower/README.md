# `asterion-mir-lower`

`asterion-mir-lower` lowers Core (`asterion-core`) to MIR (`asterion-mir`). It is the first step
from the checked program to the native target; the counts (`asterion-mir-counts`) and the check
(`asterion-mir-verify`) come after it.

## How it works

`lower(&CoreProgram)` returns a MIR `Program` or a `Problem`. It does not read files, print, or
decide memory layout; the layout and the list of runtime functions come from `asterion-abi`.

Lowering starts at `src/program.rs`: it lowers each Core function into MIR locals and statements,
makes static objects and values outside functions (`statics.rs`), and builds the entry points for
`main` and the tests. The rest of `src/` is one folder or file for each kind of code:

| Path | What is in it |
|---|---|
| `context.rs`, `types.rs`, `statics.rs` | The state of the whole program, the types of Core as MIR needs them, and static objects |
| `type_words/closing.rs` | Which types can hold something that is closed when nobody has it any more, such as a file (decision 0121) |
| `type_words/layout.rs` | How the values of a type lie in memory: a number with its width, an object, an array with its element layout, a one-word flat record, or a flat record or tuple of two scalar fields |
| `type_words/limits.rs` | How many type parameters the same code can see. It looks at every word about types in the finished code |
| `type_words/shapes.rs` | The layouts of type parameters that a copy of a generic function is made for |
| `code/` | Expressions, calls, closures, and arrays inside a function, and the places of arrays that change in place (`code/places.rs`); `code/function.rs` has `Lowering`, the state of one function, and `code/rounds.rs` lowers its parameters and makes a loop of a function that ends by calling itself (EXP-30) |
| `code/maps.rs` | Changes of arrays, maps, and texts that go through the runtime library, and what a map has at a place |
| `code/names.rs` | For a debugger: the names of functions and variables, the descriptions of their types, and a local for each variable |
| `control/` | `match`, and the loops that `for` makes (counting, walking arrays and lists, asking an iterator). Its dispatch files choose the arm of a match by the tag of a variant, a whole number, a character, or the length and bytes of a text, rather than by testing the arms one after another |
| `effects/` | Handlers, `handle` (`effects/handle/`), `try`, the stop signal that leaves code, and the text of types and rows as keys of handlers (`effects/keys/`, where two with the same name in different modules differ) |
| `effects/direct.rs`, `effects/own.rs`, `effects/marks.rs` | Which functions get handlers as arguments of their own, the handlers that a function has in locals, and what the check of MIR knows of them (decision 0117) |
| `evidence/` | The objects that say how a type implements a trait, which generic code gets as arguments |
| `built_in/` | The functions that every target has itself: text, characters, numbers, the effects of the system, and showing a value for the message of a failed test |
| `problem.rs` | `Problem` and `Feature` |

Hidden parameters of functions become ordinary MIR locals, in this order: a word with two bits for
each type parameter, which say whether it stands for objects, and whether these can hold something that is
closed when nobody has it any more, the text of each type parameter that
the keys of the function's handlers need, the evidence for its needs, the handlers of its effects,
and its own parameters. A closure, and every function as a value, gets itself, then handlers (zero
if it has no effects), then its parameters. A call does not pass a mark for a row variable that
stands for no effects.

A direct call of a function with type parameters whose layouts the caller knows lowers a copy of
the function for the shape of those layouts, one copy for each shape that a call uses. The shape
has the word count of flat records, the width of each number, and the element layout of arrays. In
the copy the classes of the parameters and of every value that depends on them are fixed, so no
local asks the word of bits which class it has. A function whose tail calls pass other type
parameters keeps its one copy with the word of bits, and a function as a value or a function of a
trait calls that one.

A record with one field whose value takes one word (a number, a text, an array, another object, or
another such record) is flat: its value is that one word, so it needs no object in locals, in
arrays, in other records, or as a map key. Its order description has the tag `ORDER_OF_FLAT` and
compares and hashes the word as the field itself. A library record named `Held` stays an object,
because the runtime library makes it as a native object of its own and accounts for its references.
A record that an intrinsic operation manages as an object in place, such as a cell, and a value that
a cell keeps, stay objects: the runtime library retains and releases what a cell holds as an
object. A record that implements a trait with effects
stays an object too, because the trait's evidence passes its self type with one class to all
implementations. A record of two scalar fields that implements any trait stays an object, because
the evidence closure of the trait takes one word for its self type.

An `Option` whose payload is one object that is never zero is that pointer or zero for `None`, in
locals, fields, arrays, arguments, and results. A nested `Option`, whose inner value can itself be
zero, and an `Option` of numbers stay objects. Their tests match and compare as the language says.
A record with no type parameters and exactly two scalar fields, or a tuple of two scalars (also
through opaque wrappers around numbers), is also flat: its value is two words, in locals, in
arguments and results of functions, in arrays of
elements that take two words each, and inline inside other records and variants. Its order
description has the tag `ORDER_OF_FLAT2`, whose first field is the start of the hash and whose
other two fields are the orders of the two scalar parts. A wide array has the `WIDE` bit in its
shape and every access uses the element width. The loops that fill a wide array and read it join as
those of a narrow array. A place that cannot hold a two-word value, such as an indirect call or a
trait function through evidence, turns that flat type off for the whole program and lowers it again
as an object (`Problem::DisabledFlat`). A tuple of a generic declaration whose type parameter takes
a scalar shape is also lowered as an object, because the generic code sees that parameter as a word
about types and not as two words. A debugger keeps the objects, because it reads each value as one
word.

A `for` over a range written with two ends counts directly with its number: without the upper
end the round tests the number before the body, and with the upper end the round tests whether
it was the last number before it adds one.

A function that compares two values is a closure. That of `compare` for numbers, characters, and texts
has a mark in its shape (`Order` of `asterion-abi`), so the runtime library compares them itself.
For a type whose order nobody wrote by hand, `evidence/orders.rs` makes a static object that describes the
order, and maps and sorts get that in place of the function (decision 0129).

## What callers rely on

- `lower` returns a valid MIR program or says why it cannot. It never silently lowers a feature to
  code that behaves differently.
- `Problem::NotYet(Feature)` is a feature that the native target does not support yet; the user
  sees `not yet on the native target: ...`. `Problem::Broken` is a contradiction in what the
  earlier steps made, which is a mistake in the compiler.
- `lower_for_debugger` gives the same program with `names`, with a local of its own for each
  variable (PRG-76). It needs the paths of the files, which Core does not have.
- The result passes `asterion_mir_verify::verify(..., Stage::Lowered)`.

## Heads-up when changing it

- **Do not add a feature by approximation.** If lowering cannot express it yet, add a `Feature` and
  return `Problem::NotYet`.
- A new runtime function is emitted as `Value::Runtime(RuntimeFunction::..., args)` from
  `built_in/`; the list is in `asterion-abi`.
- `Lowering` and `Context` are shared by all files on purpose: lowering is one crate, cut into
  folders by what the code does.

## Tests

`tests/it/loops.rs` shows the MIR that the loops of `for` lower to, on Core written as the compiler
writes it. Most of lowering is tested through the native conformance programs of `asterion-cli`,
which run on both targets and compare the results. From `compiler/`:

```text
cargo nextest run -p asterion-mir-lower --locked
```
