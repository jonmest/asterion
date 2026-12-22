# 0050 — Smaller Bytes and Object Storage

**Date:** 2026-12-22

**Status:** Accepted.

## Context
Services keep files of their users in an object storage, pack what they send and keep, and give people zip files. The runtime library could only unpack answers of the client (`0035`), `std/aws` could sign for every service but S3 (`0037`), and nothing could write a zip file.

## Smaller bytes
- **A crate `asterion-runtime-compress`** has what makes bytes smaller and back. The decoders moved there from `asterion-runtime-http`, so that the client and `std/compress` (`[PRG-73]`) have the same ones, with the same limits for their windows. It may use `asterion-abi`, `asterion-runtime-objects`, `asterion-runtime-panics`, `asterion-runtime-values`, and the packages below.
- **One new package**, pinned with `=`:

  | Package | Why | Licence |
  |---|---|---|
  | `brotli` 9.1.6 | Packs brotli. It is by the authors of `brotli-decompressor`, which unpacks it already, and needs nothing else | BSD-3-Clause AND MIT |
  | `ruzstd` 0.9.1 | Was there for unpacking, and packs as well | MIT |
  | `flate2` 1.1.11 | Was there for unpacking, and packs gzip, zlib, and deflate | MIT OR Apache-2.0 |
  | `crc32fast` 1.5.6 | `flate2` brought it already. Zip files need its CRC-32 | MIT OR Apache-2.0 |

- **`ruzstd` packs with one level**, about level 1 of the C library, and wants all bytes of a frame at once. So zstd in parts is a frame for each MiB, which every decoder reads as one. The C library `zstd` has all levels, but C needs the headers of musl, which only the start program with Kafka has (`0036`).
- **Zip files are written in Asterion**, `std/compress/zip`, on these functions: a list of numbers around bytes that are packed with deflate. The crate `zip` would bring its own idea of files and more packages.
- **`Archive[E]` holds the function that reads**, so the same code reads a zip file in memory, on the disk, and in an object storage, where it asks only for the parts it needs.

`asterion-start` is 6,260,624 bytes. Packing brotli is 1,024,000 of them, because its encoder has another way of searching for each level. Packing the others and CRC-32 are 106,496. `asterion-start-plain` has none of it and is 2,766,320 bytes. The runtime library has 159 packages from outside in its lock file instead of 158 (`compiler/ratchet.toml`).

## Reconsider if
- The size of the full start program matters to somebody. Without packing brotli, it is a sixth smaller, and browsers read zstd as well.
- A program needs zstd to be smaller than level 1 makes it.
