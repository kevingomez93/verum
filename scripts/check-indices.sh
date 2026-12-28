#!/bin/sh
set -eu
cd "$(dirname "$0")/../proofs/indices"
lean=${LEAN:-lean}
"$lean" --version | grep 'version 4.19.0,'
if grep -Enw 'sorry|admit|axiom|unsafe|partial|native_decide' Indices.lean; then exit 1; fi
"$lean" -DwarningAsError=true Indices.lean
