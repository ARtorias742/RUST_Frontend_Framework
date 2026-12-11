#!/usr/bin/env bash
# Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
# SPDX-License-Identifier: AGPL-3.0-or-later

# Run one cargo-fuzz target for a fixed time.
# Usage: scripts/fuzz.sh [target] [seconds]
# Requires: nightly + cargo-fuzz.
set -euo pipefail
TARGET="${1:-sanitize}"
SECONDS_RUN="${2:-60}"
cd "$(dirname "$0")/../fuzz"
cargo fuzz run "$TARGET" -- -max_total_time="$SECONDS_RUN"
