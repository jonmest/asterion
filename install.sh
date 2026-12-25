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
# anywhere else. To remove Asterion, delete these files: `asterion`, `asterion-start*`, and `ast`.
# What `asterion` keeps while it is used is in `~/.cache/asterion`.
#
# It needs `curl` or `wget`, `tar`, and `gzip`.
set -eu

releases=https://github.com/jonmest/asterion/releases

fail() {
    echo "install.sh: $1" >&2
    exit 1
}

usage() {
    cat <<END
Installs Asterion, or updates it.

  sh install.sh [--version <version>] [--to <folder>] [--from <url>]

  --version  which version, such as 0.1.0. The newest one if this is left out
  --to       the folder for the programs, which is ~/.local/bin if this is left out
  --from     where the files of a release are, for a copy of them that is not on GitHub
END
}

is_there() {
    command -v "$1" >/dev/null 2>&1
}

# Many systems have only one of the two. `wget` says little if it is quiet and much if it is not, so its
# last lines are shown when it fails.
download() {
    if is_there curl; then
        curl -fsSL --proto-redir =https -o "$2" "$1/$2" && return
    else
        wget -O "$2" "$1/$2" 2>messages && return
        tail -n 3 messages >&2
    fi
    fail "$1/$2 could not be downloaded, so nothing was installed"
}

# Everything is in a function, so that a part of this file does nothing if the download of it stops.
main() {
    # With it, `cd` can go to a folder of the same name elsewhere.
    unset CDPATH
    from=$releases/latest/download
    to=${HOME:+$HOME/.local/bin}
    while [ $# -gt 0 ]; do
        case "$1" in -h | --help) usage && return ;; esac
        [ $# -ge 2 ] || fail "\`$1\` is not known or has no value"
        case "$1" in
            --version) from=$releases/download/v${2#v} ;;
            --to) to=$2 ;;
            --from) from=${2%/} ;;
            *) fail "\`$1\` is not known: there are --version, --to, and --from" ;;
        esac
        shift 2
    done
    [ -n "$to" ] || fail "there is no HOME, so say with --to where the programs go"

    [ "$(uname -s)" = Linux ] || fail "there is only an Asterion for Linux"
    case "$(uname -m)" in
        x86_64 | amd64) name=asterion-linux-x64 ;;
        aarch64 | arm64) name=asterion-linux-arm64 ;;
        *) fail "there is no Asterion for the processor $(uname -m)" ;;
    esac

    is_there curl || is_there wget || fail "\`curl\` or \`wget\` is needed and was not found"
    for tool in tar gzip sha256sum; do
        is_there "$tool" || fail "\`$tool\` is needed and was not found"
    done

    # The work is done inside the folder, so that each file gets to its place in one step.
    { mkdir -p "$to" && to=$(cd "$to" && pwd) && work=$(mktemp -d "$to/.asterion-install.XXXXXX"); } ||
        fail "nothing can be written into $to: name another folder with --to"
    trap 'rm -rf "$work"' EXIT
    trap 'exit 1' HUP INT TERM
    cd "$work"

    download "$from" SHA256SUMS
    download "$from" "$name.tar.gz"
    grep "  $name.tar.gz\$" SHA256SUMS >wanted || fail "SHA256SUMS has no line for $name.tar.gz"
    sha256sum -c wanted >/dev/null 2>&1 || fail "the checksum of $name.tar.gz is wrong, so nothing was installed"
    tar -xzf "$name.tar.gz" || fail "$name.tar.gz could not be unpacked, so nothing was installed"
    version=$("$name/asterion" --version) || fail "this \`asterion\` does not run here, so nothing was installed"

    # What an older version had, and this one does not, goes away.
    for old in "$to"/asterion-start*; do
        [ -e "$name/${old##*/}" ] || rm -f "$old"
    done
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
    elif ! [ "$found" -ef "$to/asterion" ]; then
        echo "\`asterion\` still starts $found, which comes before $to in PATH"
    fi
}

main "$@"
