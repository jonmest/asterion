# 0041 — Cryptography

**Date:** 2026-12-22

**Status:** Accepted. Decision 0084 has one level in place of two, took out agreeing on a secret and hiding bytes with a chosen algorithm, and has other names.

## Context
A service seals cookies, checks the signatures of others, makes tokens, and keeps passwords. The library had SHA-256, HMAC, and PBKDF2, so programs would have written the rest themselves, as `examples/projects_board` did with SHA-256.

## Choice
- **Two levels.** `std/crypto` has nothing to choose, and is what the documentation shows first. The modules below it have every choice, because other systems dictate formats (`[PRG-36]` to `[PRG-41]`). `std/crypto` repeats four functions of `std/crypto/digest`, so that a simple program needs one import.
- **No cryptography of our own.** The functions are those of `ring`, which TLS has already, and Argon2id is that of the crate `argon2`. The library itself writes only formats: DER, PEM, JSON Web Tokens, and stored passwords.
- **Only the native target has it**, except bytes as text and `is_same`. JavaScript is for pages, and `crypto.subtle` of a browser gives every result later, so a pure function such as `sha256` would need `Async` in every program. No page of ours needs it. The JavaScript for digests and passwords, which used `node:crypto`, is gone. So `std/aws` and `std/dynamo`, which sign their requests, are native only as well.
- **Argon2id is the default for passwords**, with the smallest numbers that OWASP recommends. It needs much memory for each try, which PBKDF2 does not. This replaces the choice of decision 0032: `argon2` now needs only three packages, because Postgres brought the others.
- **Keys are types of their own**, `std/crypto/keys`, for signatures, agreement, and tokens, so that one reader of PEM is enough.
- **An array has a mark for a secret**, the tag of its shape, which arrays did not use. The runtime library overwrites its memory when it is freed. Text and arrays that a program makes of a key do not have the mark.

## Packages
All in the runtime library, pinned with `=`:

| Package | Why | Licence |
|---|---|---|
| `argon2` 0.6.0 | Argon2id, without its default features, with `zeroize` | MIT OR Apache-2.0 |
| `blake2` 0.11.0, `base64ct` 1.8.3 | `argon2` needs them | MIT OR Apache-2.0 |
| `zeroize` 1.9.2 | Overwrites copies of secrets. rustls had it already, so it is not new | Apache-2.0 OR MIT |
| `ring` 0.17.14 | Now with its feature `alloc`, for RSA. rustls turned that on already | Apache-2.0 AND ISC |

| Start program | Before | After | More |
|---|---|---|---|
| `asterion-start-plain` | 2,147,824 | 2,758,128 | 610,304 |
| `asterion-start` | 4,261,584 | 4,323,024 | 61,440 |
| `asterion-start-postgres` | 5,060,496 | 5,130,128 | 69,632 |

Every program has these bytes, also one without cryptography. The plain one grows most, because it had nothing of `ring` but digests, PBKDF2, and random bytes.

## Costs
- **One use of an internal part of `ring`.** `ring` makes a private key for X25519 or ECDH only of random bytes, and never of bytes that a program kept. We hand it the kept bytes as if they were random (`given` in `agreements.rs`), with `ring::test::rand::FixedSliceRandom`, which its authors mark as deprecated and want to remove. The arithmetic and the checks of the key stay those of `ring`. It is the one place that switches off the lint `deprecated`. The other way is the crates `x25519-dalek`, `p256`, and `p384`, which bring more than ten packages.
- `asterion` holds six more modules, about 1,500 lines.

## What we did not choose
- **bcrypt.** The crate `bcrypt` brings `blowfish`, `cipher`, and `inout`: four packages for reading old hashes.
- **Making RSA keys.** `ring` cannot, and the crate `rsa` would bring big numbers and a reader of DER of its own for something that is done once in years. The documentation has the command of OpenSSL.
- **SHA-1 in signatures, P-521, and encrypted tokens and keys.** No program needs them yet.

## Reconsider if
- `ring` gets a new version. It may lack the part above, and may use a private key again by itself. The rows of Project Wycheproof check it. If a safe `ring` for TLS does not have the part, the crates above come in at once, so that TLS never waits.
- A page needs to hide or check something. Then a module of its own, with `Async`, uses `crypto.subtle`.
