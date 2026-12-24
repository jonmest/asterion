# 0032 — Passwords

**Date:** 2026-12-22

**Status:** Accepted. Decision 0041 replaced PBKDF2 with Argon2id for new hashes, and took the JavaScript away. Decision 0084 calls the module `std/crypto/passwords`, and no longer reads the first form of a hash.

## Context
A service with accounts keeps something of each password. The standard library had random bytes and nothing to make a safe text of a password with, and a function written in Asterion would be slower than the one of whoever tries passwords.

## Choice
`std/crypto/password` has two functions, `hash` and `matches` (`[PRG-30]`), over one function that every target has itself: the key that **PBKDF2** makes of a password and a salt with HMAC-SHA-512 in 210,000 rounds, which is what OWASP asks of PBKDF2.

- **On the native target** it is `pbkdf2` of `ring` 0.17.14, which TLS brings already. `asterion-runtime-io` names it, so the start program without TLS has this part of it too.
- **On JavaScript** it is `pbkdf2Sync` of `node:crypto`. A browser has none, so there it is a panic: a page sends the password to its service.
- **The name and the rounds are in the text of a hash**, so a later version can make stronger hashes and still read these.

Both block the thread that they run on for about a tenth of a second. A native service has several; on Node other requests wait.

## What was not chosen
- **scrypt or Argon2id**, which also need much memory for each try and so are harder to try on graphics cards. We built it with the crate `scrypt` first: it works, and it brings 14 packages into the runtime library, which had 71. Argon2 is as large, and Node has it only since version 24. If the stronger function is worth the packages, only `password_key` and the start of the text change.

## Reconsider if
- The packages of scrypt or Argon2 come in for another reason, or somebody who is responsible for accounts asks for them.
- A service signs in so many people at once that the wait matters: then the key is made on another thread.
