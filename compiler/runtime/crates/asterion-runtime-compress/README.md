# `asterion-runtime-compress`

Making bytes smaller and back, for `std/encoding/compress` (PRG-73, decision 0050) and for the answers of the
client of HTTP (PRG-16, decision 0035). It uses `asterion-abi`, `asterion-runtime-objects`,
`asterion-runtime-values`, `asterion-runtime-panics`, `flate2`, `brotli`, `brotli-decompressor`,
`ruzstd`, and `crc32fast`.

## What is in it

- **`input.rs`.** The bytes that wait for a decoder, which says `WouldBlock` when more must come.
- **`decoding.rs` and `decoding/`.** A decoder for each form, and a chain of them for an answer with
  several encodings. Bytes come in parts of any size, and the decoder of zstd never decodes more than
  one block ahead. Windows are at most 8 MiB for zstd and 16 MiB for brotli.
- **`encoding.rs`.** An encoder for each form. `ruzstd` wants the bytes of a frame at once, so zstd in
  parts is a frame for each MiB.
- **`worker.rs`.** An encoder or a decoder as a value of the program, and what `std/encoding/compress` calls. It
  changes, so the module never hands it out.

## Heads-up when changing it

- **Without the feature `full`** there are only the decoders of gzip and deflate. The start program
  `asterion-start-plain` is built that way.
- **The names of the forms** in `worker.rs` are those that `name` of `stdlib/src/encoding/compress.ast` gives.
- **What an encoder writes may change with its version.** Tests compare what comes back, not the
  smaller bytes.

## Tests

`cargo test -p asterion-runtime-compress --target x86_64-unknown-linux-musl` in `compiler/runtime`, and
the programs `tests/conformance/native/PRG_73_*.ast`.
