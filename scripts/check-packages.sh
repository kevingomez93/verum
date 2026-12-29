#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
root=$PWD
cli=$root/target/debug/verum
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
mkdir -p "$scratch/app/tests" "$scratch/arithmetic"
cp examples/packages/Verum.toml "$scratch/"
cp examples/packages/app/Verum.toml examples/packages/app/Verum.lock examples/packages/app/main.vrm "$scratch/app/"
cp examples/packages/app/tests/smoke.vrm "$scratch/app/tests/"
cp examples/packages/arithmetic/Verum.toml examples/packages/arithmetic/lib.vrm "$scratch/arithmetic/"
cd "$scratch"
"$cli" build
"$cli" test
cd app
"$cli" build
"$cli" build | grep '^Cached '
"$cli" run | grep '^42$'
printf '\n' >> ../arithmetic/lib.vrm
if "$cli" run; then
    echo "expected stale lock rejection" >&2
    exit 1
fi
"$cli" update
"$cli" run | grep '^42$'
"$cli" build | grep '^Cached '
