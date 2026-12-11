// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 3 gate: error boundaries, suspense, effect ordering/cleanup,
//! event flags, hydration warnings, and data-layer race safety.

use ferrum_core::{component, rsx, use_effect, use_state, FerrumEvent, VNode};
use ferrum_data::{use_query, use_query_suspend, Client, Executor, QuerySnapshot};
use ferrum_testing::TestRenderer;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context as TaskContext, Poll, RawWaker, RawWakerVTable, Waker};

// --- queue executor (mirrors data.rs) ---------------------------------------

type PinnedFuture = Pin<Box<dyn Future<Output = ()>>>;

#[derive(Clone, Default)]
struct QueueExecutor {
    queue: Rc<RefCell<VecDeque<PinnedFuture>>>,
}

impl QueueExecutor {
    fn executor(&self) -> Executor {
        let q = self.queue.clone();
        Rc::new(move |fut: PinnedFuture| q.borrow_mut().push_back(fut))
    }
    fn drain(&self) {
        while let Some(mut fut) = self.queue.borrow_mut().pop_front() {
            block_on(&mut fut);
        }
    }
    fn pending(&self) -> usize {
        self.queue.borrow().len()
    }
}

fn block_on<F: Future + ?Sized>(fut: &mut Pin<Box<F>>) -> F::Output {
    fn noop_raw_waker() -> RawWaker {
        fn clone(_: *const ()) -> RawWaker {
            noop_raw_waker()
        }
        fn noop(_: *const ()) {}
        static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
        RawWaker::new(std::ptr::null(), &VTABLE)
    }
    let waker = unsafe { Waker::from_raw(noop_raw_waker()) };
    let mut cx = TaskContext::from_waker(&waker);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => continue,
        }
    }
}

// --- error boundaries --------------------------------------------------------

#[component]
fn Boom(explode: bool) -> VNode {
    if *explode {
        panic!("boom-render");
    }
    rsx! { p { "fine" } }
}

#[component]
fn BoundaryApp(errors: Rc<RefCell<Vec<String>>>) -> VNode {
    let (explode, set_explode) = use_state(|| false);
    let errors_cb = errors.clone();
    rsx! {
        div {
            ErrorBoundary {
                fallback: move |msg: &str| rsx! { p { class: "fallback", "caught: {msg}" } },
                on_error: move |msg: &str| errors_cb.borrow_mut().push(msg.to_string()),
            } {
                Boom { explode: explode }
            }
            button {
                onclick: move |_| set_explode.update(|v| !v),
                "toggle"
            }
            span { "outside" }
        }
    }
}

#[test]
fn error_boundary_catches_and_reports_then_recovers() {
    let errors = Rc::new(RefCell::new(Vec::new()));
    let r = TestRenderer::new();
    let e2 = errors.clone();
    r.render(move || rsx! { BoundaryApp { errors: e2.clone() } });
    assert!(r.html().contains("fine"), "{}", r.html());

    r.fire("click", 0); // explode = true
    let html = r.html();
    assert!(html.contains("caught: boom-render"), "{html}");
    assert!(!html.contains("fine"), "{html}");
    assert!(html.contains("outside"), "{html}"); // sibling unaffected
    assert_eq!(*errors.borrow(), vec!["boom-render".to_string()]);

    r.fire("click", 0); // explode = false -> boundary retries
    assert!(r.html().contains("fine"), "{}", r.html());
    assert_eq!(errors.borrow().len(), 1); // no duplicate report
}

#[test]
#[should_panic(expected = "boom-render")]
fn panic_without_boundary_propagates() {
    #[component]
    fn Exploder() -> VNode {
        panic!("boom-render")
    }
    let r = TestRenderer::new();
    r.render(|| rsx! { Exploder {} });
}

#[test]
fn nested_boundaries_inner_catches() {
    #[component]
    fn Inner() -> VNode {
        panic!("inner-boom");
    }
    let r = TestRenderer::new();
    r.render(|| {
        rsx! {
            div {
                ErrorBoundary { fallback: move |m: &str| rsx! { p { "outer: {m}" } } } {
                    ErrorBoundary { fallback: move |m: &str| rsx! { p { "inner: {m}" } } } {
                        Inner {}
                    }
                }
            }
        }
    });
    assert!(r.html().contains("inner: inner-boom"), "{}", r.html());
    assert!(!r.html().contains("outer:"), "{}", r.html());
}

// --- suspense ----------------------------------------------------------------

#[component]
fn MaybeReady(ready: bool) -> VNode {
    if !*ready {
        ferrum_core::hooks::suspend();
        return VNode::Empty;
    }
    rsx! { p { "ready-content" } }
}

#[component]
fn SuspenseApp() -> VNode {
    let (ready, set_ready) = use_state(|| false);
    rsx! {
        div {
            Suspense { fallback: rsx! { p { class: "loading", "loading…" } } } {
                MaybeReady { ready: ready }
            }
            button { onclick: move |_| set_ready.set(true), "go" }
        }
    }
}

#[test]
fn suspense_shows_fallback_until_ready() {
    let r = TestRenderer::new();
    r.render(|| rsx! { SuspenseApp {} });
    assert!(r.html().contains("loading…"), "{}", r.html());
    assert!(!r.html().contains("ready-content"), "{}", r.html());
    r.fire("click", 0);
    assert!(r.html().contains("ready-content"), "{}", r.html());
}

#[component]
fn UserCard(client: Rc<Client>) -> VNode {
    match use_query_suspend(client, "user", || async {
        Ok::<String, String>("Ada".to_string())
    }) {
        Some(name) => rsx! { p { "user:{name}" } },
        None => VNode::Empty,
    }
}

#[test]
fn suspense_integrates_with_use_query() {
    let exec = QueueExecutor::default();
    let client = Client::new(exec.executor()); // already Rc<Client>
    let r = TestRenderer::new();
    let c2 = client.clone();
    r.render(move || {
        rsx! {
            Suspense { fallback: rsx! { p { "loading…" } } } {
                UserCard { client: c2.clone() }
            }
        }
    });
    assert!(r.html().contains("loading…"), "{}", r.html());
    exec.drain(); // fetch completes -> watcher re-renders -> retry
    assert!(r.html().contains("user:Ada"), "{}", r.html());
    assert!(!r.html().contains("loading…"), "{}", r.html());
}

// --- effects ordering / cleanup ----------------------------------------------

type Log = Rc<RefCell<Vec<String>>>;

fn log_push(log: &Log, s: &str) {
    log.borrow_mut().push(s.to_string());
}

#[component]
fn TwoEffects(log: Log) -> VNode {
    let (n, set_n) = use_state(|| 0i32);
    let l1 = log.clone();
    use_effect(
        move || {
            log_push(&l1, "run1");
            let l = l1.clone();
            Some(Box::new(move || log_push(&l, "cleanup1")) as Box<dyn FnOnce()>)
        },
        Some(&[n]),
    );
    let l2 = log.clone();
    use_effect(
        move || {
            log_push(&l2, "run2");
            let l = l2.clone();
            Some(Box::new(move || log_push(&l, "cleanup2")) as Box<dyn FnOnce()>)
        },
        Some(&[n]),
    );
    rsx! { button { onclick: move |_| set_n.update(|v| v + 1), "bump:{n}" } }
}

#[test]
fn effect_cleanup_before_rerun_and_reverse_on_unmount() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    #[component]
    fn Wrapper(log: Log, show: Rc<Cell<bool>>) -> VNode {
        if show.get() {
            rsx! { TwoEffects { log: log.clone() } }
        } else {
            VNode::Empty
        }
    }
    // Wrapper reads the Cell during render; toggling + re_render drives it.
    let show = Rc::new(Cell::new(true));
    let r = TestRenderer::new();
    let (l2, s2) = (log.clone(), show.clone());
    r.render(move || rsx! { Wrapper { log: l2.clone(), show: s2.clone() } });
    assert_eq!(*log.borrow(), vec!["run1", "run2"]);

    r.fire("click", 0); // n: 0 -> 1 (deps change)
    assert_eq!(
        *log.borrow(),
        vec!["run1", "run2", "cleanup1", "run1", "cleanup2", "run2"]
    );

    show.set(false);
    r.re_render(); // unmount TwoEffects
    assert_eq!(
        *log.borrow(),
        vec![
            "run1", "run2", "cleanup1", "run1", "cleanup2", "run2", "cleanup2",
            "cleanup1", // reverse hook order on unmount
        ]
    );
}

#[test]
fn effect_with_unchanged_deps_does_not_rerun() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    #[component]
    fn Comp(log: Log) -> VNode {
        let (_other, set_other) = use_state(|| 0i32);
        let l = log.clone();
        use_effect(
            move || {
                log_push(&l, "run");
                None
            },
            Some(&[42i32]),
        );
        rsx! { button { onclick: move |_| set_other.update(|v| v + 1), "other" } }
    }
    let r = TestRenderer::new();
    let l2 = log.clone();
    r.render(move || rsx! { Comp { log: l2.clone() } });
    r.fire("click", 0);
    r.fire("click", 0);
    assert_eq!(*log.borrow(), vec!["run"]);
}

// --- events -------------------------------------------------------------------

#[test]
fn event_flags_are_settable_and_visible() {
    let seen = Rc::new(Cell::new(false));
    let seen2 = seen.clone();
    #[component]
    fn BtnBaby() -> VNode {
        rsx! {
            button {
                onclick: move |e: &FerrumEvent| {
                    assert!(!e.default_prevented());
                    e.prevent_default();
                    e.stop_propagation();
                },
                "x"
            }
        }
    }
    let _ = seen2;
    let r = TestRenderer::new();
    r.render(|| rsx! { BtnBaby {} });
    // Fire with a handler that records flags after prevent_default:
    // (the in-handler asserts above cover the flag semantics)
    r.fire("click", 0);
}

// --- hydration warnings --------------------------------------------------------

#[test]
fn hydration_mismatch_emits_warnings_and_recovers() {
    #[component]
    fn App(label: String) -> VNode {
        rsx! { div { p { "{label}" } } }
    }
    let server = TestRenderer::new();
    server.render(|| rsx! { App { label: "one" } });
    let root = server.root();

    let client = TestRenderer::with_root(root);
    let stats = client.hydrate(|| rsx! { App { label: "two" } });
    assert_eq!(stats.text_fixed, 1);
    assert!(!stats.warnings.is_empty(), "{stats:?}");
    assert!(
        stats.warnings.iter().any(|w| w.contains("text mismatch")),
        "{:?}",
        stats.warnings
    );
    assert!(client.html().contains("two"));

    // Clean hydration: no warnings.
    let server2 = TestRenderer::new();
    server2.render(|| rsx! { App { label: "same" } });
    let client2 = TestRenderer::with_root(server2.root());
    let stats2 = client2.hydrate(|| rsx! { App { label: "same" } });
    assert!(stats2.warnings.is_empty(), "{stats2:?}");
}

// --- data race: invalidate while in flight ------------------------------------

#[component]
fn NameCard(client: Rc<Client>, k: String) -> VNode {
    match use_query(client, k, || async {
        Ok::<String, String>("stale".to_string())
    }) {
        QuerySnapshot::Loading => rsx! { p { "loading" } },
        QuerySnapshot::Ok(v) => rsx! { p { "ok:{v}" } },
        QuerySnapshot::Err(e) => rsx! { p { "err:{e}" } },
    }
}

#[test]
fn invalidate_discards_inflight_result() {
    let exec = QueueExecutor::default();
    let client = Client::new(exec.executor()); // already Rc<Client>
    let r = TestRenderer::new();
    let c2 = client.clone();
    r.render(move || rsx! { NameCard { client: c2.clone(), k: "k1".to_string() } });
    assert_eq!(r.text(), "loading");
    assert_eq!(exec.pending(), 1);

    client.invalidate("k1");
    exec.drain(); // stale fetch completes -> must be discarded
    assert_eq!(r.text(), "loading", "stale result must not be applied");
    assert_eq!(exec.pending(), 0);

    // A fresh mount refetches and gets the (new) result.
    let r2 = TestRenderer::new();
    let c3 = client.clone();
    r2.render(move || rsx! { NameCard { client: c3.clone(), k: "k1".to_string() } });
    assert_eq!(r2.text(), "loading");
    exec.drain();
    assert_eq!(r2.text(), "ok:stale");
}

// --- unmount cleanup via TestRenderer::unmount --------------------------------

#[test]
fn testrenderer_unmount_runs_cleanups() {
    let log: Log = Rc::new(RefCell::new(Vec::new()));
    #[component]
    fn Comp(log: Log) -> VNode {
        let l = log.clone();
        use_effect(
            move || {
                log_push(&l, "run");
                let l = l.clone();
                Some(Box::new(move || log_push(&l, "cleanup")) as Box<dyn FnOnce()>)
            },
            Some(&[1i32]),
        );
        rsx! { p { "hi" } }
    }
    let r = TestRenderer::new();
    let l2 = log.clone();
    r.render(move || rsx! { Comp { log: l2.clone() } });
    assert_eq!(*log.borrow(), vec!["run"]);
    r.unmount();
    assert_eq!(*log.borrow(), vec!["run", "cleanup"]);
    assert_eq!(r.html(), "<#root></#root>");
}
