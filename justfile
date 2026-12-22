set working-directory := "compiler"

# What the runtime library of the native target is built for: this machine, as static executables.
musl := arch() + "-unknown-linux-musl"

# Everything that must pass before a change is merged.
default: check

# Fast checks first, so mistakes show up early.
check: quick lint test

# Formatting, patterns, spelling, and the repository's own rules. Run this before every commit.
quick:
    cargo fmt --check
    cd runtime && cargo fmt --all --check
    ast-grep test --skip-snapshot-tests
    ast-grep scan
    typos
    cargo xtask check
    python3 ../design/tools/spec_check/check.py
    cargo run --quiet --package asterion-cli -- fmt --check ../design/examples ../examples ../tests ../stdlib/src

# The client of Kafka is left out here and in `test`: it has `check-kafka`.
lint:
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cd runtime && cargo clippy --workspace --exclude asterion-runtime-kafka --all-targets --locked --target {{musl}} -- -D warnings
    cargo deny check bans licenses sources
    cargo deny --manifest-path runtime/Cargo.toml check --config deny.toml licenses sources
    cargo machete

# The browser test passes without a browser, and those of Kafka without its start programs, so the
# last lines say whether they ran.
test: runtime
    rm -f target/tmp/browser-test.txt target/tmp/kafka-tests.txt
    @# Whoever built the client of Kafka once has it built again, so that it fits the compiler.
    if [ -e target/debug/asterion-start-kafka ]; then just runtime-kafka; fi
    cargo nextest run --workspace --locked
    cd runtime && cargo test --workspace --exclude asterion-runtime-kafka --locked --target {{musl}} --quiet
    cargo test --workspace --locked --doc --quiet
    @cat target/tmp/browser-test.txt 2>/dev/null || echo "the browser test did not run: it wrote no report"
    @cat target/tmp/kafka-tests.txt 2>/dev/null || echo "the tests of programs with Kafka did not run: they wrote no report"

fmt:
    cargo fmt
    cd runtime && cargo fmt --all

# The runtime library of the native target, next to `asterion` in `target/debug` and `target/release`
# (decision 0029). Needs the target `musl`, which `rust-toolchain.toml` lists.
# There are three start programs: `asterion-start-plain` without TLS and HTTP/2, for a program that
# sends no requests, `asterion-start` with them, and `asterion-start-postgres` with the client of
# Postgres as well (decision 0034). `just runtime-kafka` builds those with the client of Kafka.
runtime:
    cd runtime && cargo build --release --target {{musl}} --no-default-features
    mkdir -p target/debug target/release
    cp runtime/target/{{musl}}/release/asterion-start target/debug/asterion-start-plain
    cp runtime/target/{{musl}}/release/asterion-start target/release/asterion-start-plain
    cd runtime && cargo build --release --target {{musl}}
    cp runtime/target/{{musl}}/release/asterion-start target/debug/
    cp runtime/target/{{musl}}/release/asterion-start target/release/
    cd runtime && cargo build --release --target {{musl}} --features postgres
    cp runtime/target/{{musl}}/release/asterion-start target/debug/asterion-start-postgres
    cp runtime/target/{{musl}}/release/asterion-start target/release/asterion-start-postgres

# The runtime library for the other machine, `linux-arm64` or `linux-x64`, for `asterion build
# --target` with that name (decision 0031). It goes next to the `asterion` in each of the folders.
# Needs `clang`, which compiles the C of `ring` for every machine.
runtime-for machine *folders="target/debug target/release":
    #!/usr/bin/env bash
    set -euo pipefail
    case "{{machine}}" in
        linux-x64) arch=x86_64 ;;
        linux-arm64) arch=aarch64 ;;
        *) echo "there is no machine named {{machine}}: the names are linux-x64 and linux-arm64"; exit 1 ;;
    esac
    if [ "$arch" = "{{arch()}}" ]; then echo "this machine is {{machine}}: use \`just runtime\`"; exit 1; fi
    command -v clang >/dev/null || { echo "clang is needed for this and was not found"; exit 1; }
    triple=$arch-unknown-linux-musl
    linker=CARGO_TARGET_$(echo "$triple" | tr 'a-z-' 'A-Z_')_LINKER
    export "CC_${triple//-/_}=clang" "$linker=rust-lld"
    build() {
        (cd runtime && cargo build --release --target "$triple" "${@:2}")
        for folder in {{folders}}; do
            mkdir -p "$folder"
            cp "runtime/target/$triple/release/asterion-start" "$folder/$1-{{machine}}"
        done
    }
    build asterion-start-plain --no-default-features
    build asterion-start
    build asterion-start-postgres --features postgres

# The two start programs with the client of Kafka, `asterion-start-kafka` and
# `asterion-start-postgres-kafka`, for this machine, or for `linux-x64` or `linux-arm64` (decision
# 0036). Only programs that connect to Kafka need them. They have a recipe of their own because they
# build `librdkafka` and OpenSSL, which takes minutes, the tools that `runtime/with-musl.sh` names,
# and the network the first time. To install them: `just runtime-kafka "" ~/.cargo/bin`.
runtime-kafka machine="" *folders="target/debug target/release":
    #!/usr/bin/env bash
    set -euo pipefail
    case "{{machine}}" in
        "") arch={{arch()}} ;;
        linux-x64) arch=x86_64 ;;
        linux-arm64) arch=aarch64 ;;
        *) echo "there is no machine named {{machine}}: the names are linux-x64 and linux-arm64"; exit 1 ;;
    esac
    suffix=-{{machine}}
    if [ "$arch" = "{{arch()}}" ]; then suffix=; fi
    triple=$arch-unknown-linux-musl
    build() {
        (cd runtime && ./with-musl.sh "$arch" \
            cargo build --release --target "$triple" --target-dir target/kafka --features "$2")
        for folder in {{folders}}; do
            mkdir -p "$folder"
            cp "runtime/target/kafka/$triple/release/asterion-start" "$folder/$1$suffix"
        done
    }
    build asterion-start-kafka kafka
    build asterion-start-postgres-kafka postgres,kafka

# What `lint` and `test` leave out: the client of Kafka, and the programs that use it.
check-kafka: runtime-kafka
    cd runtime && ./with-musl.sh {{arch()}} cargo clippy --package asterion-runtime --package asterion-runtime-kafka --features kafka --all-targets --locked --target {{musl}} --target-dir target/kafka -- -D warnings
    cd runtime && ./with-musl.sh {{arch()}} cargo test --package asterion-runtime-kafka --locked --target {{musl}} --target-dir target/kafka --quiet
    cargo nextest run --package asterion-cli --locked kafka

# Runs random programs on JavaScript and on the native target and compares them (not nextest, whose time limit would stop a long run).
random-native seed="1" count="500":
    ASTERION_RANDOM_SEED={{seed}} ASTERION_RANDOM_COUNT={{count}} cargo test -p asterion-cli --locked random_programs_do_the_same -- --nocapture

# Runs the programs of tests/native.txt for the other machine and compares them with JavaScript.
# `emulator` is a program that runs them here, such as `qemu-aarch64-static`. Needs `just runtime-for`.
native-on machine emulator:
    ASTERION_TEST_TARGET={{machine}} ASTERION_RUN_WITH={{emulator}} cargo test -p asterion-cli --locked --test it conformance::native -- --test-threads 3

# Runs the programs of tests/native.txt under valgrind, which follows the program that `asterion test` starts.
native-memory:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v valgrind >/dev/null || { echo "valgrind is needed for this and was not found"; exit 1; }
    cargo build --quiet -p asterion-cli
    just runtime
    failed=0
    while read -r file; do
        case "$file" in ''|'#'*) continue ;; esac
        echo "$file"
        valgrind --error-exitcode=9 --quiet --trace-children=yes \
            target/debug/asterion test --target native "../tests/conformance/$file" >/dev/null || failed=1
    done < ../tests/native.txt
    exit "$failed"

# The Lean proofs. Not part of `check`, because not everyone has Lean.
[working-directory: "design/formal"]
formal:
    lake build

# Known security problems in dependencies. Needs the network.
advisories:
    cargo deny check advisories
    cargo deny --manifest-path runtime/Cargo.toml check --config deny.toml advisories

# The commit and its date, which `asterion --version` says, with `-changed` if files differ from it.
# Nothing outside of a Git repository.
_built-from:
    #!/usr/bin/env bash
    commit=$(git describe --always --exclude '*' --abbrev=12 --dirty=-changed 2>/dev/null) || exit 0
    echo "$commit $(TZ=UTC git log -1 --date=format-local:%F --format=%cd)"

# Installs `asterion` for this user, and `ast` as a short name for it.
install:
    ASTERION_BUILT_FROM="$(just _built-from)" cargo install --locked --path crates/asterion-cli
    cd runtime && cargo build --release --target {{musl}} --no-default-features
    cp runtime/target/{{musl}}/release/asterion-start "${CARGO_HOME:-$HOME/.cargo}/bin/asterion-start-plain"
    cd runtime && cargo build --release --target {{musl}}
    cp runtime/target/{{musl}}/release/asterion-start "${CARGO_HOME:-$HOME/.cargo}/bin/"
    cd runtime && cargo build --release --target {{musl}} --features postgres
    cp runtime/target/{{musl}}/release/asterion-start "${CARGO_HOME:-$HOME/.cargo}/bin/asterion-start-postgres"
    ln -sf asterion "${CARGO_HOME:-$HOME/.cargo}/bin/ast"

# Installs the tools that the other commands need.
tools:
    cargo install --locked ast-grep@0.51.4 cargo-deny@0.19.4 cargo-insta cargo-machete@0.9.2 cargo-nextest@0.9.128 typos-cli@1.45.1
