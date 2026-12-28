#!/bin/sh
# Rebuild and compare the native examples in both Verum profiles.
set -eu
cd "$(dirname "$0")/.."
compiler=./target/release/verum
cargo build --locked --release -p verum-cli
case "$(uname -m)" in
  arm64|aarch64) arch='arm64|aarch64' ;;
  x86_64) arch='x86_64|x86-64' ;;
  *) echo "Unsupported architecture" >&2; exit 1 ;;
esac

for mode in debug release; do
    set --
    if [ "$mode" = release ]; then set -- --release; fi
    out=target/verum/phase6/$mode
    mkdir -p "$out"
    for example in hello_world fibonacci loops values modules stdlib async indexed; do
        src=examples/$example/main.vrm
        app=$out/$example
        "$compiler" run --max-steps 10000 "$src" >"$app.expected"
        "$compiler" emit-llvm "$@" "$src" >"$app.ll"
        "$compiler" build "$@" "$src" -o "$app"
        info=$(file "$app")
        printf '%s\n' "$info"
        printf '%s\n' "$info" | grep -Eiq "$arch"
        case "$(uname -s)" in
          Darwin) otool -L "$app" >"$app.libs" ;;
          Linux) readelf -d "$app" >"$app.libs" ;;
        esac
        if grep -Ei 'libLLVM|libverum|libstd-' "$app.libs"; then
            echo "Unexpected dependency" >&2
            exit 1
        fi
        env -i "$app" >"$app.actual"
        cmp "$app.expected" "$app.actual"
        cat "$app.actual"
        wc -c "$app"
    done
    for example in overflow divide_by_zero bounds; do
        src=tests/runtime/$example.vrm
        app=$out/$example
        case "$example" in
            overflow) code=E0301 ;;
            bounds) code=E0306 ;;
            divide_by_zero) code=E0302 ;;
        esac
        "$compiler" build "$@" "$src" -o "$app"
        rc=0
        "$compiler" run "$src" >"$app.expected" 2>"$app.oracle" || rc=$?
        test "$rc" = 1
        rc=0
        env -i "$app" >"$app.actual" 2>"$app.err" || rc=$?
        test "$rc" = 1
        cmp "$app.expected" "$app.actual"
        grep -q "$code" "$app.oracle"
        cat "$app.actual"
        grep "$code" "$app.err"
    done
done
