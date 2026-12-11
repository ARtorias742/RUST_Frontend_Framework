// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! # ferrum-lazy
//!
//! Code-splitting boundary. [`Lazy`] renders `fallback` until an async
//! `loader` resolves to a `VNode`, then re-renders with the loaded chunk.
//!
//! The loader is a plain future, so it works with:
//! - `wasm_bindgen_futures::spawn_local` + a dynamic `import()` shim (web),
//! - a test executor that polls immediately (native/tests),
//! - any other executor.
//!
//! ```ignore
//! Lazy {
//!     loader: Rc::new(|| Box::pin(async move { load_chunk().await })),
//!     fallback: rsx! { div { "Loading…" } },
//!     executor: Rc::new(wasm_bindgen_futures::spawn_local),
//! }
//! ```
//!
//! Phase 8 additions:
//! - [`ChunkCache`] + [`LazyChunk`]: chunks are cached by id and
//!   in-flight loads are deduplicated — mounting the same chunk twice
//!   (or [`preload`](ChunkCache::preload)ing it) starts one load, and
//!   later mounts render the chunk synchronously with no fallback flash.
//! - [`FallibleLazy`]: loaders returning `Result<VNode, String>` render
//!   an `error_fallback` on failure; bump the `attempt` prop (app-owned
//!   state, incremented by the error UI's retry button) to load again.
//!
//! Note: this crate is the *boundary* mechanism. Turning it into real
//! wasm code-split chunks still needs a bundler/dynamic-`import()`
//! pipeline on the web side (documented alpha limit); the loaders
//! above are where that `import()` plugs in.

use ferrum_core::{component, use_effect, use_state, VNode};
use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

/// The future a chunk loader returns.
pub type LazyFuture = Pin<Box<dyn Future<Output = VNode>>>;
/// The unit-returning task handed to the executor.
pub type LazyTask = Pin<Box<dyn Future<Output = ()>>>;
/// A chunk loader (e.g. dynamic `import()` + wasm instantiation).
pub type LazyLoader = Rc<dyn Fn() -> LazyFuture>;
/// Runs the loader task (e.g. `spawn_local`, or a test queue).
pub type LazyExecutor = Rc<dyn Fn(LazyTask)>;

/// Render `fallback` until `loader` resolves, then render the loaded VNode.
#[component]
pub fn Lazy(loader: LazyLoader, fallback: VNode, executor: LazyExecutor) -> VNode {
    let (state, set_state) = use_state(|| None::<VNode>);
    let loader = loader.clone();
    let executor = executor.clone();
    let set_state = set_state.clone();

    // Run once after mount: start the chunk load. The state setter re-renders
    // this component when the future resolves (no global mutable state).
    use_effect(
        move || {
            let future = loader();
            let set_state = set_state.clone();
            executor(Box::pin(async move {
                let vnode = future.await;
                set_state.set(Some(vnode));
            }));
            None
        },
        Some(&[()]),
    );

    state.unwrap_or_else(|| fallback.clone())
}

// ---------------------------------------------------------------------------
// Chunk cache (Phase 8): shared, deduplicating chunk loads
// ---------------------------------------------------------------------------

/// The future a fallible chunk loader returns.
pub type FallibleLazyFuture = Pin<Box<dyn Future<Output = Result<VNode, String>>>>;
/// A chunk loader whose failure is a typed error string.
pub type FallibleLazyLoader = Rc<dyn Fn() -> FallibleLazyFuture>;
/// Renders the error UI for a [`FallibleLazy`] failure.
pub type LazyErrorFallback = Rc<dyn Fn(&str) -> VNode>;

/// Callbacks waiting on one in-flight chunk load.
type ChunkWaiters = HashMap<String, Vec<Rc<dyn Fn(VNode)>>>;

struct ChunkInner {
    entries: RefCell<HashMap<String, VNode>>,
    /// chunk id -> callbacks waiting on the in-flight load.
    inflight: RefCell<ChunkWaiters>,
}

/// Shared cache of loaded chunks, keyed by chunk id. Cheap to clone
/// (all state behind one `Rc`); create one per app and pass clones to
/// [`LazyChunk`] components / [`preload`](ChunkCache::preload).
///
/// Loads are deduplicated: concurrent requests for the same id share
/// a single loader invocation, and every waiter is notified with the
/// loaded chunk when it resolves.
#[derive(Clone)]
pub struct ChunkCache {
    inner: Rc<ChunkInner>,
}

impl Default for ChunkCache {
    fn default() -> Self {
        Self::new()
    }
}

impl ChunkCache {
    pub fn new() -> Self {
        ChunkCache {
            inner: Rc::new(ChunkInner {
                entries: RefCell::new(HashMap::new()),
                inflight: RefCell::new(HashMap::new()),
            }),
        }
    }

    /// The loaded chunk for `id`, if present.
    pub fn get(&self, id: &str) -> Option<VNode> {
        self.inner.entries.borrow().get(id).cloned()
    }

    pub fn contains(&self, id: &str) -> bool {
        self.inner.entries.borrow().contains_key(id)
    }

    /// Number of cached chunks.
    pub fn len(&self) -> usize {
        self.inner.entries.borrow().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Drop a cached chunk (next mount refetches). In-flight loads for
    /// the id are unaffected and will repopulate the cache.
    pub fn invalidate(&self, id: &str) {
        self.inner.entries.borrow_mut().remove(id);
    }

    /// Load chunk `id`, calling `on_done` with the chunk when ready:
    /// immediately (synchronously) on a cache hit, after the shared
    /// load completes otherwise. Duplicate concurrent calls join the
    /// in-flight load instead of invoking `loader` again.
    pub fn load(
        &self,
        id: &str,
        loader: LazyLoader,
        executor: LazyExecutor,
        on_done: Rc<dyn Fn(VNode)>,
    ) {
        if let Some(vnode) = self.get(id) {
            on_done(vnode);
            return;
        }
        {
            let mut inflight = self.inner.inflight.borrow_mut();
            if let Some(waiters) = inflight.get_mut(id) {
                waiters.push(on_done);
                return;
            }
            inflight.insert(id.to_string(), vec![on_done]);
        }
        let cache = self.clone();
        let id_owned = id.to_string();
        executor(Box::pin(async move {
            let vnode = loader().await;
            let waiters = cache
                .inner
                .inflight
                .borrow_mut()
                .remove(&id_owned)
                .unwrap_or_default();
            cache
                .inner
                .entries
                .borrow_mut()
                .insert(id_owned, vnode.clone());
            for waiter in waiters {
                waiter(vnode.clone());
            }
        }));
    }

    /// Start loading chunk `id` now (e.g. on hover/intent) so a later
    /// [`LazyChunk`] mount renders it without the fallback. No-op
    /// deduplication/logging beyond [`load`](Self::load) semantics.
    pub fn preload(&self, id: &str, loader: LazyLoader, executor: LazyExecutor) {
        self.load(id, loader, executor, Rc::new(|_| {}));
    }
}

/// [`Lazy`] over a [`ChunkCache`]: renders the cached chunk
/// synchronously when present (no fallback flash on remount),
/// otherwise the fallback until the shared load for `chunk_id`
/// resolves. Concurrent mounts of the same id share one load.
#[component]
pub fn LazyChunk(
    chunk_id: String,
    cache: ChunkCache,
    loader: LazyLoader,
    fallback: VNode,
    executor: LazyExecutor,
) -> VNode {
    // (chunk_id that produced this value, chunk): a changed id must
    // not flash the previous chunk while the new one loads.
    let chunk_id = chunk_id.clone();
    let (state, set_state) = use_state(|| None::<(String, VNode)>);
    let cached = cache.get(&chunk_id);
    let chunk_id2 = chunk_id.clone();
    let cache2 = cache.clone();
    let loader2 = loader.clone();
    let executor2 = executor.clone();
    let set_state2 = set_state.clone();
    use_effect(
        move || {
            let done_id = chunk_id2.clone();
            let set_done = set_state2.clone();
            cache2.clone().load(
                &chunk_id2,
                loader2.clone(),
                executor2.clone(),
                Rc::new(move |vnode| set_done.set(Some((done_id.clone(), vnode)))),
            );
            None
        },
        Some(std::slice::from_ref(&chunk_id)),
    );
    cached
        .or_else(|| match &state.clone() {
            Some((id, vnode)) if *id == chunk_id => Some(vnode.clone()),
            _ => None,
        })
        .unwrap_or_else(|| fallback.clone())
}

/// Retryable lazy boundary (Phase 8): like [`Lazy`], but the loader
/// returns `Result<VNode, String>`; failures render
/// `error_fallback(message)` instead of a stuck fallback. Bump
/// `attempt` (app-owned state — typically incremented by a retry
/// button in the error UI) to run the loader again; while a retry is
/// in flight the plain `fallback` shows.
#[component]
pub fn FallibleLazy(
    loader: FallibleLazyLoader,
    fallback: VNode,
    error_fallback: LazyErrorFallback,
    executor: LazyExecutor,
    attempt: u32,
) -> VNode {
    let attempt = *attempt;
    // (attempt that produced this result, result)
    let (state, set_state) = use_state(|| None::<(u32, Result<VNode, String>)>);
    let loader2 = loader.clone();
    let executor2 = executor.clone();
    let set_state2 = set_state.clone();
    use_effect(
        move || {
            let future = loader2();
            let set_state = set_state2.clone();
            executor2(Box::pin(async move {
                let result = future.await;
                set_state.set(Some((attempt, result)));
            }));
            None
        },
        Some(&[attempt]),
    );
    match state.clone() {
        Some((done_attempt, Ok(vnode))) if done_attempt == attempt => vnode,
        Some((done_attempt, Err(msg))) if done_attempt == attempt => error_fallback(&msg),
        _ => fallback.clone(),
    }
}
