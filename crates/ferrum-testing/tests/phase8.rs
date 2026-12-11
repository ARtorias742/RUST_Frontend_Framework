// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 8 gate: timed presence (`TransitionTimed`) with an injected
//! scheduler — exit stays mounted for `exit_ms`, re-enter cancels the
//! pending removal. (Deferred SSR streaming is gated in
//! `ferrum-ssr/tests/phase8.rs`; native parity in
//! `ferrum-native/tests/phase8.rs`.)

use ferrum_components::{ExitScheduler, TransitionTimed};
use ferrum_core::rsx;
use ferrum_testing::TestRenderer;
use std::cell::RefCell;
use std::rc::Rc;

type TimerQueue = Rc<RefCell<Vec<(u64, Rc<dyn Fn()>)>>>;

#[derive(Clone)]
struct ManualTimers {
    timers: TimerQueue,
}

impl ManualTimers {
    fn new() -> Self {
        ManualTimers {
            timers: Rc::new(RefCell::new(Vec::new())),
        }
    }
    fn scheduler(&self) -> ExitScheduler {
        let timers = self.timers.clone();
        Rc::new(move |ms, cb| timers.borrow_mut().push((ms, cb)))
    }
    fn pending(&self) -> usize {
        self.timers.borrow().len()
    }
    fn next_ms(&self) -> u64 {
        self.timers.borrow()[0].0
    }
    fn fire_next(&self) {
        let (_, cb) = self.timers.borrow_mut().remove(0);
        cb();
    }
}

struct Harness {
    r: TestRenderer,
    show: Rc<RefCell<bool>>,
    timers: ManualTimers,
}

fn harness(initial: bool, exit_ms: u64) -> Harness {
    let show = Rc::new(RefCell::new(initial));
    let timers = ManualTimers::new();
    let s = show.clone();
    let schedule = timers.scheduler();
    let r = TestRenderer::new();
    r.render(move || {
        rsx! {
            TransitionTimed {
                show: *s.borrow(),
                enter_class: "enter".to_string(),
                exit_class: "exit".to_string(),
                exit_ms: exit_ms,
                schedule: schedule.clone(),
            } {
                p { "hi" }
            }
        }
    });
    Harness { r, show, timers }
}

impl Harness {
    fn set_show(&self, v: bool) {
        *self.show.borrow_mut() = v;
        self.r.re_render();
    }
}

#[test]
fn timed_exit_keeps_subtree_until_timer_fires() {
    let h = harness(true, 250);
    assert!(h.r.html().contains("hi"), "{}", h.r.html());
    assert!(h.r.html().contains("enter"), "{}", h.r.html());
    assert_eq!(h.timers.pending(), 0);

    h.set_show(false);
    // Exit phase: still mounted, exit class, one timer queued.
    assert!(h.r.html().contains("hi"), "exit pending: {}", h.r.html());
    assert!(h.r.html().contains("exit"), "exit class: {}", h.r.html());
    assert_eq!(h.timers.pending(), 1);
    assert_eq!(h.timers.next_ms(), 250);

    h.timers.fire_next();
    assert!(
        !h.r.html().contains("hi"),
        "removed after timer: {}",
        h.r.html()
    );
}

#[test]
fn reenter_cancels_pending_exit() {
    let h = harness(true, 100);
    h.set_show(false);
    assert!(h.r.html().contains("exit"), "{}", h.r.html());
    assert_eq!(h.timers.pending(), 1);

    h.set_show(true);
    assert!(h.r.html().contains("hi"), "{}", h.r.html());
    assert!(h.r.html().contains("enter"), "{}", h.r.html());

    // The stale timer fires: generation mismatch must make it a no-op.
    h.timers.fire_next();
    assert!(
        h.r.html().contains("hi"),
        "stale timer removed node: {}",
        h.r.html()
    );
    assert!(h.r.html().contains("enter"), "{}", h.r.html());
}

#[test]
fn initially_hidden_never_schedules() {
    let h = harness(false, 100);
    assert!(!h.r.html().contains("hi"), "{}", h.r.html());
    assert_eq!(h.timers.pending(), 0);

    h.set_show(true);
    assert!(h.r.html().contains("hi"), "{}", h.r.html());
    assert_eq!(h.timers.pending(), 0);
}

#[test]
fn zero_ms_exit_still_waits_for_the_timer_tick() {
    let h = harness(true, 0);
    h.set_show(false);
    assert!(h.r.html().contains("hi"), "{}", h.r.html());
    assert!(h.r.html().contains("exit"), "{}", h.r.html());
    assert_eq!(h.timers.pending(), 1);
    assert_eq!(h.timers.next_ms(), 0);

    h.timers.fire_next();
    assert!(!h.r.html().contains("hi"), "{}", h.r.html());
}

#[test]
fn second_hide_after_completed_exit_schedules_again() {
    let h = harness(true, 50);
    h.set_show(false);
    h.timers.fire_next();
    assert!(!h.r.html().contains("hi"), "{}", h.r.html());

    h.set_show(true);
    assert!(h.r.html().contains("hi"), "{}", h.r.html());
    h.set_show(false);
    assert!(h.r.html().contains("exit"), "{}", h.r.html());
    assert_eq!(h.timers.pending(), 1);
    h.timers.fire_next();
    assert!(!h.r.html().contains("hi"), "{}", h.r.html());
}
