#!/usr/bin/env bash
# Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
# SPDX-License-Identifier: AGPL-3.0-or-later

# Run the browser (wasm-bindgen-test) suite headlessly.
# Requires: wasm-pack, Chrome and/or Firefox.
set -euo pipefail
if ! command -v wasm-pack >/dev/null; then
  echo "error: wasm-pack is required (cargo install wasm-pack)" >&2
  exit 1
fi
rustup target add wasm32-unknown-unknown
wasm-pack test --headless --chrome --firefox crates/ferrum-web
