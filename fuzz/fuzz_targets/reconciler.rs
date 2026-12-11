// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Fuzz keyed reconciliation: arbitrary key sequences must not panic and must
//! produce a plan covering every new child.
#![no_main]

use ferrum_core::Key;
use ferrum_reconciler::plan_children;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let keys: Vec<Option<Key>> = data
        .iter()
        .map(|b| if *b % 3 == 0 { None } else { Some(Key(*b as u64)) })
        .collect();
    let plan = plan_children(&keys, &keys);
    assert_eq!(plan.ops.len(), keys.len());
    // Duplicate keys may remove earlier duplicates; that is valid.

    // Reversed input must still produce one op per new child (duplicates may
    // mount fresh; that is correct).
    let mut reversed = keys.clone();
    reversed.reverse();
    let plan = plan_children(&keys, &reversed);
    assert_eq!(plan.ops.len(), reversed.len());
});