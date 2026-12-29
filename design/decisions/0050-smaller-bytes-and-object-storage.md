# 0050 — Smaller Bytes and Object Storage

**Date:** 2026-12-22

**Status:** Accepted. Decision 0092 replaces the part about object storage.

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

`asterion-start` is 6,268,816 bytes. Packing brotli is 1,024,000 of them, because its encoder has another way of searching for each level. Packing the others and CRC-32 are 106,496. `asterion-start-kafka` is 15,536,688 bytes. `asterion-start-plain` has none of it and is 2,770,416 bytes. The runtime library has 159 packages from outside in its lock file instead of 158 (`compiler/ratchet.toml`).

## Object storage
- **An effect that says nothing about a company**. `Objects` has the operations that a server, a folder, and the memory can all do. A program chooses in `main`, and its tests need no server. The name S3 is only in the text about the protocol.
- **The client is written in Asterion**, on `std/http` and `sign` of `std/aws`, as that of DynamoDB (`0037`). The Rust packages for this (`aws-sdk-s3`, `object_store`) bring a client of HTTP and dozens of packages, and hide what is sent. No package is new, and the start programs grew by 8,192 bytes at most.
- **No operation holds a stream open.** `read` gives some bytes from a position on, for one version, and a part of an upload is a request of its own. So a request that breaks is sent again alone, and every handler is simple. The price is a request for each 4 MiB that are read and each 5 MiB that are written.
- **Each write sends the SHA-256 of its body in the signature**, which every server checks. The newer headers for checksums are refused or ignored by some servers, so the digest of a whole object is kept as metadata, where every server gives it back.
- **A mark for each write.** Between a lost answer and the next try, `If-None-Match` cannot tell the own object from one of somebody else. A random mark in the metadata can.
- **The client asks before it writes with a condition.** Garage 2.1 ignores conditions and answers 200, which our tests found. One more request keeps the usual case right.
- **Keys are stricter than those of S3**, because `a//b`, `/a`, and `a/../b` mean different things to servers, proxies, and folders.
- **The bucket is in the path unless the program says otherwise.** Every server that we know takes that, while names such as `photos.storage.example.com` need certificates and entries in DNS.
- **Links of a folder are answered by the program**, with `std/objects/links`, so that a page works the same during development.
- **`accept-encoding: identity` turns off unpacking in the client of HTTP** (`[PRG-16]`). Otherwise a part of an object that is kept packed could not be read, and no digest would fit.
- **What we left out:** deleting many objects with one request, which needs MD5 on some servers; versions of a bucket, rules, and permissions, which are set up once with the tools of the server; and sending several parts at once.

The tests ran against MinIO (the image of Chainguard, because that of MinIO itself could not be loaded) and Garage 2.1. AWS, Cloudflare R2, Ceph, Hetzner, and Backblaze were not tried.

## Reconsider if
- One upload has to be faster than one connection. `put_parts` could then send several parts at once, with the effect `Async`.
- The size of the full start program matters to somebody. Without packing brotli, it is a sixth smaller, and browsers read zstd as well.
- A program needs zstd to be smaller than level 1 makes it.
