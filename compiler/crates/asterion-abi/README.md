# `asterion-abi`

`asterion-abi` is the contract between the native target's compiled code and its runtime library.

Both sides depend on this crate, so they cannot disagree quietly about how a value is laid out in
memory, what a program image looks like, or which runtime functions compiled code may call. The
crate contains constants, small data types, and one macro; it does not compile or run programs.

## Parts of the contract

- **Values in memory (`layout.rs`).** Every value is one 8-byte word: a number, or the address of
  an object. An object begins with one header word: its reference count in the high 32 bits, and
  in the low 32 bits the kind (3 bits), variant (16 bits), number of fields (9 bits, up to
  `MAX_FIELDS` = 511), and a mask for its first four fields. Further mask words follow the fields.
  An object with more than 511 fields keeps its full shape in a word before the header, and its
  allocation asks for it with `WIDE_ALLOC`. Records, variants, tuples, closures, and objects of
  the runtime library keep their field values right after the header. Text is UTF-8 bytes after
  its shape word and length; arrays hold the address of their first element and their elements of
  numbers or objects. `Kind` and `Shape` say what an object is. The bits `ARRAY_LOCKED`,
  `ARRAY_WIDE`, and the others of `SHAPE` say how an array may change, and both the runtime
  library and the code generator read them from here. A word about types has two bits for
  each: whether its values are objects, and whether something in them is closed when nobody has it
  any more (`CLOSES`).
- **Runtime functions (`functions.rs`, and their type in `table.rs`).** `with_runtime_functions!` lists every function that
  compiled code may call, with its parameter count and return form (`Nothing`, `Word`, `Lent`,
  `Pair`, or `Panic`). A function borrows its arguments unless its description says it takes ownership;
  an object result is a new reference owned by the caller, but for `Lent`, which gives an object that the first
  argument is or keeps. `RuntimeFunction` is the indexed list
  used by the code generator and the runtime's function table. It also says what a function does with references, whether
  program code can run while it does, and whether it is pure, which decides whether its entry asks for room on the stack.
- **Program image (`image.rs`).** An executable is the runtime start program, then the program
  image at a page boundary, then a trailer. The image has a header page, code, and data, with
  offsets and tables for runtime functions, globals, static objects, tests, and fixups. The
  runtime maps the image, fills in the function table and image-relative addresses, marks code
  executable, and starts at the entry points in the header. In a program for a debugger, the
  system maps the image, and the header names the function that is called after a panic.
- **Places (`places.rs`).** The way from a variable to an array inside of it, in one word.
- **Objects of the runtime library (`natives.rs`).** Everything that only the runtime library knows from inside, such
  as an open file, with the types of the library whose values it is. The compiler has to know of these that something
  is closed when nobody has them any more.
- **Machines (`machine/kinds.rs`).** The kinds of machines that programs are built for, their names for
  `--target`, and the size of the pages that their images are laid out in.

## Heads-up when changing it

- **Both sides must change together.** Add a runtime function in `functions.rs` and in
  `compiler/runtime/src/exports/` with the same name and parameter count. The runtime's table
  macro uses this crate, so a mismatch stops the build.
- **Layout and table order are ABI.** Changing a word's meaning, object header fields, image
  header fields, or the order of runtime functions breaks existing executables and requires a
  decision record.
- **Keep layout logic out of here.** This crate defines the layout; the code generator writes
  it and the runtime reads it.
- **Words are little-endian 8-byte values.** Image headers and trailers are fixed byte layouts,
  not serialized Rust structs.

## Tests

The crate has unit tests for layout constants, shape encoding, image header and trailer round
trips, and the runtime function list. The runtime library build also checks that its exports
match the list.

From `compiler/`:

```text
cargo nextest run -p asterion-abi --locked
just runtime
```
