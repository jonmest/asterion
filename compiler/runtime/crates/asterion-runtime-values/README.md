# `asterion-runtime-values`

What the objects of the runtime library of the native target hold (decision 0030): text, numbers,
arrays, lists, records, arrays of bytes, and objects of handlers. It uses `asterion-abi` and
`asterion-runtime-objects`, and nothing above them; it has no third-party crates.

## What is in it

- **`text.rs` and `text/`.** Text is the UTF-8 bytes of one object, with their number in the
  length word. The functions of `std` on text work on those bytes with the same results as the
  JavaScript target. A function that cannot make text because the size overflows or the system
  refuses the memory gives back `None`, or panics with `TOO_LONG` where it has no `Option`, so
  that the export can give the panic of the program or `None` of a checked function.
- **`numbers.rs` and `numbers/`.** Numbers as text, reading them, converting them, and the
  operations on floating-point numbers that are not one machine instruction.
- **`arrays.rs` and `lists.rs`.** New arrays from others, and changes in place where nothing else
  refers to an array; lists as the variants of `List` in the prelude.
- **`values.rs` and `bytes.rs`.** Records and variants with fields, arrays of objects, and arrays of
  `u8`, for the answers of system effects.
- **`handlers.rs`.** `handlers::find` is the one search of a handler by its key in an object of
  handlers and its parents; the exports and the tasks both use it.

## What callers rely on

- Arguments are borrowed, and an object that a function gives back is a new reference, as in the
  list of `asterion-abi`.
- The only panic on purpose is `TOO_LONG` when text cannot be made. The `unsafe` blocks turn the
  comparing closure of `arrays::sort_by` into a function, read and write the words of an array
  directly, and treat the bytes of a text as UTF-8 because every text is made from valid UTF-8.

## Tests

From `compiler/runtime`: `cargo test -p asterion-runtime-values --target x86_64-unknown-linux-musl`.
They include the tests of shared counts of `asterion-runtime-objects`, which need records.
