#!/bin/sh
# ask.sh <url>: the same as `ask.mjs` with curl. Both requests of a line are of one run, so they use one connection.
while read -r path method size; do
    line="$path $method $size"
    case $method in
    HEAD) set -- --head ;;
    POST) head -c "$size" /dev/zero | tr '\0' A >/tmp/body && set -- --data-binary @/tmp/body ;;
    *) set -- ;;
    esac
    both=$(curl --silent --location --max-time 20 "$@" --output /dev/null --write-out '%{exitcode} %{http_code} %{size_download}\n' "$URL$path" \
        --next --silent --max-time 20 --output /dev/null --write-out '%{exitcode} %{http_code} %{size_download}\n' "$URL/hello")
    first=$(echo "$both" | head -n 1)
    second=$(echo "$both" | tail -n 1)
    case $first in "0 "*) first=${first#0 } ;; *) first="broken off" ;; esac
    echo "$line: $first, then ${second#0 }"
done
