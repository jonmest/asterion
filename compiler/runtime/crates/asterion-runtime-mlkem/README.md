# `asterion-runtime-mlkem`

ML-KEM-768 (FIPS 203) for the key exchange of TLS in `asterion-runtime-io` (PRG-16, decision 0067).
It uses `zeroize`, and `cc` to compile the C code.

## What is in it

- **`mlkem-native/`.** The files of [mlkem-native](https://github.com/pq-code-package/mlkem-native)
  2.1.0 that ML-KEM-768 needs, unchanged, and its license. `SHA256SUMS` has the commit that they are
  from and a digest of each. `cargo xtask check` reports a file that was changed, added, or removed.
- **`build.rs`.** Compiles them with the C compiler of the system.
- **`keys.rs`.** The three functions that are needed: `pair` makes keys, `hide` hides a secret with a
  public key, and `find` finds it with the private key.

## What callers rely on

- Every size is in a type. Bytes from outside need no check but that of their length.
- `hide` refuses a public key that FIPS 203 does not allow.
- Private keys and secrets are overwritten when they are not needed any more. The random bytes belong
  to the caller, who overwrites them.
- Nothing here is random by itself.

## `unsafe`

The three calls of C in `keys.rs`.

## Taking a new version

Nobody tells us of a mistake in this code through the packages of Rust. `just advisories` asks the
project every night: a security problem that it publishes ends the check, and a newer version is
named. To take one:

1. Look at what changed, and whether the authors of liboqs name the same commit for the version in
   `scripts/copy_from_upstream/copy_from_upstream.yml`. The project does not sign its versions.
2. Copy the files that `cc -MM` names for `mlkem_native.c` with the settings of `build.rs`, and
   `LICENSE`. Write `SHA256SUMS` again, and the version in the recipe `advisories`, in
   `licenses/text.rs` of `xtask`, and here.
3. Run the tests, and the examples of NIST and Project Wycheproof, which decision 0067 names.

## Tests

`cargo test -p asterion-runtime-mlkem --target x86_64-unknown-linux-musl` in `compiler/runtime`. The
example of a whole key exchange is in the tests of `tls` in `asterion-runtime-io`.
