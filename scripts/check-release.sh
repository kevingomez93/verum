#!/bin/sh
# Local release gate. Requires LLVM 20.1, Z3, Lean 4.19, Node and PostgreSQL.
set -eu
cd "$(dirname "$0")/.."
export CARGO_NET_OFFLINE=true
export LEAN="${LEAN:-$PWD/target/lean419/bin/lean}"
./scripts/check.sh
cargo test --workspace --release --frozen
./scripts/check-native.sh
./scripts/check-http.py
./scripts/check-verification.sh
./scripts/check-certificates.sh
./scripts/check-packages.sh
./scripts/check-gc-model.sh
./scripts/check-indices.sh
./scripts/check-ide.py
node --test editors/vscode/test/*.test.js
node --check editors/vscode/extension.js
./scripts/check-reference-apps.py
./scripts/check-reference-apps.py --profile debug
./scripts/check-reference-apps.py --profile release
VERUM_GC_STRESS=1 ./target/debug/verum run examples/gc/main.vrm
VERUM_GC_STRESS=1 ./target/debug/verum run examples/async/main.vrm
