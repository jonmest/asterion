# `asterion-runtime-values`

What the objects of the runtime library of the native target hold (decision 0030): text, numbers,
arrays, lists, records, arrays of bytes, and objects of handlers. It uses `asterion-abi` and
`asterion-runtime-objects`, and nothing above them. Its optional feature `regex` adds the crate
`regex`, which matches the patterns of `std/text/regex` (decision 0043).

## What is in it

- **`text.rs` and `text/`.** Text is the UTF-8 bytes of one object, with their number in the
  length word. The functions of `std` on text work on those bytes with the same results as the
  JavaScript target. A function that cannot make text because the size overflows or the system
  refuses the memory gives back `None`, or panics with `TOO_LONG` where it has no `Option`, so
  that the export can give the panic of the program or `None` of a checked function.
- **`numbers.rs` and `numbers/`.** Numbers as text, reading them, converting them, and the
  operations on floating-point numbers that are not one machine instruction.
- **`places.rs`.** Takes an array out of the record, array, or cell that holds it, right before it
  changes in place (decision 0022).
- **`arrays.rs`, `arrays/`, and `lists.rs`.** New arrays from others, sorting, and changes in place
  where nothing else refers to an array; lists as the variants of `List` of `std/core/list`.
- **`maps.rs` and `maps/`.** Finding, putting in, and taking out in the tree of `SortedMap` and
  `SortedSet`, whose nodes `std/core/sorted_map` declares (decision 0079). Only `find` runs code of the
  program. What changes the tree follows a place that `find` gave, and cannot fail. The functions that
  compiled code calls look at the record of the map and choose between this tree and the next one.
- **`hashed.rs`, `hashed/`, and `hashes.rs`.** The same for `Map` and `Set`, whose tree finds a key by its
  hash and sorts the entries when somebody goes through them (decision 0115). Keys without a hash are in
  a tree of `maps/` inside of it.
- **`orders.rs` and `orders/`.** How two values are compared and hashed: directly for numbers and texts,
  whose closures have a mark, by the description of the program for types that have parts and an order
  that nobody wrote by hand (`described.rs`, decision 0129), and by a call for all others.
- **`values.rs` and `bytes.rs`.** Records and variants with fields, arrays of objects, and arrays of
  `u8`, for the answers of system effects. A read fills the memory of a new array and widens it in
  place, so no temporary vector holds the bytes.
- **`handlers.rs`.** `handlers::find` is the one search of a handler by its key in an object of
  handlers and its parents; the exports and the tasks both use it.
- **`regex.rs`.** With the feature `regex`, the functions of `std/text/regex`: check a pattern,
  whether it matches, its matches with their groups, and the names of the groups. Offsets
  count characters, not bytes. Without the feature the file is not compiled.

## What callers rely on

- Arguments are borrowed, and an object that a function gives back is a new reference, as in the
  list of `asterion-abi`.
- The only panic on purpose is `TOO_LONG` when text cannot be made. The `unsafe` blocks turn the
  comparing closure of `orders` into a function, read and write the words of an array
  directly, and treat the bytes of a text as UTF-8 because every text is made from valid UTF-8.

## Tests

From `compiler/runtime`: `cargo test -p asterion-runtime-values --target x86_64-unknown-linux-musl`.
They include the tests of shared counts of `asterion-runtime-objects`, which need records.
