set working-directory := "compiler"

# What the runtime library of the native target is built for: this machine, as static executables.
musl := arch() + "-unknown-linux-musl"

# Everything that must pass before a change is merged.
default: check

# Fast checks first, so mistakes show up early.
check: quick lint test
    @# What got cheaper passes in `just test`, so that nobody turns the tests red for others with something good. Before a
    @# release, the file has to say so.
    @if [ -s target/tmp/cheaper.txt ] || [ -s target/tmp/cheaper-with-a-server.txt ]; then echo "tests/abstractions/costs.txt has old numbers: run just costs-write"; exit 1; fi

# Writes what each abstraction costs today into `tests/abstractions/costs.txt` (decision 0137).
costs-write: runtime
    ASTERION_COSTS_WRITE=1 cargo test --quiet --locked --package asterion-cli --test it an_abstraction_costs_what_it_costs_by_hand

# Formatting, patterns, spelling, and the repository's own rules. Run this before every commit.
quick:
    cargo fmt --check
    cd runtime && cargo fmt --all --check
    cargo fmt --manifest-path ../benchmarks/Cargo.toml --check
    ast-grep test --skip-snapshot-tests
    ast-grep scan
    typos
    cargo xtask check
    python3 ../design/tools/spec_check/check.py
    cargo run --quiet --package asterion-cli -- fmt --check ../design/examples ../examples ../packages ../tests ../benchmarks ../stdlib/src
    cargo run --quiet --package asterion-cli -- check ../stdlib/src

# The client of Kafka is left out here and in `test`: it has `check-kafka`.
lint:
    cargo clippy --workspace --all-targets --locked -- -D warnings
    cd runtime && cargo clippy --workspace --exclude asterion-runtime-kafka --all-targets --locked --target {{musl}} -- -D warnings
    cargo deny check bans licenses sources
    cargo deny --manifest-path runtime/Cargo.toml check --config deny.toml licenses sources
    cargo machete

# The browser test passes without a browser, those of Kafka without its start programs, and those with a
# real Postgres, Redis, or server for files without its address, so the last lines say whether they ran.
test: runtime
    rm -f target/tmp/cheaper.txt target/tmp/cheaper-with-a-server.txt target/tmp/browser-test.txt target/tmp/kafka-tests.txt target/tmp/postgres-tests.txt target/tmp/redis-tests.txt target/tmp/storage-tests.txt target/tmp/sign-in-tests.txt target/tmp/debugger-*.txt target/tmp/strace-tests.txt target/tmp/h2spec.txt
    @# Whoever built the client of Kafka once has it built again, so that it fits the compiler.
    if [ -e target/debug/asterion-start-kafka ]; then just runtime-kafka; fi
    @# The same for the start programs of the other machine.
    if [ -e target/debug/asterion-start-linux-arm64 ]; then just runtime-for linux-arm64; fi
    @# Some tests start these with cargo, which would build them first if they were built only as a part of the
    @# workspace, with other features.
    cargo build --quiet --locked --package xtask
    cargo build --quiet --locked --package asterion-cli
    cargo nextest run --workspace --locked
    cd runtime && cargo test --workspace --exclude asterion-runtime-kafka --locked --target {{musl}} --quiet
    cargo test --workspace --locked --doc --quiet
    @cat target/tmp/browser-test.txt 2>/dev/null || echo "the browser test did not run: it wrote no report"
    @cat target/tmp/kafka-tests.txt 2>/dev/null || echo "the tests of programs with Kafka did not run: they wrote no report"
    @cat target/tmp/postgres-tests.txt 2>/dev/null || echo "the tests with a real Postgres did not run: they wrote no report"
    @cat target/tmp/redis-tests.txt 2>/dev/null || echo "the tests with a real Redis did not run: they wrote no report"
    @cat target/tmp/storage-tests.txt 2>/dev/null || echo "the tests with a real server for files did not run: they wrote no report"
    @cat target/tmp/sign-in-tests.txt 2>/dev/null || echo "the tests with a real Keycloak did not run: they wrote no report"
    @cat target/tmp/debugger-*.txt 2>/dev/null || echo "the tests with a debugger did not run: they wrote no report"
    @cat target/tmp/strace-tests.txt 2>/dev/null || echo "the tests that count calls of the system did not run: they wrote no report"
    @if [ -s target/tmp/cheaper.txt ] || [ -s target/tmp/cheaper-with-a-server.txt ]; then echo "these cost less than tests/abstractions/costs.txt says:"; cat target/tmp/cheaper.txt target/tmp/cheaper-with-a-server.txt; fi
    @cat target/tmp/h2spec.txt 2>/dev/null || echo "h2spec did not run: its test wrote no report"

# How many instructions a call from compiled code into the runtime library takes, for each of its functions, against
# `runtime/border.txt` (decision 0127). It counts in the optimized runtime library, on x86-64. `just check` leaves it out,
# because it builds that library once more: GitHub runs it, and so does whoever changes such a function.
border:
    cd runtime && cargo test --release --locked --target {{musl}} --no-default-features --package asterion-runtime border --quiet

# Writes the numbers of today into `runtime/border.txt`.
border-write:
    ASTERION_BORDER_WRITE=1 just border

fmt:
    cargo fmt
    cd runtime && cargo fmt --all
    cargo fmt --manifest-path ../benchmarks/Cargo.toml

# The runtime library of the native target, next to `asterion` in `target/debug` and `target/release`
# (decision 0029). Needs the target `musl`, which `rust-toolchain.toml` lists.
# There are three start programs: `asterion-start-plain`, `asterion-start` with TLS, HTTP/2, the client
# of Postgres, gRPC, and compression, for a program that needs one of them, and the one with the client of
# Kafka as well, which `just runtime-kafka` builds (decision 0036).
runtime:
    cd runtime && cargo build --release --target {{musl}} --no-default-features
    mkdir -p target/debug target/release
    cp runtime/target/{{musl}}/release/asterion-start target/debug/asterion-start-plain
    cp runtime/target/{{musl}}/release/asterion-start target/release/asterion-start-plain
    cd runtime && cargo build --release --target {{musl}}
    cp runtime/target/{{musl}}/release/asterion-start target/debug/
    cp runtime/target/{{musl}}/release/asterion-start target/release/
    @# A tool for one test, which no release has (decision 0137).
    cd runtime && cargo build --release --target {{musl}} --package asterion-steps
    cp runtime/target/{{musl}}/release/asterion-steps target/debug/

# The runtime library for the other machine, `linux-arm64` or `linux-x64`, for `asterion build
# --target` with that name (decision 0031). It goes next to the `asterion` in each of the folders.
# Needs `clang`, which compiles the C of `ring` for every machine.
runtime-for machine *folders="target/debug target/release":
    #!/usr/bin/env bash
    set -euo pipefail
    triple=$(just _triple "{{machine}}")
    if [ "$triple" = "{{musl}}" ]; then echo "this machine is {{machine}}: use \`just runtime\`"; exit 1; fi
    just _start-programs "{{machine}}" {{folders}}

# The name that Rust has for a machine.
_triple machine:
    #!/usr/bin/env bash
    case "{{machine}}" in
        linux-x64) echo x86_64-unknown-linux-musl ;;
        linux-arm64) echo aarch64-unknown-linux-musl ;;
        *) echo "there is no machine named {{machine}}: the names are linux-x64 and linux-arm64" >&2; exit 1 ;;
    esac

# The start programs for a machine, with its name at the end of theirs, in each of the folders.
_start-programs machine *folders:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v clang >/dev/null || { echo "clang is needed for this and was not found"; exit 1; }
    triple=$(just _triple "{{machine}}")
    linker=CARGO_TARGET_$(echo "$triple" | tr 'a-z-' 'A-Z_')_LINKER
    export "CC_${triple//-/_}=clang" "$linker=rust-lld"
    build() {
        (cd runtime && cargo build --release --locked --target "$triple" "${@:2}")
        for folder in {{folders}}; do
            mkdir -p "$folder"
            cp "runtime/target/$triple/release/asterion-start" "$folder/$1-{{machine}}"
        done
    }
    build asterion-start-plain --no-default-features
    build asterion-start

# The start program with the client of Kafka, `asterion-start-kafka`, for this machine, or for
# `linux-x64` or `linux-arm64` (decision 0036). Only programs that connect to Kafka need it. It has a
# recipe of its own because it builds `librdkafka` and OpenSSL, which takes minutes, the tools that
# `runtime/with-musl.sh` names, and the network the first time. To install it:
# `just runtime-kafka "" ~/.cargo/bin`.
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
    (cd runtime && ./with-musl.sh "$arch" \
        cargo build --release --target "$triple" --target-dir target/kafka --features kafka)
    for folder in {{folders}}; do
        mkdir -p "$folder"
        cp "runtime/target/kafka/$triple/release/asterion-start" "$folder/asterion-start-kafka$suffix"
    done

# What `lint` and `test` leave out: the client of Kafka, and the programs that use it.
check-kafka: runtime-kafka
    cd runtime && ./with-musl.sh {{arch()}} cargo clippy --package asterion-runtime --package asterion-runtime-kafka --features kafka --all-targets --locked --target {{musl}} --target-dir target/kafka -- -D warnings
    cd runtime && ./with-musl.sh {{arch()}} cargo test --package asterion-runtime-kafka --locked --target {{musl}} --target-dir target/kafka --quiet
    cargo nextest run --package asterion-cli --locked kafka

# What `check-kafka` leaves out: the client of Kafka and programs that use it, with real servers, Apache
# Kafka and Redpanda. Needs Docker, and loads the images once, 850 MB. It starts containers whose names
# begin with `asterion-kafka-check-`, on ports that are free, and removes them at the end.
check-kafka-servers: runtime-kafka
    ./runtime/crates/asterion-runtime-kafka/with-servers.sh {{arch()}}

# What `test` leaves out: the client of Postgres and programs that use it, with real servers. Needs Docker, and
# loads the images once. It starts containers whose names begin with `asterion-pg-check-`, on ports
# that are free, and removes them at the end.
check-postgres: runtime
    ./runtime/crates/asterion-runtime-postgres/with-servers.sh {{musl}}

# The tests of `std/database/redis` with real servers: Redis 6.2, 7.2, and 8, and Valkey 9 (decision
# 0090). Needs Docker.
check-redis: runtime
    ./crates/asterion-cli/tests/it/services/redis/with-servers.sh

# The tests of `std/cloud/storage` with real servers that speak S3: MinIO, Garage, the Versity gateway, and
# RustFS (decision 0092). Needs Docker and `curl`, and loads the images once, 1.1 GB.
check-storage: runtime
    ./crates/asterion-cli/tests/it/library/storage/with-servers.sh

# The package `dynamodb` with the DynamoDB that AWS gives for tests (decision 0092). Needs Docker.
check-dynamodb: runtime
    cargo build --package asterion-cli --locked
    ../packages/dynamodb/checks/with-server.sh target/debug/asterion

# A service of ours and its client with nginx, HAProxy, Caddy, Traefik, and Envoy between them: what a client gets has to be
# the same as without one (decision 0085). Needs Docker, and loads the images once, 500 MB.
check-proxies: runtime
    cargo build --package asterion-cli --locked
    ./crates/asterion-cli/tests/it/services/proxies/with-proxies.sh target/debug/asterion

# Clients of others, curl, Node, Go, and Java, with a service of ours, and our client with our service while a proxy cuts
# their connections by chance (decision 0085). Needs Docker and Node, and loads the images once, 830 MB.
check-clients: runtime
    cargo build --package asterion-cli --locked
    ./crates/asterion-cli/tests/it/services/clients/with-clients.sh target/debug/asterion

# The tests of `std/web/oauth` with a real provider, Keycloak 26.4, or the version in `KEYCLOAK` (decision
# 0091). Needs Docker, and loads the image once, 460 MB.
check-sign-in: runtime
    ./crates/asterion-cli/tests/it/services/sign_in/with-keycloak.sh

# The files of a release, in `target/dist` (decision 0040): an archive for each machine, the
# extension for VS Code, `install.sh`, the list of what is inside, and the checksums. Needs `clang` and `npm`.
dist: (dist-programs "linux-x64") (dist-programs "linux-arm64") dist-extension dist-archives

# The first part of `just dist`: `asterion` and the start programs for one machine, in
# `target/dist-programs`. The paths of this computer are kept out of them, and those of the standard
# library of Rust are written as if its source was not installed.
dist-programs machine:
    #!/usr/bin/env bash
    set -euo pipefail
    triple=$(just _triple "{{machine}}")
    folder=target/dist-programs/{{machine}}
    rm -rf "$folder"
    rust=$(rustc --print sysroot)/lib/rustlib/src/rust=/rustc/$(rustc -vV | sed -n 's/^commit-hash: //p')
    # RUSTFLAGS replaces the flags in `runtime/.cargo/config.toml`, so take them from there.
    flags=$(sed -n 's/^rustflags = \[\(.*\)\]$/\1/p' runtime/.cargo/config.toml | sed 's/"//g; s/,/ /g')
    export RUSTFLAGS="$flags --remap-path-prefix=$PWD=asterion --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=cargo --remap-path-prefix=$rust"
    just _start-programs "{{machine}}" "$folder"
    just runtime-kafka "{{machine}}" "$folder"
    start=$folder/asterion-start-kafka
    if [ -e "$start" ]; then mv "$start" "$start-{{machine}}"; fi
    export "CARGO_TARGET_$(echo "$triple" | tr 'a-z-' 'A-Z_')_LINKER=rust-lld"
    export CARGO_PROFILE_RELEASE_STRIP=symbols
    cargo build --release --locked --package asterion-cli --target "$triple"
    cp "target/$triple/release/asterion" "$folder/"

# The extension for VS Code, in `target/dist-extension`. The packages of npm that pack it are those
# of the lock file. They run code of many people, so a release does this where no program is.
dist-extension:
    #!/usr/bin/env bash
    set -euo pipefail
    export SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)
    rm -rf target/dist-extension target/dist-vscode target/dist-pack
    mkdir -p target/dist-extension
    cp -r ../editors/vscode target/dist-vscode
    cat ../LICENSE-MIT <(echo) ../LICENSE-APACHE >target/dist-vscode/LICENSE.txt
    cp -r ../editors/pack target/dist-pack
    for folder in target/dist-vscode target/dist-pack; do
        npm ci --prefix "$folder" --omit=dev --ignore-scripts --no-audit --no-fund
    done
    out=$PWD/target/dist-extension/asterion-vscode.vsix
    cd target/dist-vscode
    npm run --silent test:programs
    ../dist-pack/node_modules/.bin/vsce package --out "$out"

# The last part: packs the programs of both machines, and takes the extension if it is there. Each start program is built once and is in
# both archives, so `asterion build` writes the same executable on both machines.
dist-archives:
    #!/usr/bin/env bash
    set -euo pipefail
    dist=target/dist programs=target/dist-programs
    starts="asterion-start-plain asterion-start asterion-start-kafka"
    rm -rf "$dist"
    mkdir -p "$dist"
    export SOURCE_DATE_EPOCH=$(git log -1 --format=%ct)
    for machine in linux-x64 linux-arm64; do
        name=asterion-$machine
        mkdir "$dist/$name"
        install -m 755 "$programs/$machine/asterion" "$dist/$name/"
        ln -s asterion "$dist/$name/ast"
        for other in linux-x64 linux-arm64; do
            end=-$other
            if [ "$other" = "$machine" ]; then end=; fi
            for start in $starts; do
                install -m 755 "$programs/$other/$start-$other" "$dist/$name/$start$end"
            done
        done
        cp ../LICENSE-MIT ../LICENSE-APACHE "$dist/$name/"
        if grep --recursive --files-with-matches --binary-files=text --fixed-strings "$(dirname "$PWD")" "$dist/$name"; then
            echo "these programs name the folder that they were built in" >&2
            exit 1
        fi
        cargo xtask licenses >"$dist/$name/LICENSES.txt"
        cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$dist/$name/LICENSES-RUST.html"
        tar --create --sort=name --owner=0 --group=0 --numeric-owner --mode=u=rwX,go=rX \
            --mtime="@$SOURCE_DATE_EPOCH" --directory="$dist" "$name" | gzip -9n >"$dist/$name.tar.gz"
        rm -r "$dist/$name"
    done
    if [ -e target/dist-extension/asterion-vscode.vsix ]; then
        cp target/dist-extension/asterion-vscode.vsix "$dist/"
    else
        echo "there is no extension for VS Code: \`just dist-extension\` packs it"
    fi
    cp ../install.sh "$dist/"
    # What is inside, for programs that look for known problems in it.
    cargo xtask parts >"$dist/asterion.cdx.json"
    cd "$dist"
    sha256sum -- * >SHA256SUMS
    cat SHA256SUMS

# The public test suites in `tests/suites`, and a table of what they gave.
suites:
    rm -rf target/tmp/suite_*
    cargo nextest run -p asterion-cli --locked suites::
    @echo '| Suite | Target | Cases | Right | Wrong | Refused on purpose |'
    @echo '|---|---|---|---|---|---|'
    @cat target/tmp/suite_*/dist/result.txt

# Measures how fast programs in Asterion are, against Rust, Go, and Node: everything, or the groups and programs
# that are named (`benchmarks/README.md`). Nothing depends on its numbers.
bench *which: runtime
    cargo build --quiet --release --locked --package asterion-cli
    python3 -u ../benchmarks/run.py {{which}}

# Runs h2spec against a server of HTTP/2 (`web/http2.rs` of the suites). It is a program of others, version
# 2.6.0, which is loaded once into `target/tools` and has to have this digest.
h2spec:
    #!/usr/bin/env bash
    set -euo pipefail
    mkdir -p target/tools
    archive=target/tools/h2spec_linux_amd64.tar.gz
    if [ ! -e "$archive" ]; then
        curl --fail --silent --show-error --location --output "$archive" \
            https://github.com/summerwind/h2spec/releases/download/v2.6.0/h2spec_linux_amd64.tar.gz
    fi
    echo "157ee0de702e01ad40e752dbf074b366027e550c8e7504f9450da2809e279318  $archive" | sha256sum --check --quiet
    tar -xzf "$archive" -C target/tools h2spec
    cargo test -p asterion-cli --locked --test it library::suites::web::http2 -- --nocapture

# Runs the Autobahn test suite against a server of web sockets, and prints the cases that are not
# right. It needs Docker, and loads an image of 1 GB once. The container has no network: the server
# runs in it. Large messages (9) and compression (12, 13), which the library does not have, are left out.
autobahn:
    #!/usr/bin/env bash
    set -euo pipefail
    image=crossbario/autobahn-testsuite@sha256:519915fb568b04c9383f70a1c405ae3ff44ab9e35835b085239c258b6fac3074
    cargo test -p asterion-cli --locked --test it library::suites::web::sockets
    folder=$PWD/target/autobahn
    rm -rf "$folder"
    mkdir -p "$folder"
    cp target/tmp/suite_sockets_native/dist/main "$folder/server"
    docker run --rm --network none --user "$(id -u):$(id -g)" --env HOME=/tmp --volume "$folder:/work" \
        --workdir /work "$image" sh -c '
            ./server 127.0.0.1:9001 & sleep 1
            echo "{\"outdir\": \"/work\", \"servers\": [{\"agent\": \"asterion\", \"url\": \"ws://127.0.0.1:9001\"}],
                \"cases\": [\"*\"], \"exclude-cases\": [\"9.*\", \"12.*\", \"13.*\"]}" >client.json
            wstest --mode fuzzingclient --spec client.json >/dev/null'
    jq -r '.asterion | "\(length) cases", (to_entries[]
        | select([.value.behavior, .value.behaviorClose] - ["OK", "INFORMATIONAL"] != [])
        | "\(.key) \(.value.behavior), close: \(.value.behaviorClose) \(.value.remoteCloseCode)")' "$folder/index.json"

# Runs random programs on JavaScript and on the native target and compares them (not nextest, whose time limit would stop a long run).
random-native seed="1" count="500":
    ASTERION_RANDOM_SEED={{seed}} ASTERION_RANDOM_COUNT={{count}} cargo test -p asterion-cli --locked random_programs_do_the_same -- --nocapture

# Runs the tests of the memory of objects, of the lists of free blocks, and of a cancel beside the last step of work in
# Miri, with `seeds` different orders of the threads. It finds an order of memory that is too weak, which x86-64 hides and
# arm64 does not. Left out is what Miri cannot run or see: tasks on their own stacks, which freed block comes next, and an
# object that is never freed on purpose. The compiler of the project has no Miri, so this needs
# `rustup toolchain install nightly-2026-02-23 --component miri,rust-src`.
miri toolchain="nightly-2026-02-23" seeds="64":
    cd runtime && RUSTFLAGS="--cap-lints warn" CARGO_TARGET_DIR=target/miri \
        MIRIFLAGS="-Zmiri-permissive-provenance -Zmiri-disable-isolation -Zmiri-many-seeds=0..{{seeds}}" \
        cargo +{{toolchain}} miri test --locked --package asterion-runtime-objects --lib -- \
        objects:: memory:: blocks_that_threads_pass_on a_thread_that_ends \
        --skip is_overwritten_when_it_is_freed --skip in_the_same_order --skip as_the_inline_code_does
    cd runtime && RUSTFLAGS="--cap-lints warn" CARGO_TARGET_DIR=target/miri \
        MIRIFLAGS="-Zmiri-permissive-provenance -Zmiri-disable-isolation -Zmiri-many-seeds=0..{{seeds}}" \
        cargo +{{toolchain}} miri test --locked --package asterion-runtime-tasks --lib -- waiting::deliver

# Comparisons by chance that take longer than a test may (tests/suites/chance): both targets with each other for every
# function, changes in place with a reader that copies everything, dates and streams with Python, the formats that the
# library writes with Ruby and Python, programs of the tests that are changed, and those that are formatted. Needs
# `node`, `python3`, and `ruby`.
chance seed="1":
    cargo build --quiet --locked --package asterion-cli
    rm -rf target/tmp/chance
    mkdir -p target/tmp/chance
    python3 ../tests/suites/chance/both.py target/debug/asterion target/tmp/chance {{seed}} 10
    python3 ../tests/suites/chance/every.py target/debug/asterion target/tmp/chance/every {{seed}} 24
    python3 ../tests/suites/chance/states.py $PWD/target/debug/asterion target/tmp/chance/states {{seed}} 1200
    python3 ../tests/suites/chance/model.py target/debug/asterion target/tmp/chance {{seed}} 20
    python3 ../tests/suites/chance/written.py $PWD/target/debug/asterion target/tmp/chance {{seed}} 2000
    python3 ../tests/suites/chance/urls.py $PWD/target/debug/asterion target/tmp/chance {{seed}} 8000
    python3 ../tests/suites/chance/templates.py $PWD/target/debug/asterion target/tmp/chance {{seed}} 6000
    python3 ../tests/suites/chance/files.py $PWD/target/debug/asterion target/tmp/chance/files {{seed}} 5000
    python3 ../tests/suites/chance/requests.py $PWD/target/debug/asterion target/tmp/chance/requests {{seed}} 5000
    python3 ../tests/suites/chance/connections.py $PWD/target/debug/asterion target/tmp/chance/connections {{seed}} 5000
    python3 ../tests/suites/chance/races.py $PWD/target/debug/asterion target/tmp/chance/races {{seed}} 90
    python3 ../tests/suites/chance/tasks.py $PWD/target/debug/asterion target/tmp/chance/tasks {{seed}} 300
    python3 ../tests/suites/chance/editor.py $PWD/target/debug/asterion target/tmp/chance {{seed}} 200 ../tests/conformance/programs/PRG_1[6-8]*.ast
    python3 ../tests/suites/chance/renamed.py $PWD/target/debug/asterion target/tmp/chance {{seed}} 25 ../tests/conformance/programs/PRG_1[2-5]*.ast
    python3 ../tests/suites/chance/fixed.py $PWD/target/debug/asterion target/tmp/chance {{seed}} 25 ../tests/conformance/programs/PRG_1[2-5]*.ast
    python3 ../tests/suites/chance/shaken.py target/debug/asterion target/tmp/chance/shaken {{seed}} 3000
    python3 ../tests/suites/chance/mutants.py $PWD/target/debug/asterion $PWD/target/tmp/chance/mutants {{seed}} 300

# Many more programs of `states.py` than `just chance` has, for `target` alone: arrays, records, and texts that change in
# place, beside a reader that copies everything. A hundred thousand take ten minutes for `browser`, and a quarter of that
# number for `native`.
states seed="1" count="20000" target="browser":
    cargo build --quiet --locked --package asterion-cli
    python3 ../tests/suites/chance/states.py $PWD/target/debug/asterion target/tmp/states-{{target}} {{seed}} {{count}} {{target}}

# Builds functions of a tenth of `lines` and of `lines`, which may take a time that grows with them and not with their square.
long lines="100000":
    cargo build --quiet --locked --package asterion-cli
    python3 ../tests/suites/chance/long.py $PWD/target/debug/asterion target/tmp/long {{lines}}

# Runs the programs of tests/native.txt for the other machine and compares them with JavaScript.
# `emulator` is a program that runs them here, such as `qemu-aarch64-static`. Needs `just runtime-for`.
# On a machine of that kind it is left out, and `just runtime` is enough.
native-on machine emulator="":
    ASTERION_TEST_TARGET={{machine}} ASTERION_RUN_WITH="{{emulator}}" cargo test -p asterion-cli --locked --test it conformance::native -- --test-threads 3

# Runs the programs of tests/native.txt and of tests/conformance/native under valgrind, which follows the program that `asterion test` starts.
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
    done < <(cat ../tests/native.txt; cd ../tests/conformance && ls native/*.ast)
    exit "$failed"

# The Lean proofs. Not part of `check`, because not everyone has Lean.
[working-directory: "design/formal"]
formal:
    lake build

# Known security problems in dependencies. Needs the network. The lists of `cargo deny` have only
# packages of Rust, so the project of the ML-KEM in C, which is a copy, is asked itself (decision 0067).
advisories: (_advisories-of "pq-code-package/mlkem-native" "v2.1.0")
    cargo deny check advisories
    cargo deny --manifest-path runtime/Cargo.toml check --config deny.toml advisories

# Fails if a project on GitHub has published a security problem, and says if it has a newer version.
_advisories-of project version:
    #!/usr/bin/env bash
    set -euo pipefail
    ask() {
        curl --fail --silent --show-error --location ${GITHUB_TOKEN:+--header "authorization: Bearer $GITHUB_TOKEN"} \
            "https://api.github.com/repos/{{project}}/$1"
    }
    newest=$(ask releases/latest | sed -n 's/^ *"tag_name": "\(.*\)",$/\1/p')
    if [ "$newest" != "{{version}}" ]; then echo "{{project}}: ${newest:-an unknown version} is newer than our {{version}}"; fi
    if ask security-advisories | grep '"ghsa_id"\|"summary"'; then
        echo "{{project}} has published these problems: https://github.com/{{project}}/security/advisories" >&2
        exit 1
    fi
    echo "{{project}}: no published problems"

# Installs `asterion` for this user, and `ast` as a short name for it.
install:
    cargo install --locked --path crates/asterion-cli
    cd runtime && cargo build --release --target {{musl}} --no-default-features
    cp runtime/target/{{musl}}/release/asterion-start "${CARGO_HOME:-$HOME/.cargo}/bin/asterion-start-plain"
    cd runtime && cargo build --release --target {{musl}}
    cp runtime/target/{{musl}}/release/asterion-start "${CARGO_HOME:-$HOME/.cargo}/bin/"
    ln -sf asterion "${CARGO_HOME:-$HOME/.cargo}/bin/ast"
    @installed="${CARGO_HOME:-$HOME/.cargo}/bin/asterion"; active="$(command -v asterion || true)"; if [ -n "$active" ] && [ "$active" != "$installed" ]; then echo "warning: $active shadows $installed on PATH (remove the older install or adjust PATH)" >&2; fi

# The website, in `website/dist` (decision 0111). Needs Node, and the `asterion` of `just install`.
website:
    node ../website/build.mjs

# Installs the tools that the other commands need, but for `clang`, which comes with the system.
tools:
    cargo install --locked ast-grep@0.51.4 cargo-deny@0.19.4 cargo-insta cargo-machete@0.9.2 cargo-nextest@0.9.128 typos-cli@1.45.1
