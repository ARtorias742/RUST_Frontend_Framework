// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Signals prototype benchmark: propagation cost with no vdom involved.
//!
//! Run with `cargo bench -p ferrum-bench --bench signals`.
//! Compare against `reconcile` (hooks + vdom, 1,000 keyed children).
//! Numbers are recorded in `docs/SIGNALS_BENCHMARK.md` — do not quote
//! them from memory; re-run and update the doc.

use ferrum_signals::{create_effect, create_memo, create_signal};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

fn main() {
    // 1) Counter: one signal -> one effect, 10,000 sets.
    {
        let (count, set_count) = create_signal(0i64);
        let runs = Rc::new(Cell::new(0i64));
        let r = runs.clone();
        let _h = create_effect(move || {
            r.set(r.get() + 1);
            let _ = *count.get();
            None
        });
        let start = Instant::now();
        for i in 1..=10_000 {
            set_count.set(i);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        println!(
            "signals counter: 10,000 sets + effect runs in {ms:.2} ms ({:.1} us/set, {} runs)",
            ms * 1000.0 / 10_000.0,
            runs.get()
        );
        assert_eq!(runs.get(), 10_001);
    }

    // 2) Fan-out: 1,000 signals, each with its own effect; set every signal.
    //    This is the closest analogue to "update 1,000 nodes": each effect
    //    stands in for one DOM text-node update.
    {
        let mut writers = Vec::new();
        let runs = Rc::new(Cell::new(0i64));
        let mut handles = Vec::new();
        for _ in 0..1_000 {
            let (read, write) = create_signal(0i64);
            writers.push(write);
            let r = runs.clone();
            handles.push(create_effect(move || {
                r.set(r.get() + 1);
                let _ = *read.get();
                None
            }));
        }
        let start = Instant::now();
        for (i, w) in writers.iter().enumerate() {
            w.set(i as i64 + 1);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        println!("signals fan-out: 1,000 signals set (1 effect each) in {ms:.3} ms");
        assert_eq!(runs.get(), 2_000); // initial run + one update each
        assert!(ms < 16.6, "signals fan-out budget exceeded: {ms:.3} ms");
        drop(handles);
    }

    // 3) Memo chain: derived value read after each set (forces recompute).
    {
        let (count, set_count) = create_signal(0i64);
        let doubled = create_memo(move || *count.get() * 2);
        let start = Instant::now();
        let mut acc = 0i64;
        for i in 1..=10_000i64 {
            set_count.set(i);
            acc += *doubled.get();
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        println!(
            "signals memo: 10,000 sets + memo reads in {ms:.2} ms ({:.1} us/set, acc={acc})",
            ms * 1000.0 / 10_000.0
        );
        assert_eq!(acc, 100_010_000);
    }

    // 4) Todo-like list: one signal holds Vec<String>; an effect "renders"
    //    the joined text. Re-setting the whole vec is the anti-pattern
    //    signals are meant to replace with per-item signals, so also
    //    measure per-item updates.
    {
        let items: Vec<_> = (0..1_000).map(|i| create_signal(i.to_string())).collect();
        let renders = Rc::new(Cell::new(0usize));
        let rc = renders.clone();
        let reads: Vec<_> = items.iter().map(|(r, _)| r.clone()).collect();
        let _h = create_effect(move || {
            rc.set(rc.get() + 1);
            let mut s = String::new();
            for r in &reads {
                s.push_str(r.get());
            }
            std::hint::black_box(s.len());
            None
        });
        let start = Instant::now();
        for (i, (_, w)) in items.iter().enumerate() {
            if i % 100 == 0 {
                w.set(format!("x{i}"));
            }
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0;
        println!(
            "signals list: 10 per-item sets in 1,000-item list, effect re-renders {}x, {ms:.3} ms",
            renders.get()
        );
    }
}
