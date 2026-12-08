#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release --target-dir target -p prism-cli
# The benchmark reads stable English device diagnostics alongside JSON results.
export PRISM_LANG=en
exec python3 -B scripts/bench_competitors.py "$@"
