#!/usr/bin/env bash
# Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
# SPDX-License-Identifier: AGPL-3.0-or-later

# Install the Ferrum CLI from source (until 0.1 is on crates.io).
# Usage: scripts/install.sh [git-url]
set -euo pipefail
REPO="${1:-${FERRUM_REPO:-https://github.com/ferrum-rs/ferrum}}"
echo "installing ferrum CLI from $REPO"
cargo install --git "$REPO" --bin ferrum --locked
