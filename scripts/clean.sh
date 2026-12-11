#!/bin/sh
# Reclaim disk from debug build artifacts (Phase 8 of the workspace
# cleanup: a long-lived checkout's target/debug + incremental caches
# can quietly grow to 10+ GB, i.e. >90% of a small devcontainer disk).
#
# Keeps release/wasm artifacts. Next `cargo test/build` rebuilds what
# it needs. For a full wipe use `cargo clean` instead.
set -eu
cd "$(dirname "$0")/.."

du -sh target 2>/dev/null || true
rm -rf target/debug \
       target/wasm32-unknown-unknown/debug \
       target/tmp
echo "--- after ---"
du -sh target 2>/dev/null || true
df -h . | tail -1
