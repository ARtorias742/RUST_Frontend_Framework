// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 8 gate: deferred (multi-pass) streaming SSR for Suspense.
//!
//! Shell carries fallbacks in `ferrum-seg-N` segments; once a boundary
//! resolves, a patch chunk (`<template>` + inline script) swaps the
//! resolved HTML into that position. Segments resolve out of order,
//! nested boundaries announce when their ancestor resolves, and
//! `ferrum_data::use_query_suspend` drives a real suspend -> resolve
//! cycle across passes (the `Client` cache is the cross-pass state).

use ferrum_core::{component, hooks::suspend, rsx, VNode};
use ferrum_ssr::{render_deferred, DeferredStream};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

// Thread-local ready flags (NOT statics): tests in this binary run on
// parallel threads, and shared atomics made the nested-boundary tests
// race each other (a shell pass could observe the other test's flag).
// SSR rendering is synchronous on the calling thread, so thread-locals
// isolate each test exactly.
thread_local! {
    static READY_A: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static READY_B: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static OUTER_READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static INNER_READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn ready_a() -> bool {
    READY_A.with(|c| c.get())
}
fn ready_b() -> bool {
    READY_B.with(|c| c.get())
}
fn outer_ready() -> bool {
    OUTER_READY.with(|c| c.get())
}
fn inner_ready() -> bool {
    INNER_READY.with(|c| c.get())
}
fn set_ready_a(v: bool) {
    READY_A.with(|c| c.set(v));
}
fn set_ready_b(v: bool) {
    READY_B.with(|c| c.set(v));
}
fn set_outer_ready(v: bool) {
    OUTER_READY.with(|c| c.set(v));
}
fn set_inner_ready(v: bool) {
    INNER_READY.with(|c| c.set(v));
}

#[component]
fn NeedsA() -> VNode {
    if ready_a() {
        rsx! { p { "a-ready" } }
    } else {
        suspend();
        VNode::Empty
    }
}

#[component]
fn NeedsB() -> VNode {
    if ready_b() {
        rsx! { p { "b-ready" } }
    } else {
        suspend();
        VNode::Empty
    }
}

#[component]
fn InnerBody() -> VNode {
    if inner_ready() {
        rsx! { p { "inner-ready" } }
    } else {
        suspend();
        VNode::Empty
    }
}

#[component]
fn OuterBody() -> VNode {
    if outer_ready() {
        rsx! {
            Suspense { fallback: rsx! { p { "inner-loading" } } } {
                InnerBody {}
            }
        }
    } else {
        suspend();
        VNode::Empty
    }
}

/// Queue executor + drain, mirroring the ferrum-data test pattern:
/// futures are queued during a render pass and run between passes.
type TaskQueue = Rc<RefCell<VecDeque<Pin<Box<dyn Future<Output = ()>>>>>>;

struct QueueExecutor {
    queue: TaskQueue,
}

struct NoopWake;
impl Wake for NoopWake {
    fn wake(self: Arc<Self>) {}
}

fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::from(Arc::new(NoopWake));
    let mut cx = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

#[test]
fn non_suspending_tree_is_complete_after_shell() {
    set_ready_a(true);
    let mut stream = DeferredStream::new(|| {
        rsx! {
            Suspense { fallback: rsx! { p { "loading" } } } {
                NeedsA {}
            }
        }
    });
    let shell = stream.shell();
    assert!(shell.contains("a-ready"), "{shell}");
    assert!(!shell.contains("ferrum-seg-"), "{shell}");
    assert!(stream.is_complete());
    assert_eq!(stream.pending_count(), 0);
    assert!(stream.next_patch().is_none());
    set_ready_a(false);
}

#[test]
fn shell_carries_fallback_then_patch_swaps_resolved_content() {
    set_ready_a(false);
    let mut stream = DeferredStream::new(|| {
        rsx! {
            div {
                Suspense { fallback: rsx! { p { "a-loading" } } } {
                    NeedsA {}
                }
            }
        }
    });
    let shell = stream.shell();
    assert!(
        shell.contains("<div id=\"ferrum-seg-0\"><p>a-loading</p></div>"),
        "{shell}"
    );
    assert!(!shell.contains("a-ready"), "{shell}");
    assert_eq!(stream.pending_count(), 1);
    assert!(!stream.is_complete());

    // No resolution yet: no patch, still pending.
    assert!(stream.next_patch().is_none());
    assert_eq!(stream.pending_count(), 1);

    set_ready_a(true);
    let patch = stream.next_patch().expect("resolved patch");
    assert!(
        patch.contains("<template id=\"ferrum-resolved-0\"><p>a-ready</p></template>"),
        "{patch}"
    );
    assert!(patch.contains("ferrum-seg-0"), "{patch}");
    assert!(patch.contains("replaceWith"), "{patch}");
    assert_eq!(stream.pending_count(), 0);
    assert!(stream.is_complete());
    assert!(stream.next_patch().is_none());

    set_ready_a(false);
}

#[test]
fn segments_resolve_out_of_order() {
    set_ready_a(false);
    set_ready_b(false);
    let mut stream = DeferredStream::new(|| {
        rsx! {
            div {
                Suspense { fallback: rsx! { p { "a-loading" } } } {
                    NeedsA {}
                }
                Suspense { fallback: rsx! { p { "b-loading" } } } {
                    NeedsB {}
                }
            }
        }
    });
    let shell = stream.shell();
    assert!(shell.contains("ferrum-seg-0"), "{shell}");
    assert!(shell.contains("ferrum-seg-1"), "{shell}");
    assert_eq!(stream.pending_count(), 2);

    // B (second segment) resolves first.
    set_ready_b(true);
    let patch = stream.next_patch().expect("b patch");
    assert!(patch.contains("ferrum-resolved-1"), "{patch}");
    assert!(patch.contains("b-ready"), "{patch}");
    assert!(!patch.contains("a-ready"), "{patch}");
    assert_eq!(stream.pending_count(), 1);
    assert!(!stream.is_complete());

    set_ready_a(true);
    let patch = stream.next_patch().expect("a patch");
    assert!(patch.contains("ferrum-resolved-0"), "{patch}");
    assert!(patch.contains("a-ready"), "{patch}");
    assert!(stream.is_complete());

    set_ready_a(false);
    set_ready_b(false);
}

#[test]
fn nested_boundary_announces_when_ancestor_resolves() {
    set_outer_ready(false);
    set_inner_ready(false);
    let mut stream = DeferredStream::new(|| {
        rsx! {
            Suspense { fallback: rsx! { p { "outer-loading" } } } {
                OuterBody {}
            }
        }
    });
    let shell = stream.shell();
    assert!(shell.contains("outer-loading"), "{shell}");
    assert!(!shell.contains("inner"), "{shell}");
    // Inner segment is nested-discarded in the shell: one pending.
    assert_eq!(stream.pending_count(), 1);

    // Inner ready while outer still suspended: outer patch not ready,
    // and the resolved inner content must not leak into the shell.
    set_inner_ready(true);
    assert!(stream.next_patch().is_none());
    assert_eq!(stream.pending_count(), 1);

    // Outer resolves: its patch carries the (already resolved) inner
    // content inline — no second patch needed.
    set_outer_ready(true);
    let patch = stream.next_patch().expect("outer patch");
    assert!(patch.contains("ferrum-resolved-0"), "{patch}");
    assert!(patch.contains("inner-ready"), "{patch}");
    assert!(stream.is_complete());

    set_outer_ready(false);
    set_inner_ready(false);
}

#[test]
fn nested_boundary_patches_after_ancestor_when_it_resolves_later() {
    set_outer_ready(false);
    set_inner_ready(false);
    let mut stream = DeferredStream::new(|| {
        rsx! {
            Suspense { fallback: rsx! { p { "outer-loading" } } } {
                OuterBody {}
            }
        }
    });
    let _shell = stream.shell();

    set_outer_ready(true);
    let patch = stream.next_patch().expect("outer patch");
    // Outer resolved HTML carries the inner fallback segment.
    assert!(patch.contains("ferrum-seg-1"), "{patch}");
    assert!(patch.contains("inner-loading"), "{patch}");
    assert_eq!(stream.pending_count(), 1, "inner now announced");
    assert!(!stream.is_complete());

    set_inner_ready(true);
    let patch = stream.next_patch().expect("inner patch");
    assert!(patch.contains("ferrum-resolved-1"), "{patch}");
    assert!(patch.contains("inner-ready"), "{patch}");
    assert!(stream.is_complete());

    set_outer_ready(false);
    set_inner_ready(false);
}

#[test]
fn finish_with_pumps_until_complete() {
    set_outer_ready(false);
    set_inner_ready(false);
    let calls = Rc::new(RefCell::new(0u32));
    let calls2 = calls.clone();
    let out = render_deferred(
        || {
            rsx! {
                Suspense { fallback: rsx! { p { "outer-loading" } } } {
                    OuterBody {}
                }
            }
        },
        move || {
            let mut n = calls2.borrow_mut();
            *n += 1;
            match *n {
                1 => set_outer_ready(true),
                2 => set_inner_ready(true),
                _ => return false,
            }
            true
        },
        8,
    );
    assert!(out.contains("outer-loading"), "{out}");
    assert!(out.contains("ferrum-seg-0"), "{out}");
    assert!(out.contains("inner-ready"), "{out}");
    assert!(out.contains("ferrum-resolved-1"), "{out}");

    set_outer_ready(false);
    set_inner_ready(false);
}

#[test]
fn finish_with_stops_when_pump_has_no_work() {
    set_ready_a(false);
    let mut stream = DeferredStream::new(|| {
        rsx! {
            Suspense { fallback: rsx! { p { "a-loading" } } } {
                NeedsA {}
            }
        }
    });
    let _shell = stream.shell();
    let patches = stream.finish_with(|| false, 4);
    assert!(patches.is_empty());
    assert!(!stream.is_complete());
    set_ready_a(false);
}

#[test]
fn deferred_stream_drives_use_query_suspend_across_passes() {
    use ferrum_data::{use_query_suspend, Client, Executor};

    #[component]
    fn User(client: Rc<Client>) -> VNode {
        match use_query_suspend(client, "user", || async {
            Ok::<String, String>("Ada".to_string())
        }) {
            Some(name) => rsx! { p { "user:{name}" } },
            None => VNode::Empty,
        }
    }

    let exec = QueueExecutor {
        queue: Rc::new(RefCell::new(VecDeque::new())),
    };
    let queue = exec.queue.clone();
    let executor: Executor = Rc::new(move |fut| queue.borrow_mut().push_back(fut));
    let client = Client::new(executor);

    let mut stream = DeferredStream::new({
        let client = client.clone();
        move || {
            rsx! {
                Suspense { fallback: rsx! { p { "loading-user" } } } {
                    User { client: client.clone() }
                }
            }
        }
    });
    let shell = stream.shell();
    assert!(shell.contains("loading-user"), "{shell}");
    assert_eq!(stream.pending_count(), 1);

    // Exactly one fetch was queued by the shell pass; drain it (the
    // pump between passes), then the next pass reads the cache.
    assert_eq!(exec.queue.borrow().len(), 1);
    while let Some(mut fut) = exec.queue.borrow_mut().pop_front() {
        block_on(&mut fut);
    }
    let patch = stream.next_patch().expect("query patch");
    assert!(patch.contains("user:Ada"), "{patch}");
    assert!(stream.is_complete());
}

#[test]
#[should_panic(expected = "shell called twice")]
fn shell_twice_panics() {
    let mut stream = DeferredStream::new(|| rsx! { p { "x" } });
    let _ = stream.shell();
    let _ = stream.shell();
}
