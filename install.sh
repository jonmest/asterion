#!/bin/sh
# Installs Asterion on Linux, or updates it.
#
#   install.sh [--version <version>] [--to <folder>] [--from <url>]
#
#   --version  which version, such as 0.1.0. The newest one if this is left out
#   --to       the folder for the programs, which is ~/.local/bin if this is left out
#   --from     where the files of a release are, for a copy of them that is not on GitHub
#
# It writes `asterion`, its start programs, and the short name `ast` into that folder, and nothing
# anywhere else. To remove Asterion, delete these files.
set -eu

releases=https://github.com/jonmest/asterion/releases

fail() {
    echo "install.sh: $1" >&2
    exit 1
}

download() {
    curl -fsSL --proto-redir =https -o "$2" "$1/$2" || fail "$1/$2 could not be downloaded"
}

# Everything is in a function, so that a part of this file does nothing if the download of it stops.
main() {
    # With it, `cd` can go to a folder of the same name elsewhere.
    unset CDPATH
    from=$releases/latest/download
    to=${HOME:-}/.local/bin
    while [ $# -gt 0 ]; do
        [ $# -ge 2 ] || fail "\`$1\` is not known or has no value"
        case "$1" in
            --version) from=$releases/download/v${2#v} ;;
            --to) to=$2 ;;
            --from) from=${2%/} ;;
            *) fail "\`$1\` is not known: there are --version, --to, and --from" ;;
        esac
        shift 2
    done

    [ "$(uname -s)" = Linux ] || fail "there is only an Asterion for Linux"
    case "$(uname -m)" in
        x86_64 | amd64) name=asterion-linux-x64 ;;
        aarch64 | arm64) name=asterion-linux-arm64 ;;
        *) fail "there is no Asterion for the processor $(uname -m)" ;;
    esac

    # The work is done inside the folder, so that each file gets to its place in one step.
    mkdir -p "$to"
    to=$(cd "$to" && pwd)
    work=$(mktemp -d "$to/.asterion-install.XXXXXX")
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM
    cd "$work"

    download "$from" SHA256SUMS
    download "$from" "$name.tar.gz"
    grep "  $name.tar.gz\$" SHA256SUMS >wanted || fail "SHA256SUMS has no line for $name.tar.gz"
    sha256sum -c wanted >/dev/null 2>&1 || fail "the checksum of $name.tar.gz is wrong, so nothing was installed"
    tar -xzf "$name.tar.gz"
    version=$("$name/asterion" --version) || fail "this \`asterion\` does not run here, so nothing was installed"

    mv -f "$name"/asterion-start* "$name/asterion" "$to/"
    # A link counts also if what it leads to is not there now.
    if { [ -e "$to/ast" ] || [ -L "$to/ast" ]; } && [ "$(readlink "$to/ast")" != asterion ]; then
        echo "$to/ast is another program and was left as it is, so there is no short name"
    else
        mv -f "$name/ast" "$to/"
    fi
    echo "installed $version in $to"

    found=$(command -v asterion || true)
    if [ -z "$found" ]; then
        echo "$to is not in PATH. Add this line to the file that your shell reads at its start, such as ~/.profile:"
        echo "    export PATH=\"$to:\$PATH\""
    elif [ "$found" != "$to/asterion" ]; then
        echo "\`asterion\` still starts $found, which comes before $to in PATH"
    fi
}

main "$@"
