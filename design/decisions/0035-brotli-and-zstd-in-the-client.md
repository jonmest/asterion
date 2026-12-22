# 0035 — Brotli and Zstd for Answers of the Client

**Date:** 2026-12-22

## Context
The client of the native target decodes `gzip` and `deflate` answers with `flate2` (`0029`). `fetch` of Node 26 also decodes `br` (brotli) and `zstd` answers, including when the header `content-encoding` names several encodings one after another, and when the body arrives in parts. `[PRG-16]` says the client does the same.

## Choice
- **The decoders are Rust libraries.** `brotli-decompressor` `=6.4.2` without default features, with `std` (licence BSD-3-Clause/MIT), and `ruzstd` `=0.9.1` without default features, with `std` (licence MIT). `brotli-decompressor` brings `alloc-stdlib` 0.3.0 and `alloc-no-stdlib` 3.0.0 (both BSD-3-Clause), which `compiler/deny.toml` allows. The feature `hash` of `ruzstd` is off, so it brings no `twox-hash`; the decoder does not check the optional zstd checksum with or without that feature. No C compiler is needed for either. They decode parts as they arrive: `asterion-runtime-compress` has a decoder for each encoding (decision 0050) and a chain that feeds each into the next, from the last encoding that the header names to the first.
- **Only the full start program has them.** The feature `compression` of `asterion-runtime-http` adds the two libraries, and `asterion-start` enables it with `tls`. `asterion-start-plain` does not enable it, so it does not grow. A program gets `asterion-start` whenever it can perform `Http.open` or `HttpParts.send` (`0029`), so a program that sends requests always has them.
- **Sizes.** `asterion-start` grows by 290,816 bytes (3,876,432 to 4,167,248 bytes), and `asterion-start-plain` stays at 2,049,376 bytes.
- **Packages.** The runtime library has 4 more third-party packages (71 to 75), which `compiler/ratchet.toml` records.
- **Failure.** A broken or cut-off `br` or `zstd` body fails with `NoAnswer`, as `gzip` and `deflate` do. The decoders have no limit on the decoded size: `http.send` has one for every whole answer (`[PRG-16]`).
- **Limits.** An answer has at most five encodings, as `fetch` of Node allows. A `zstd` body may need a window of at most 8 MB, as RFC 9659 says for the web; `ruzstd` alone takes 100 MB. A `br` body may need at most 16 MB, the largest window of RFC 7932; `brotli-decompressor` alone also takes the large windows of up to 1 GB, which browsers refuse. Decoders are made when the first bytes of a body come.
- **The header.** The client still sends `accept-encoding: gzip, deflate` by default, as `fetch` of Node 26 does, and decodes `br` and `zstd` when a server sends them even if the request did not ask for them; a program can set `accept-encoding` itself.

## What we did not choose
- **C libraries (`libbrotli`, `libzstd`).** They need a C compiler and static libraries for musl, and the runtime library has no such library for compression.
- **The decoders in both start programs.** `asterion-start-plain` would grow for a program that cannot send requests.
- **Checking the optional zstd checksum.** The feature `hash` of `ruzstd` brings another package, and the decoder does not check the checksum even with it.

## Reconsider if
- `brotli-decompressor` or `ruzstd` stops being maintained, or a C library becomes available in the runtime library.
- A program that cannot perform `Http.open` or `HttpParts.send` needs to decode these answers.
