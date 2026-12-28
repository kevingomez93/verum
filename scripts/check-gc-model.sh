#!/bin/sh
set -eu
cd "$(dirname "$0")/../proofs/gc"
lean=${LEAN:-lean}
"$lean" --version | grep 'version 4.19.0,'
if grep -Enw 'sorry|admit|axiom|unsafe|partial|native_decide' Collector.lean; then exit 1; fi
"$lean" -DwarningAsError=true Collector.lean
