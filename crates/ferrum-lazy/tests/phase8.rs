// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 8 gate: chunk cache dedup/preload + retryable FallibleLazy.

use ferrum_core::{component, rsx, use_state, VNode};
use ferrum_lazy::{
    ChunkCache, FallibleLazy, FallibleLazyLoader, LazyChunk, LazyErrorFallback, LazyExecutor,
    LazyFuture, LazyTask,
};
use ferrum_testing::TestRenderer;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::task::{Context, Poll, Wake, Waker};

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

fn immediate_executor() -> LazyExecutor {
    Rc::new(|task: LazyTask| {
        block_on(task);
    })
}

/// Executor that queues tasks so tests can observe in-flight dedup.
#[derive(Clone)]
struct QueueExecutor {
    queue: Rc<RefCell<VecDeque<LazyTask>>>,
}

impl QueueExecutor {
    fn new() -> Self {
        QueueExecutor {
            queue: Rc::new(RefCell::new(VecDeque::new())),
        }
    }
    fn executor(&self) -> LazyExecutor {
        let q = self.queue.clone();
        Rc::new(move |task: LazyTask| q.borrow_mut().push_back(task))
    }
    fn drain(&self) {
        while let Some(mut task) = self.queue.borrow_mut().pop_front() {
            block_on(&mut task);
        }
    }
    fn queued(&self) -> usize {
        self.queue.borrow().len()
    }
}

#[test]
fn concurrent_mounts_share_one_load() {
    let calls = Rc::new(Cell::new(0u32));
    let loader: Rc<dyn Fn() -> LazyFuture> = {
        let calls = calls.clone();
        Rc::new(move || {
            calls.set(calls.get() + 1);
            Box::pin(async {
                rsx! { section { "shared chunk" } }
            })
        })
    };
    let exec = QueueExecutor::new();
    let cache = ChunkCache::new();
    let r = TestRenderer::new();
    r.render({
        let cache = cache.clone();
        let loader = loader.clone();
        let executor = exec.executor();
        move || {
            rsx! {
                div {
                    LazyChunk {
                        chunk_id: "shared".to_string(),
                        cache: cache.clone(),
                        loader: loader.clone(),
                        fallback: rsx! { div { "loading" } },
                        executor: executor.clone(),
                    }
                    LazyChunk {
                        chunk_id: "shared".to_string(),
                        cache: cache.clone(),
                        loader: loader.clone(),
                        fallback: rsx! { div { "loading" } },
                        executor: executor.clone(),
                    }
                }
            }
        }
    });
    // Both mounts fell back, and exactly one load is in flight.
    assert_eq!(r.find_all("section").len(), 0, "{}", r.html());
    assert_eq!(
        exec.queued(),
        1,
        "duplicate chunk load was queued: {}",
        r.html()
    );

    exec.drain();
    assert_eq!(calls.get(), 1, "loader invoked more than once");
    assert_eq!(r.find_all("section").len(), 2, "{}", r.html());
    assert!(cache.contains("shared"));
}

#[test]
fn preload_populates_cache_and_remount_skips_loader() {
    let calls = Rc::new(Cell::new(0u32));
    let loader: Rc<dyn Fn() -> LazyFuture> = {
        let calls = calls.clone();
        Rc::new(move || {
            calls.set(calls.get() + 1);
            Box::pin(async {
                rsx! { section { "preloaded" } }
            })
        })
    };
    let cache = ChunkCache::new();
    cache.preload("hot", loader.clone(), immediate_executor());
    assert!(cache.contains("hot"));
    assert_eq!(cache.len(), 1);
    assert_eq!(calls.get(), 1);

    // A fresh mount over the same cache renders the chunk and does
    // not invoke the loader again.
    let r = TestRenderer::new();
    r.render({
        let cache = cache.clone();
        let loader = loader.clone();
        move || {
            rsx! {
                LazyChunk {
                    chunk_id: "hot".to_string(),
                    cache: cache.clone(),
                    loader: loader.clone(),
                    fallback: rsx! { div { "loading" } },
                    executor: immediate_executor(),
                }
            }
        }
    });
    assert!(r.html().contains("preloaded"), "{}", r.html());
    assert!(!r.html().contains("loading"), "{}", r.html());
    assert_eq!(calls.get(), 1);
}

#[test]
fn invalidate_forces_refetch() {
    let calls = Rc::new(Cell::new(0u32));
    let loader: Rc<dyn Fn() -> LazyFuture> = {
        let calls = calls.clone();
        Rc::new(move || {
            let n = calls.get() + 1;
            calls.set(n);
            Box::pin(async move {
                rsx! { section { "v{n}" } }
            })
        })
    };
    let cache = ChunkCache::new();
    cache.preload("c", loader.clone(), immediate_executor());
    assert!(cache.get("c").is_some());
    cache.invalidate("c");
    assert!(!cache.contains("c"));

    cache.preload("c", loader.clone(), immediate_executor());
    assert_eq!(calls.get(), 2);
}

#[component]
fn RetryHarness(loader: FallibleLazyLoader, executor: LazyExecutor) -> VNode {
    let (attempt, set_attempt) = use_state(|| 0u32);
    let set_retry = set_attempt.clone();
    let error_fallback: LazyErrorFallback = Rc::new(move |msg: &str| {
        let set_retry = set_retry.clone();
        rsx! {
            div { class: "error",
                span { "err:{msg}" }
                button { onclick: move |_| set_retry.update(|a| a + 1), "retry" }
            }
        }
    });
    rsx! {
        FallibleLazy {
            loader: loader.clone(),
            executor: executor.clone(),
            attempt: attempt,
            fallback: rsx! { div { "loading" } },
            error_fallback: error_fallback,
        }
    }
}

#[test]
fn fallible_lazy_shows_error_then_recovers_on_retry() {
    let calls = Rc::new(Cell::new(0u32));
    let loader: FallibleLazyLoader = {
        let calls = calls.clone();
        Rc::new(move || {
            let n = calls.get() + 1;
            calls.set(n);
            Box::pin(async move {
                if n == 1 {
                    Err("boom".to_string())
                } else {
                    Ok(rsx! { p { "recovered" } })
                }
            })
        })
    };
    let r = TestRenderer::new();
    r.render({
        let loader = loader.clone();
        move || rsx! { RetryHarness { loader: loader.clone(), executor: immediate_executor() } }
    });
    assert!(r.text().contains("err:boom"), "{}", r.text());
    assert_eq!(calls.get(), 1);

    // Retry button bumps `attempt`; the loader runs again and succeeds.
    r.fire("click", 0);
    assert_eq!(calls.get(), 2);
    assert!(r.text().contains("recovered"), "{}", r.text());
    assert!(!r.text().contains("err:"), "{}", r.text());
}

#[test]
fn fallible_lazy_pending_retry_shows_fallback_not_stale_error() {
    let calls = Rc::new(Cell::new(0u32));
    let loader: FallibleLazyLoader = {
        let calls = calls.clone();
        Rc::new(move || {
            calls.set(calls.get() + 1);
            Box::pin(async { Err::<VNode, String>("still broken".to_string()) })
        })
    };
    let exec = QueueExecutor::new();
    let r = TestRenderer::new();
    r.render({
        let loader = loader.clone();
        let executor = exec.executor();
        move || rsx! { RetryHarness { loader: loader.clone(), executor: executor.clone() } }
    });
    assert!(r.text().contains("loading"), "{}", r.text());
    exec.drain();
    assert!(r.text().contains("err:still broken"), "{}", r.text());

    // Click retry: attempt changes, so the stale error is replaced by
    // the fallback until the new attempt settles.
    r.fire("click", 0);
    assert!(r.text().contains("loading"), "pre-retry html: {}", r.html());
    exec.drain();
    assert!(r.text().contains("err:still broken"), "{}", r.text());
    let _pin: Pin<Box<dyn Future<Output = ()>>> = Box::pin(async {});
}
