#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
if [ ! -x target/debug/trustlens ]; then
  cargo build --workspace >/dev/null
fi
exec python3 tests/sandbox/leak_test.py
