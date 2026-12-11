#!/usr/bin/env bash
# Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
# SPDX-License-Identifier: AGPL-3.0-or-later

# Generate a CycloneDX SBOM for the workspace (1.0 release gate).
set -euo pipefail
VERSION="${1:-0.1.0}"
cargo run -q -p ferrum-cli -- release --version "$VERSION" --sbom-only
