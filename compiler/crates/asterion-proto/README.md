# `asterion-proto`

`asterion-proto` makes Asterion code from `.proto` files (`[PRG-74]`, `[PRG-75]`): a record for each
message, a sum type for each `enum`, an effect for each service, and what `std/encoding/proto` and `std/net/grpc`
need to send them. `asterion proto` calls it for a package, and `cargo xtask codegen` for the modules
of the standard library that have messages.

The crate never reads the disk. A function that the caller gives has the text of each file.

## How it works

1. **`read/`** turns the text of a file into tokens, with the comment before each (`tokens.rs`), and
   those into the tree in `tree.rs` (`parser.rs`, `messages.rs`, `options.rs`). Options that only
   other tools know are read and left out.
2. **`files.rs`** reads a file with all that it imports, looks up the whole name of every type, and
   says of each field whether it can be missing (`form`), which depends on the version of the file.
3. **`names.rs`** gives everything a name in the form of the language, and none twice.
4. **`write/`** writes the code. The caller formats it.
5. **`describe.rs`** writes the description of a file that tools share, a `FileDescriptorProto`,
   which the code has as base64. JSON and the reflection of gRPC read it while a program runs.

`library.rs` has the `.proto` files whose messages are in the standard library. Their texts are in
`protos/`: the numbers and types are those of Google and of gRPC, and the comments are ours.

## What callers rely on

- `make` gives the same code for the same files, whatever order they are named in.
- A mistake in a file is a `Problem` with its path and line, never a panic.
- A type of a file that the standard library has is that type, also if a package has a copy of the file.

## Tests

`cargo nextest run -p asterion-proto`. `tests/it/made.rs` says what code a file becomes, and
`mistakes.rs` what is said about a wrong one. The descriptions were compared with those of `protoc`,
and 1600 random messages with what the library for Python writes and reads (decision 0054).
