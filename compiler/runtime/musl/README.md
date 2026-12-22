# The headers of musl

SQLite is C, and it is compiled for musl, the C library of the start programs. Rust brings musl
itself but not its headers. These are the 35 of version 1.2.5 that `sqlite3.c` needs, unchanged from
the package `musl-dev` 1.2.5-3 of Debian (decision 0052), for `x86_64` and `aarch64`. The files in
`bits/` that differ between the two choose one of `bits/x86_64/` and `bits/aarch64/`.

`.cargo/config.toml` puts the folder in front of the headers of this computer, so `cargo build` in
`compiler/runtime` needs a C compiler and nothing else. The client of Kafka needs more headers than
these, and gets them with `with-musl.sh`.

The authors of musl allow everyone to use these files without a notice. The list of licenses in a
release names musl anyway.
