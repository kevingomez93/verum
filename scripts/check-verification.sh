#!/bin/sh
# Exercise the installed solver, CLI gates and independent SMT-LIB replay.
set -eu
cd "$(dirname "$0")/.."
z3 -version
cargo build --locked --release -p verum-cli
v=./target/release/verum
out=target/verum/phase7
mkdir -p "$out"
for src in tests/verification_pass/*.vrm examples/verified_arithmetic/main.vrm; do
    "$v" verify "$src"
    "$v" emit-smt "$src" >"$out/goals.smt2"
    z3 "$out/goals.smt2" >"$out/results"
    test "$(grep -c '^unsat$' "$out/results")" = "$(grep -c '^(check-sat)' "$out/goals.smt2")"
    if grep -v '^unsat$' "$out/results"; then exit 1; fi
done
for src in tests/verification_fail/*.vrm tests/runtime/bounds.vrm; do
    rc=0
    "$v" verify "$src" >"$out/stdout" 2>"$out/stderr" || rc=$?
    test "$rc" = 1
    test ! -s "$out/stdout"
    case "$src" in
        */unsupported.vrm) grep 'Unsupported' "$out/stderr" ;;
        *) grep 'Disproven' "$out/stderr" ;;
    esac
done
"$v" emit-smt tests/verification_fail/positive.vrm >"$out/invalid.smt2"
test "$(z3 "$out/invalid.smt2")" = sat
src=examples/verified_arithmetic/main.vrm
"$v" run "$src" >"$out/expected"
test "$(cat "$out/expected")" = '42 5'
for profile in debug release; do
    set --
    if [ "$profile" = release ]; then set -- --release; fi
    "$v" emit-llvm "$@" "$src" >"$out/$profile.ll"
    "$v" build "$@" "$src" -o "$out/$profile"
    env -i "$out/$profile" >"$out/actual"
    cmp "$out/expected" "$out/actual"
    cat "$out/actual"
done
