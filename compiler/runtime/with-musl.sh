#!/usr/bin/env bash
# Runs a command that compiles C with the headers of musl, the C library of the start programs:
#
#     runtime/with-musl.sh x86_64 cargo build --target x86_64-unknown-linux-musl --features kafka
#
# Only the client of Kafka needs it (decision 0036). Rust has musl itself but not its headers, so
# they come from the package of Debian, once, into the folder `target` of the runtime library. Needs
# `clang`, which compiles for every machine, and `curl`, `ar`, `tar`, `xz`, `perl`, `make`, and
# `patch`.
set -euo pipefail

runtime=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
arch=$1
shift

# musl 1.2.5, which is the version in Rust. The address is that of the content and never changes.
version=1.2.5-3
case "$arch" in
    x86_64)
        address=https://snapshot.debian.org/file/82a00aa8bda0e4085ed76c344bccf8061f4d8234
        sum=fb173bdd7a292097cb6c8b5418b11ea220d35d7a793e90df232a23f8b0d31f6c
        ;;
    aarch64)
        address=https://snapshot.debian.org/file/cf27ab474624b5692b9abef9fcad1a2c7bc19300
        sum=0a169a57bb055830fe398aa2b04bed5541cc1736361e670192f0b3235a7b3662
        ;;
    *)
        echo "there are no headers for $arch: the names are x86_64 and aarch64" >&2
        exit 1
        ;;
esac

for tool in clang curl ar tar xz perl make patch; do
    command -v "$tool" >/dev/null || {
        echo "$tool is needed to build the client of Kafka and was not found" >&2
        exit 1
    }
done

musl=$runtime/target/musl/$version-$arch
if [ ! -d "$musl" ]; then
    mkdir -p "$runtime/target/musl"
    new=$(mktemp -d "$runtime/target/musl/new.XXXXXX")
    trap 'rm -rf "$new"' EXIT
    echo "getting the headers of musl $version for $arch from snapshot.debian.org" >&2
    curl --fail --silent --show-error --location --retry 3 --output "$new/package.deb" "$address"
    echo "$sum  $new/package.deb" | sha256sum --check --quiet >&2
    mkdir "$new/files"
    ar p "$new/package.deb" data.tar.xz | tar --extract --xz --directory "$new/files"
    mv "$new/files" "$musl"
    rm -rf "$new"
    trap - EXIT
fi

# The scripts that build `librdkafka` and OpenSSL take one name as the compiler, so it is a script
# with the options in it. Some of their checks link a small program, which must find musl and not the
# C library of this machine. Code for arm64 can need functions that Rust keeps in `compiler_builtins`.
#
# The compiler is also where our changes to `librdkafka` come in, because the script that builds it
# copies the source and compiles the copy at once. Each has the name of the file that it changes. One that
# does not fit ends the build.
triple=$arch-unknown-linux-musl
sysroot=$(cd "$runtime" && rustc --print sysroot)
host=$(cd "$runtime" && rustc -vV | sed -n 's/^host: //p')
linker=$sysroot/lib/rustlib/$host/bin/gcc-ld/ld.lld
builtins=$(echo "$sysroot/lib/rustlib/$triple/lib/"libcompiler_builtins-*.rlib)
libraries=$musl/usr/lib/$arch-linux-musl
compiler=$musl/bin/asterion-cc-$arch
mkdir -p "$musl/bin"
changes=$runtime/patches/librdkafka-2.16.0
cat >"$compiler.$$" <<END
#!/bin/sh
before="--ld-path=$linker -static -nostdlib -L$libraries $libraries/crt1.o"
after="-lc $builtins"
for argument in "\$@"; do
    case "\$argument" in
        -c | -E | -S | -M | -MM | -r | -v | --version | -dumpmachine) before= after= ;;
        rdkafka_*.c)
            change="$changes/\$argument.patch"
            if [ -e "\$change" ] && [ ! -e "\$argument.changed" ]; then
                patch --batch --forward --strip=1 --input="\$change" >&2 || exit 1
                touch "\$argument.changed"
            fi
            ;;
    esac
done
exec clang --target=$triple --sysroot="$musl" -nostdlibinc \\
    -isystem "$musl/usr/include/$arch-linux-musl" \$before "\$@" \$after
END
chmod +x "$compiler.$$"
mv "$compiler.$$" "$compiler"

# Cargo does not know of the changes, so what was built with others is removed.
built=$runtime/target/kafka
sum=$(cat "$changes"/*.patch | sha256sum)
if [ "$(cat "$built/librdkafka-change" 2>/dev/null)" != "$sum" ]; then
    rm -rf "$built"/*/*/build/rdkafka-sys-* "$built"/*/*/.fingerprint/rdkafka-sys-*
    mkdir -p "$built"
    echo "$sum" >"$built/librdkafka-change"
fi

# OpenSSL writes the name of its compiler and the time into the program. So it gets a name without a
# folder, and always the same time. That is not 0, which OpenSSL takes for no time at all.
export PATH=$musl/bin:$PATH
export CC=${compiler##*/}
export "CC_${triple//-/_}=$CC"
export SOURCE_DATE_EPOCH=1
# Libraries that `pkg-config` knows are those of this machine.
export PKG_CONFIG_LIBDIR=$musl
if [ "$arch" != "$(uname -m)" ]; then
    export "CARGO_TARGET_$(echo "$triple" | tr 'a-z-' 'A-Z_')_LINKER=rust-lld"
fi
exec "$@"
