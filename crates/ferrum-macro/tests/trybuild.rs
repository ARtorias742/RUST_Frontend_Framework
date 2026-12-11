// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 7: exact compile-error snapshots for rsx! misuse (trybuild).
//! Re-bless with TRYBUILD=overwrite after intentional macro-diagnostic
//! changes; snapshots pin our syn::Error messages (stable across rustc).

#[test]
fn ui_compile_failures() {
    let t = trybuild::TestCases::new();
    t.compile_fail("tests/ui/*.rs");
}
