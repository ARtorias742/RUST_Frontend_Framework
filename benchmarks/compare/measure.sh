#!/usr/bin/env bash
# Phase 2 size gate: build the tracked Ferrum apps, gzip-measure the raw
# cargo cdylib output, and fail if any artifact exceeds budgets.json.
#
# Usage: benchmarks/compare/measure.sh [--no-build]
#   --no-build   measure existing artifacts in target/ only
#
# This is the metric CI gates on. wasm-opt -Oz numbers are recorded in
# SIZES.md for information; they are not the gate (CI has no wasm-opt).
set -euo pipefail
cd "$(dirname "$0")/../.."

BUILD=1
[ "${1:-}" = "--no-build" ] && BUILD=0

if [ "$BUILD" = 1 ]; then
  # Build separately: a single multi-package cargo invocation unifies
  # web-sys features across members, inflating every artifact.
  for p in example-hello-web example-counter-web example-todo example-showcase example-signals-counter-web; do
    cargo build --release --target wasm32-unknown-unknown -p "$p"
  done
fi

python3 - <<'PY'
import json, os, subprocess, sys
budgets = json.load(open("benchmarks/compare/budgets.json"))
budgets = {k: v for k, v in budgets.items() if not k.startswith("_")}
base = "target/wasm32-unknown-unknown/release"
fail = False
print(f"{'artifact':38} {'gzip bytes':>12} {'budget':>10}  status")
for name, budget in budgets.items():
    path = os.path.join(base, name)
    if not os.path.exists(path):
        print(f"{name:38} MISSING")
        fail = True
        continue
    size = len(subprocess.check_output(["gzip", "-c", path]))
    status = "OK" if size <= budget else "OVER BUDGET"
    if size > budget:
        fail = True
    print(f"{name:38} {size:12,} {budget:10,}  {status}")
sys.exit(1 if fail else 0)
PY
