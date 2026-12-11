// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Signals counter (native): the reactive core with no view layer.
//!
//! Run with: `cargo run -p example-signals-counter`
//! Compare with `examples/shared` (hooks counter): no hook-order rules,
//! no dependency arrays, no re-render of a component tree — effects run
//! exactly when a signal they read changes.

use ferrum_signals::{create_effect, create_memo, create_signal};

fn main() {
    let (count, set_count) = create_signal(0i32);
    let count2 = count.clone();
    let doubled = create_memo(move || *count2.get() * 2);

    // Runs once now, then only when `doubled` changes. (Reading both the
    // source signal and a derived memo in one effect can glitch in this
    // prototype — see docs/SIGNALS_BENCHMARK.md, "Known glitches".)
    let _handle = create_effect(move || {
        println!("count={} doubled={}", doubled.get() / 2, doubled.get());
        None
    });

    for _ in 0..3 {
        set_count.update(|c| c + 1);
    }
    assert_eq!(*count.get(), 3);
}
