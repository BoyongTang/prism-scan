#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked --release --target-dir target -p prism-cli
exec python3 -B scripts/bench_competitors.py "$@"
