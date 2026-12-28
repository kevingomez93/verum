#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
for profile in debug release; do
    set --
    if [ "$profile" = release ]; then set -- --release; fi
    app="$dir/$profile"
    ./target/debug/verum build "$@" --proof examples/certificate/main.vrm -o "$app"
    ./target/debug/verum verify-certificate "$app.vproof"
    ./target/release/verum verify-certificate "$app.vproof"
    test "$("$app")" = '42 21'
    printf x >>"$app"
    if ./target/debug/verum verify-certificate "$app.vproof"; then exit 1; fi
done
