# 0067 — Keys That a Quantum Computer Cannot Find

**Date:** 2026-12-22

**Status:** Accepted. The owner wants the keys of TLS first, and signatures later.

## Context
Whoever records an encrypted connection today can keep it until a quantum computer can find its keys, because X25519 and the other curves do not hold against one. Chrome, Firefox, and Cloudflare agree on keys with X25519MLKEM768 for this reason: X25519 together with ML-KEM-768 (FIPS 203), so that both have to be broken. RFC 10024 (August 2026) is its standard. `ring`, which has the cryptography of our TLS (`0029`), has no ML-KEM.

## Choice
- **A key exchange of our own for rustls, and `ring` stays** (`asterion-runtime-io/src/tls/mixed.rs`, about 200 lines). X25519 comes from `ring` and ML-KEM from mlkem-native. Our code puts the parts one after the other as RFC 10024 says, and has no cryptography of its own. Changing to `aws-lc-rs` would bring it as well, but `0029` measured 2.1 MB and 7 more packages for that, and chose `ring`.
- **Every connection has it, and there is no setting.** `tls::provider` is the one place with the cryptography of TLS, for the clients of HTTP, gRPC, Postgres, and Redis, for `Net.connect_tls`, and for servers.
- **The client sends the key of X25519 beside the mix**, as browsers do. A server that does not know the mix answers with X25519 at once. One that knows only P-256 or P-384 asks a second time, as before.
- **A client remembers for each name what the server chose**, until the program ends, and sends only that key the next time. This is what rustls does. A server that learns the mix meanwhile asks for it if it follows the standard, which costs one more exchange, and otherwise goes on with X25519 until the client starts again. rustls remembers it only after the server has shown its certificate, so nobody else can bring that about.
- **A server takes the first key exchange in the list of the client that it knows.** That is what rustls 0.23.47 does. Chrome, Node, and OpenSSL put the mix first. A client that puts X25519 before it gets X25519.
- **No second try without the mix.** The first message of a client is now 1476 bytes, where it was 254, so it often takes two packets. Some old servers and devices in between cannot read that (tldr.fail). Trying again without the mix would let everybody who disturbs a connection turn it off, and browsers do not do it either.
- **A program does not see which one was used.** Nothing in `std/net` or `std/http` says anything about the encryption of a connection, such as the version of TLS, so there is no place for it. `openssl s_client`, `openssl s_server -www`, and the developer tools of a browser show it.

## ML-KEM: the C code of mlkem-native 2.1.0, as a copy
mlkem-native is the ML-KEM of the Post-Quantum Cryptography Alliance of the Linux Foundation, made with people of AWS. It is the one in AWS-LC, which rustls uses by default, and in liboqs. A small crate, `asterion-runtime-mlkem`, has the 34 files that ML-KEM-768 needs, unchanged, and compiles them with the C compiler that `ring` and SQLite are compiled with. It may use `cc` and `zeroize`, which were there already, and `asterion-runtime-io` may use it.

| | mlkem-native 2.1.0, in C | `libcrux-ml-kem` 0.0.13 | `ml-kem` 0.3.8 |
|---|---|---|---|
| Who | See above | Cryspen | RustCrypto |
| What is proven | No wrong access to memory and no overflow (CBMC). Not that the result is right | The result of the parts without NEON (hax and F\*). Parts of it are disputed (ePrint 2026/192) | Nothing |
| Constant time | Written for it, and tested with Valgrind for many compilers and settings | Written for it, checked by types | Written for it. Three fixes from October to December 2026 |
| Audit by others | None that we found | None that we found | "Never been independently audited" |
| Known mistakes | None published | One of its parts gave wrong secrets on arm64 (RUSTSEC-2025-0133). The other packages of the project have more than twenty | None published |
| Checks the keys of FIPS 203 itself | Yes, always | Only with a call of its own | Yes |
| Overwrites its secrets | Yes | Since 0.0.13 | With a feature |
| New packages | 0 | 6 | 8 |
| Larger, in a small program | 61 KB | 455 KB | 98 KB |
| Time for a key, hiding, and finding | 63, 69, and 84 µs | 28, 31, and 30 µs | 18, 15, and 19 µs |
| Licence | Apache-2.0 OR ISC OR MIT | Apache-2.0 | Apache-2.0 OR MIT |

The times are from a shared desktop. A whole X25519 took 70 to 100 µs there.

- **Not the package for Rust.** The project has one, `mlkem-native` 0.1.0, with the same C. It was four days old and had been downloaded three times. Asterion protects people from such versions, so it does not take one itself. Our own binding is three calls.
- **Where the files are from:** `https://github.com/pq-code-package/mlkem-native`, commit `4d69d6b0358e678e3a694ea1bb8404a41770f68e` of 2026-11-26, which the tag `v2.1.0` names. **The project does not sign its tags or that commit.** liboqs, which other people maintain, names the same commit for 2.1.0. `SHA256SUMS` has a digest of each file, and `cargo xtask check` compares them, so that nobody changes a file unnoticed.
- **Plain C, not the assembly.** The assembly is faster, and its results and its constant time are proven. But on x86-64 it needs AVX2, so the program would have to ask the processor and choose. A handshake is fast enough without.
- **What the compiler may do.** A compiler can turn careful code into a branch on a secret. The authors put barriers against that into the code, and test it with Valgrind on x86-64 and arm64, with GCC from 4.8 on and Clang from 6 on, from `-O0` to `-Ofast`, also with `-O3`. So it is always compiled with `-O3`, in a test build too, and as C99, as they do. In what GCC 13 makes of it for x86-64 and Clang 23 for arm64 there is no division, whose time depends on the numbers. We did not run Valgrind on our own build.
- **It gives the right answers.** Built as we build it, it passes all 546 examples for ML-KEM-768 of NIST (ACVP) and of Project Wycheproof, on x86-64. Three of NIST are tests of the crate.
- **How we hear of mistakes.** `cargo deny` knows only packages of Rust, among them those that bring OpenSSL and `librdkafka`. So `just advisories` also asks GitHub what `pq-code-package/mlkem-native` has published at https://github.com/pq-code-package/mlkem-native/security/advisories. It runs every night, fails if there is anything, and GitHub then writes to those who watch the repository of Asterion. It also says when there is a newer version. Whoever sees that reads what changed; the README of the crate says how a new version comes in.

| Start program | Before | After | More |
|---|---|---|---|
| `asterion-start-plain` | 3,655,520 | 3,655,520 | 0 |
| `asterion-start` | 10,412,688 | 10,465,936 | 53,248 |
| `asterion-start-kafka` | 19,729,376 | 19,799,008 | 69,632 |

## Kafka
`librdkafka` has TLS from OpenSSL 4.0.4 (`0036`), which offers the same mix first by itself, and X25519 beside it. A program with Kafka and `openssl s_server` show it. Nothing was changed for this.

## Costs
- 11,000 lines of C from others are in the repository, and it is on us to take new versions. No package was added: `compiler/ratchet.toml` stays as it is.
- One more crate, with three `unsafe` calls. `xtask` may use `sha2`, which `asterion` uses already.
- A handshake between two of our programs on one machine takes 1.16 ms instead of 0.92 ms (P-256 certificate, the best of 15 runs of 500, on a desktop that did other work). The client uses 0.71 ms of the processor instead of 0.54 ms, and the server 0.42 ms instead of 0.34 ms.
- The first message of a client and the first answer of a server are about 1.2 kB and 1.1 kB larger.
- `ring` does not overwrite its private keys of X25519, as before. Those of ML-KEM, the random bytes, and the secrets are overwritten; copies on the stack may stay.
- One use of an internal part of `ring` (`0041`) is now also what the tests make known keys with.

## What we did not choose
- **A newer rustls.** 0.23.49 lets a server prefer the mix in any order of the client. But then it also prefers P-384 to X25519, and nothing turns that off, so every client without the mix that lists P-384, such as curl with OpenSSL 3.0, is asked a second time.
- **The mix in `std/crypto/agreement`, for now.** No program here needs it. It is also another function there: ML-KEM hides a secret for a key and does not make one of two keys, so it does not fit `shared_secret`. And the two secrets one after the other, as in TLS, are only safe because TLS mixes in everything that was sent. A program needs X-Wing instead, which does that itself with SHA-3. X-Wing is still a draft, and neither `ring` nor mlkem-native offers SHA-3.
- **Only ML-KEM, without X25519.** It is younger, and a mistake found in it would open everything.

## Signatures
A signature has to hold only while a connection is made, so nothing recorded today is lost. For `https`, browsers have to agree on certificates first: Chrome does not want ordinary certificates with ML-DSA (FIPS 204), and tries out another form, Merkle Tree Certificates. Between programs of one owner, with roots of their own, ML-DSA would work before that. rustls then needs an ML-DSA that signs and checks beside `ring`, which can come in at the same place, `tls::provider`; the authors of mlkem-native have one in C, `mldsa-native`. `std/crypto/signature` can have ML-DSA when a program needs signatures that hold for many years.

## Reconsider if
- `ring` gets ML-KEM, or rustls gives up `ring`: then this choice and the one in `0029` are made again.
- The package `mlkem-native` for Rust has been used by many for some time. Then it can take the place of the copy.
- Handshakes take too much of the processor. Then the assembly is worth its choice at the start.
- X-Wing becomes a standard and a program wants to hide something for years.
