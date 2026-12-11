// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! # ferrum-signals
//!
//! Fine-grained reactivity for Ferrum: signals, memos, effects — no vdom,
//! no hook rules, no dependency arrays. State is `Signal<T>`; reads auto-track;
//! updates are surgical.
//!
//! ```ignore
//! use ferrum_signals::{create_signal, create_memo, create_effect};
//!
//! let (count, set_count) = create_signal(0);
//! let doubled = create_memo(move || count.get() * 2);
//!
//! create_effect(move || {
//!     println!("Count changed: {}", count.get());
//!     None
//! });
//! set_count.set(5); // prints "Count changed: 5"
//! ```
//!
//! ## Status & limitations
//!
//! - [`Signal::get`] clones (`T: Clone`): the returned value is owned, so
//!   holding it across a `set()` is sound. Use [`Signal::with`] for a
//!   zero-clone borrow-scoped read. (Phase 7 hardening: the prototype's
//!   raw-pointer `&T` return is gone.)
//! - [`batch`] defers effect runs until the outermost batch ends and
//!   deduplicates effects dirtied multiple times.
//! - Glitch-free diamonds: invalidation marks memos dirty and queues
//!   effects (deduplicated); memos recompute lazily on read, so an effect
//!   never observes a stale memo alongside a fresh signal. Known limit:
//!   an effect that sets a signal it itself read during the same run is
//!   not re-queued (matching the pre-Phase-7 `running` guard).
//! - Single-threaded only (`Rc`/`thread_local!`), matching the rest of Ferrum.
//! - Still no view layer / SSR story (see `docs/SIGNALS_BENCHMARK.md`).

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fmt;
use std::rc::{Rc, Weak};

// ---------------------------------------------------------------------------
// Global reactive runtime
// ---------------------------------------------------------------------------

thread_local! {
    static CURRENT_OBSERVER: RefCell<Option<Rc<dyn ObserverInner>>> = const { RefCell::new(None) };
    static NODE_ID: Cell<u64> = const { Cell::new(1) };
    static GLOBAL_VERSION: Cell<u64> = const { Cell::new(1) };
    /// Phase 7: batching + effect scheduling queue.
    static BATCH_DEPTH: Cell<usize> = const { Cell::new(0) };
    /// >0 while invalidation is propagating through memos: no flush yet,
    /// so an effect never runs before every memo it reads is dirty.
    static PROP_DEPTH: Cell<usize> = const { Cell::new(0) };
    static PENDING: RefCell<Vec<Rc<dyn ObserverInner>>> = const { RefCell::new(Vec::new()) };
    static FLUSHING: Cell<bool> = const { Cell::new(false) };
    /// Observer currently executing (0 = none); self-scheduling is dropped.
    static EXECUTING: Cell<u64> = const { Cell::new(0) };
}

/// Queue an observer for execution (deduplicated). Runs the queue unless
/// inside a `batch` or an outer flush. Memo observers merely mark their
/// memo dirty and propagate; effect observers run their compute.
fn schedule(observer: Rc<dyn ObserverInner>) {
    if observer.id() == EXECUTING.with(|e| e.get()) {
        return; // self-trigger during own run: not re-queued (documented)
    }
    PENDING.with(|p| {
        let mut q = p.borrow_mut();
        if !q.iter().any(|o| o.id() == observer.id()) {
            q.push(observer);
        }
    });
    maybe_flush();
}

fn maybe_flush() {
    if BATCH_DEPTH.with(|d| d.get()) == 0 && PROP_DEPTH.with(|d| d.get()) == 0 {
        flush_pending();
    }
}

fn propagate(f: impl FnOnce()) {
    PROP_DEPTH.with(|d| d.set(d.get() + 1));
    f();
    let depth = PROP_DEPTH.with(|d| {
        d.set(d.get() - 1);
        d.get()
    });
    if depth == 0 {
        maybe_flush();
    }
}

fn flush_pending() {
    if FLUSHING.with(|f| f.get()) {
        return;
    }
    FLUSHING.with(|f| f.set(true));
    loop {
        let next = PENDING.with(|p| {
            let mut q = p.borrow_mut();
            if q.is_empty() {
                None
            } else {
                // Memos first: every pending invalidation lands before
                // any effect reads (subscription order must not matter).
                let pos = q.iter().position(|o| o.is_memo()).unwrap_or(0);
                Some(q.remove(pos))
            }
        });
        match next {
            Some(obs) => obs.run(),
            None => break,
        }
    }
    FLUSHING.with(|f| f.set(false));
}

fn next_node_id() -> u64 {
    NODE_ID.with(|c| {
        let v = c.get();
        c.set(v + 1);
        v
    })
}

fn bump_global_version() -> u64 {
    GLOBAL_VERSION.with(|c| {
        let v = c.get() + 1;
        c.set(v);
        v
    })
}

fn current_observer() -> Option<Rc<dyn ObserverInner>> {
    CURRENT_OBSERVER.with(|o| o.borrow().clone())
}

fn set_current_observer(obs: Option<Rc<dyn ObserverInner>>) -> Option<Rc<dyn ObserverInner>> {
    CURRENT_OBSERVER.with(|o| std::mem::replace(&mut *o.borrow_mut(), obs))
}

// ---------------------------------------------------------------------------
// Observer / node traits
// ---------------------------------------------------------------------------

/// An observer (effect or memo) that tracks dependencies.
pub trait ObserverInner: Any {
    fn id(&self) -> u64;
    fn track(&self, node_id: u64);
    fn clear_deps(&self);
    fn as_any(&self) -> &dyn Any;
    /// Run the observer, unless it has been disposed.
    fn run(&self);
    /// Memo observers only mark dirty + propagate; they must be
    /// processed before effects in the pending queue (glitch freedom).
    fn is_memo(&self) -> bool {
        false
    }
    /// Permanently stop this observer (subsequent `run` calls are no-ops).
    fn dispose(&self);
}

/// A node in the reactive graph.
pub trait ReactiveNode: Any {
    fn id(&self) -> u64;
    fn version(&self) -> u64;
    fn set_version(&self, v: u64);
    fn subscribe(&self, observer: Rc<dyn ObserverInner>);
    fn unsubscribe(&self, observer: &dyn ObserverInner);
    fn notify(&self);
    fn as_any(&self) -> &dyn Any;
    fn as_any_mut(&mut self) -> &mut dyn Any;
}

struct ObserverImpl {
    id: u64,
    deps: RefCell<HashSet<u64>>,
    run_fn: RefCell<Box<dyn Fn()>>,
    disposed: Cell<bool>,
    memo: bool,
}

impl ObserverInner for ObserverImpl {
    fn id(&self) -> u64 {
        self.id
    }
    fn track(&self, node_id: u64) {
        self.deps.borrow_mut().insert(node_id);
    }
    fn clear_deps(&self) {
        self.deps.borrow_mut().clear();
    }
    fn is_memo(&self) -> bool {
        self.memo
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn run(&self) {
        if self.disposed.get() {
            return;
        }
        let prev = EXECUTING.with(|e| e.replace(self.id));
        (self.run_fn.borrow())();
        EXECUTING.with(|e| e.set(prev));
    }
    fn dispose(&self) {
        self.disposed.set(true);
        self.clear_deps();
    }
}

fn create_observer<F>(run_fn: F, memo: bool) -> Rc<dyn ObserverInner>
where
    F: Fn() + 'static,
{
    Rc::new(ObserverImpl {
        id: next_node_id(),
        deps: RefCell::new(HashSet::new()),
        run_fn: RefCell::new(Box::new(run_fn)),
        disposed: Cell::new(false),
        memo,
    })
}

// ---------------------------------------------------------------------------
// Signal
// ---------------------------------------------------------------------------

/// A reactive signal: holds a value and notifies subscribers on change.
pub struct Signal<T> {
    id: u64,
    value: RefCell<T>,
    version: Cell<u64>,
    subscribers: RefCell<Vec<Weak<dyn ObserverInner>>>,
}

impl<T: 'static> Signal<T> {
    fn new(value: T) -> Self {
        Signal {
            id: next_node_id(),
            value: RefCell::new(value),
            version: Cell::new(1),
            subscribers: RefCell::new(Vec::new()),
        }
    }

    fn track(&self) {
        if let Some(obs) = current_observer() {
            let obs_id = obs.id();
            let already = self
                .subscribers
                .borrow()
                .iter()
                .any(|w| w.upgrade().map(|o| o.id() == obs_id).unwrap_or(false));
            if !already {
                self.subscribers.borrow_mut().push(Rc::downgrade(&obs));
            }
            obs.track(self.id);
        }
    }

    /// Get the current value, tracking this signal as a dependency of the
    /// current observer (if any). Returns an owned clone (`T: Clone`),
    /// so the result stays valid across later `set()` calls. Prefer
    /// [`Self::with`] when you don't need to clone.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.track();
        self.value.borrow().clone()
    }

    /// Get without tracking (owned clone, `T: Clone`).
    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        self.value.borrow().clone()
    }

    /// Read the value inside a closure without cloning (but the borrow is
    /// held for the closure's duration: calling `set()` on this signal
    /// from inside panics via `RefCell`, it cannot corrupt state).
    pub fn with<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        self.track();
        f(&self.value.borrow())
    }

    /// Set the value, notifying subscribers if changed (`T: PartialEq`).
    pub fn set(&self, value: T)
    where
        T: PartialEq,
    {
        if !self.value.borrow().eq(&value) {
            *self.value.borrow_mut() = value;
            self.version.set(bump_global_version());
            self.notify();
        }
    }

    /// Update via a function, notifying if changed.
    pub fn update(&self, f: impl FnOnce(&T) -> T)
    where
        T: PartialEq,
    {
        let new_value = f(&self.value.borrow());
        self.set(new_value);
    }
}

impl<T: fmt::Debug> fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signal")
            .field("id", &self.id)
            .field("value", &self.value.borrow())
            .field("version", &self.version.get())
            .finish()
    }
}

impl<T: 'static> ReactiveNode for Signal<T> {
    fn id(&self) -> u64 {
        self.id
    }
    fn version(&self) -> u64 {
        self.version.get()
    }
    fn set_version(&self, v: u64) {
        self.version.set(v);
    }
    fn subscribe(&self, observer: Rc<dyn ObserverInner>) {
        self.subscribers.borrow_mut().push(Rc::downgrade(&observer));
    }
    fn unsubscribe(&self, observer: &dyn ObserverInner) {
        let obs_id = observer.id();
        self.subscribers
            .borrow_mut()
            .retain(|w| w.upgrade().map(|o| o.id() != obs_id).unwrap_or(false));
    }
    fn notify(&self) {
        // Queue subscribers (deduplicated) rather than running them in
        // subscription order: memos mark dirty, effects run once after
        // all invalidation has propagated (glitch-free diamonds).
        let observers: Vec<Rc<dyn ObserverInner>> = self
            .subscribers
            .borrow()
            .iter()
            .filter_map(|w| w.upgrade())
            .collect();
        propagate(|| {
            for obs in observers {
                schedule(obs);
            }
        });
        self.subscribers
            .borrow_mut()
            .retain(|w| w.upgrade().is_some());
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Read-only handle to a signal.
#[derive(Clone)]
pub struct ReadSignal<T> {
    inner: Rc<Signal<T>>,
}

impl<T: 'static> ReadSignal<T> {
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.inner.get()
    }
    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        self.inner.get_untracked()
    }
    pub fn with<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        self.inner.with(f)
    }
}

impl<T: fmt::Debug> fmt::Debug for ReadSignal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadSignal")
            .field("value", &self.inner.value.borrow())
            .finish()
    }
}

/// Write-only handle to a signal.
#[derive(Clone)]
pub struct WriteSignal<T> {
    inner: Rc<Signal<T>>,
}

impl<T: 'static> WriteSignal<T> {
    pub fn set(&self, value: T)
    where
        T: PartialEq,
    {
        self.inner.set(value);
    }
    pub fn update(&self, f: impl FnOnce(&T) -> T)
    where
        T: PartialEq,
    {
        self.inner.update(f);
    }
}

impl<T: fmt::Debug> fmt::Debug for WriteSignal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WriteSignal")
            .field("value", &self.inner.value.borrow())
            .finish()
    }
}

/// Create a signal, returning read and write handles.
pub fn create_signal<T: 'static>(value: T) -> (ReadSignal<T>, WriteSignal<T>) {
    let signal = Rc::new(Signal::new(value));
    (
        ReadSignal {
            inner: signal.clone(),
        },
        WriteSignal { inner: signal },
    )
}

// ---------------------------------------------------------------------------
// Memo
// ---------------------------------------------------------------------------

struct MemoImpl<T> {
    id: u64,
    value: RefCell<Option<T>>,
    version: Cell<u64>,
    compute: Rc<RefCell<Box<dyn FnMut() -> T>>>,
    observer: Rc<dyn ObserverInner>,
    dirty: Cell<bool>,
    subscribers: RefCell<Vec<Weak<dyn ObserverInner>>>,
}

impl<T> MemoImpl<T> {
    fn recompute(&self) {
        self.observer.clear_deps();
        let prev = set_current_observer(Some(self.observer.clone()));
        let value = (self.compute.borrow_mut())();
        set_current_observer(prev);
        *self.value.borrow_mut() = Some(value);
        self.version.set(bump_global_version());
        self.dirty.set(false);
        // No downstream notification here: invalidation already queued
        // every transitive effect when the memo was marked dirty, and
        // this (pull) recompute is what those effects read. Notifying
        // here would re-queue the currently running effect.
    }

    /// Mark dirty once and propagate invalidation downstream (queueing
    /// dependent memos/effects). Recompute stays lazy (on read).
    fn invalidate(&self) {
        if self.dirty.get() {
            return; // already invalidated: downstream already queued
        }
        self.dirty.set(true);
        let subs: Vec<Rc<dyn ObserverInner>> = self
            .subscribers
            .borrow()
            .iter()
            .filter_map(|w| w.upgrade())
            .collect();
        propagate(|| {
            for obs in subs {
                schedule(obs);
            }
        });
        self.subscribers
            .borrow_mut()
            .retain(|w| w.upgrade().is_some());
    }
}

impl<T: fmt::Debug> fmt::Debug for MemoImpl<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("MemoImpl")
            .field("id", &self.id)
            .field("value", &self.value.borrow())
            .field("version", &self.version.get())
            .field("dirty", &self.dirty.get())
            .finish()
    }
}

impl<T: 'static> ReactiveNode for MemoImpl<T> {
    fn id(&self) -> u64 {
        self.id
    }
    fn version(&self) -> u64 {
        self.version.get()
    }
    fn set_version(&self, v: u64) {
        self.version.set(v);
    }
    fn subscribe(&self, observer: Rc<dyn ObserverInner>) {
        let id = observer.id();
        let already = self
            .subscribers
            .borrow()
            .iter()
            .any(|w| w.upgrade().map(|o| o.id() == id).unwrap_or(false));
        if !already {
            self.subscribers.borrow_mut().push(Rc::downgrade(&observer));
        }
    }
    fn unsubscribe(&self, observer: &dyn ObserverInner) {
        let id = observer.id();
        self.subscribers
            .borrow_mut()
            .retain(|w| w.upgrade().map(|o| o.id() != id).unwrap_or(false));
    }
    fn notify(&self) {
        self.invalidate();
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Read-only handle to a memo.
#[derive(Clone)]
pub struct ReadMemo<T> {
    inner: Rc<MemoImpl<T>>,
    // Strong holder for the memo cell the observer Weak-upgrades through.
    // Keeps the observer->memo path alive exactly as long as the handle.
    _cell: Rc<RefCell<Option<Rc<MemoImpl<T>>>>>,
}

impl<T: 'static> ReadMemo<T> {
    fn prepare(&self) {
        if self.inner.dirty.get() {
            self.inner.recompute();
        }
        if let Some(obs) = current_observer() {
            self.inner.subscribe(obs.clone());
            obs.track(self.inner.id);
        }
    }
    /// Tracked read returning an owned clone (`T: Clone`).
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.prepare();
        self.inner
            .value
            .borrow()
            .as_ref()
            .expect("memo not initialized")
            .clone()
    }
    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        if self.inner.dirty.get() {
            self.inner.recompute();
        }
        self.inner
            .value
            .borrow()
            .as_ref()
            .expect("memo not initialized")
            .clone()
    }
    pub fn with<U>(&self, f: impl FnOnce(&T) -> U) -> U {
        self.prepare();
        f(self
            .inner
            .value
            .borrow()
            .as_ref()
            .expect("memo not initialized"))
    }
}

impl<T: fmt::Debug> fmt::Debug for ReadMemo<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadMemo")
            .field("value", &self.inner.value.borrow().as_ref())
            .finish()
    }
}

/// Create a memoized derived computation.
pub fn create_memo<T: 'static>(compute: impl FnMut() -> T + 'static) -> ReadMemo<T> {
    // Weak capture breaks the observer -> memo -> observer Rc cycle.
    let cell: Rc<RefCell<Option<Rc<MemoImpl<T>>>>> = Rc::new(RefCell::new(None));
    let weak = Rc::downgrade(&cell);
    let observer = create_observer(
        move || {
            if let Some(cell) = weak.upgrade() {
                if let Some(m) = cell.borrow().as_ref() {
                    m.invalidate();
                }
            }
        },
        true,
    );
    let memo = Rc::new(MemoImpl {
        id: observer.id(),
        value: RefCell::new(None),
        version: Cell::new(0),
        compute: Rc::new(RefCell::new(Box::new(compute))),
        observer,
        dirty: Cell::new(true),
        subscribers: RefCell::new(Vec::new()),
    });
    *cell.borrow_mut() = Some(memo.clone());
    ReadMemo {
        inner: memo,
        _cell: cell,
    }
}

// ---------------------------------------------------------------------------
// Effect
// ---------------------------------------------------------------------------

/// Effect body: returns an optional cleanup closure.
pub type EffectCompute = Box<dyn FnMut() -> Option<Box<dyn FnOnce()>>>;

struct EffectImpl {
    id: u64,
    observer: Rc<dyn ObserverInner>,
    cleanup: RefCell<Option<Box<dyn FnOnce()>>>,
    running: Cell<bool>,
    compute: RefCell<EffectCompute>,
}

impl fmt::Debug for EffectImpl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EffectImpl")
            .field("id", &self.id)
            .field("running", &self.running.get())
            .finish()
    }
}

impl ReactiveNode for EffectImpl {
    fn id(&self) -> u64 {
        self.id
    }
    fn version(&self) -> u64 {
        0
    }
    fn set_version(&self, _v: u64) {}
    fn subscribe(&self, _observer: Rc<dyn ObserverInner>) {}
    fn unsubscribe(&self, _observer: &dyn ObserverInner) {}
    fn notify(&self) {
        self.observer.run();
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl EffectImpl {
    fn run(&self) {
        if self.running.get() {
            return;
        }
        self.running.set(true);
        if let Some(cleanup) = self.cleanup.borrow_mut().take() {
            cleanup();
        }
        self.observer.clear_deps();
        let prev = set_current_observer(Some(self.observer.clone()));
        let cleanup = (self.compute.borrow_mut())();
        set_current_observer(prev);
        *self.cleanup.borrow_mut() = cleanup;
        self.running.set(false);
    }
}

/// Handle to an effect, used for disposal.
pub struct EffectHandle {
    inner: Rc<EffectImpl>,
    _cell: Rc<RefCell<Option<Rc<EffectImpl>>>>,
}

impl EffectHandle {
    /// Dispose: run cleanup, mark the observer disposed (no future runs).
    pub fn dispose(self) {
        if let Some(cleanup) = self.inner.cleanup.borrow_mut().take() {
            cleanup();
        }
        self.inner.observer.dispose();
    }
}

/// Create an effect; runs immediately, then whenever a tracked signal changes.
pub fn create_effect(compute: impl FnMut() -> Option<Box<dyn FnOnce()>> + 'static) -> EffectHandle {
    // Weak capture breaks the observer -> effect -> observer Rc cycle.
    let cell: Rc<RefCell<Option<Rc<EffectImpl>>>> = Rc::new(RefCell::new(None));
    let weak = Rc::downgrade(&cell);
    let observer = create_observer(
        move || {
            if let Some(cell) = weak.upgrade() {
                if let Some(e) = cell.borrow().as_ref() {
                    e.run();
                }
            }
        },
        false,
    );
    let effect = Rc::new(EffectImpl {
        id: observer.id(),
        observer: observer.clone(),
        cleanup: RefCell::new(None),
        running: Cell::new(false),
        compute: RefCell::new(Box::new(compute)),
    });
    *cell.borrow_mut() = Some(effect.clone());
    let handle = EffectHandle {
        inner: effect.clone(),
        _cell: cell.clone(),
    };
    effect.run();
    handle
}

// ---------------------------------------------------------------------------
// Batch / untrack / root
// ---------------------------------------------------------------------------

/// Run `f`, deferring effect notifications until the outermost batch
/// ends. Effects dirtied multiple times run once, with final values.
/// Reads inside the batch still see fresh values (memos recompute on
/// demand). Nested batches flush only at the outermost exit.
pub fn batch(f: impl FnOnce()) {
    BATCH_DEPTH.with(|d| d.set(d.get() + 1));
    f();
    let depth = BATCH_DEPTH.with(|d| {
        d.set(d.get() - 1);
        d.get()
    });
    if depth == 0 {
        flush_pending();
    }
}

/// Run `f` without tracking signal reads in the enclosing observer.
pub fn untrack<T>(f: impl FnOnce() -> T) -> T {
    let prev = set_current_observer(None);
    let result = f();
    set_current_observer(prev);
    result
}

/// Owns effects; all are disposed when the root is dropped.
pub struct Root {
    effects: RefCell<Vec<EffectHandle>>,
}

impl Root {
    pub fn new() -> Self {
        Root {
            effects: RefCell::new(Vec::new()),
        }
    }
    pub fn create_effect(&self, compute: impl FnMut() -> Option<Box<dyn FnOnce()>> + 'static) {
        let handle = create_effect(compute);
        self.effects.borrow_mut().push(handle);
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        for handle in self.effects.borrow_mut().drain(..) {
            handle.dispose();
        }
    }
}

impl Default for Root {
    fn default() -> Self {
        Root::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_basic() {
        let (count, set_count) = create_signal(0);
        assert_eq!(count.get(), 0);
        set_count.set(5);
        assert_eq!(count.get(), 5);
    }

    #[test]
    fn signal_update() {
        let (count, set_count) = create_signal(0);
        set_count.update(|v| *v + 1);
        assert_eq!(count.get(), 1);
        set_count.update(|v| *v * 2);
        assert_eq!(count.get(), 2);
    }

    #[test]
    fn signal_unchanged_does_not_notify() {
        let (count, set_count) = create_signal(0);
        let runs = Rc::new(Cell::new(0));
        let runs_c = runs.clone();
        let _h = create_effect(move || {
            runs_c.set(runs_c.get() + 1);
            let _ = count.get();
            None
        });
        set_count.set(0); // unchanged
        assert_eq!(runs.get(), 1);
        set_count.set(1);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn memo_basic() {
        let (count, set_count) = create_signal(2);
        let doubled = create_memo(move || count.get() * 2);
        assert_eq!(doubled.get(), 4);
        set_count.set(3);
        assert_eq!(doubled.get(), 6);
    }

    #[test]
    fn memo_caches() {
        let (count, set_count) = create_signal(2);
        let call_count = Rc::new(Cell::new(0));
        let cc = call_count.clone();
        let doubled = create_memo(move || {
            cc.set(cc.get() + 1);
            count.get() * 2
        });
        assert_eq!(doubled.get(), 4);
        assert_eq!(doubled.get(), 4);
        assert_eq!(call_count.get(), 1);
        set_count.set(3);
        assert_eq!(doubled.get(), 6);
        assert_eq!(call_count.get(), 2);
    }

    #[test]
    fn effect_basic() {
        let (count, set_count) = create_signal(0);
        let values = Rc::new(RefCell::new(Vec::new()));
        let vc = values.clone();
        let _h = create_effect(move || {
            vc.borrow_mut().push(count.get());
            None
        });
        assert_eq!(*values.borrow(), vec![0]);
        set_count.set(1);
        assert_eq!(*values.borrow(), vec![0, 1]);
        set_count.set(2);
        assert_eq!(*values.borrow(), vec![0, 1, 2]);
    }

    #[test]
    fn effect_cleanup_runs_before_rerun_and_on_dispose() {
        let (count, set_count) = create_signal(0);
        let cleanups = Rc::new(RefCell::new(Vec::new()));
        let cc = cleanups.clone();
        let h = create_effect(move || {
            let c = count.get();
            let cc = cc.clone();
            Some(Box::new(move || cc.borrow_mut().push(c)) as Box<dyn FnOnce()>)
        });
        assert!(cleanups.borrow().is_empty());
        set_count.set(1);
        assert_eq!(*cleanups.borrow(), vec![0]);
        h.dispose();
        assert_eq!(*cleanups.borrow(), vec![0, 1]); // cleanup of last run
    }

    #[test]
    fn effect_dispose() {
        let (count, set_count) = create_signal(0);
        let values = Rc::new(RefCell::new(Vec::new()));
        let vc = values.clone();
        let handle = create_effect(move || {
            vc.borrow_mut().push(count.get());
            None
        });
        set_count.set(1);
        assert_eq!(*values.borrow(), vec![0, 1]);
        handle.dispose();
        set_count.set(2);
        assert_eq!(*values.borrow(), vec![0, 1]);
    }

    #[test]
    fn root_disposes_effects() {
        let (count, set_count) = create_signal(0);
        let values = Rc::new(RefCell::new(Vec::new()));
        {
            let root = Root::new();
            let vc = values.clone();
            root.create_effect(move || {
                vc.borrow_mut().push(count.get());
                None
            });
            set_count.set(1);
            assert_eq!(*values.borrow(), vec![0, 1]);
        }
        set_count.set(2);
        assert_eq!(*values.borrow(), vec![0, 1]);
    }

    #[test]
    fn untracked() {
        let (count, set_count) = create_signal(0);
        let values = Rc::new(RefCell::new(Vec::new()));
        let vc = values.clone();
        let _h = create_effect(move || {
            let v = untrack(|| count.get());
            vc.borrow_mut().push(v);
            None
        });
        assert_eq!(*values.borrow(), vec![0]);
        set_count.set(1);
        assert_eq!(*values.borrow(), vec![0]); // never subscribed
    }

    #[test]
    fn diamond_memo() {
        let (a, set_a) = create_signal(1);
        let a2 = a.clone();
        let b = create_memo(move || a.get() + 1);
        let c = create_memo(move || a2.get() * 2);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sc = seen.clone();
        let _h = create_effect(move || {
            sc.borrow_mut().push(b.get() + c.get());
            None
        });
        set_a.set(2);
        // b=3, c=4 => 7, exactly one additional (glitch-free) run.
        assert_eq!(*seen.borrow(), vec![4, 7]);
    }

    #[test]
    fn diamond_no_glitch_runs() {
        // Phase 7: effect reads the signal AND both derived memos.
        // Every observed tuple must be mutually consistent, and the
        // effect must run exactly once per set.
        let (a, set_a) = create_signal(1);
        let a2 = a.clone();
        let a3 = a.clone();
        let b = create_memo(move || a2.get() + 1);
        let c = create_memo(move || a3.get() * 10);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sc = seen.clone();
        let ac = a.clone();
        let bc = b.clone();
        let cc = c.clone();
        let _h = create_effect(move || {
            sc.borrow_mut().push((ac.get(), bc.get(), cc.get()));
            None
        });
        set_a.set(2);
        set_a.set(3);
        assert_eq!(
            *seen.borrow(),
            vec![(1, 2, 10), (2, 3, 20), (3, 4, 30)],
            "every run consistent, no stale-memo glitch, no duplicate runs"
        );
    }

    #[test]
    fn chained_memo_no_glitch() {
        let (a, set_a) = create_signal(1);
        let m1 = create_memo(move || a.get() + 1);
        let m1c = m1.clone();
        let m2 = create_memo(move || m1c.get() * 2);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let sc = seen.clone();
        let m2c = m2.clone();
        let _h = create_effect(move || {
            sc.borrow_mut().push(m2c.get());
            None
        });
        set_a.set(10);
        assert_eq!(*seen.borrow(), vec![4, 22]);
    }

    #[test]
    fn batch_defers_and_dedups() {
        let (a, set_a) = create_signal(0);
        let runs = Rc::new(Cell::new(0));
        let seen = Rc::new(Cell::new(0));
        let rc = runs.clone();
        let sc = seen.clone();
        let ac = a.clone();
        let _h = create_effect(move || {
            rc.set(rc.get() + 1);
            sc.set(ac.get());
            None
        });
        assert_eq!(runs.get(), 1);
        batch(|| {
            set_a.set(1);
            set_a.set(2);
            batch(|| set_a.set(3));
            assert_eq!(runs.get(), 1, "no runs inside batch");
        });
        assert_eq!(runs.get(), 2, "one deduped run after batch");
        assert_eq!(seen.get(), 3, "effect observes final value");
    }

    #[test]
    fn get_returns_owned_clone_usable_across_set() {
        let (s, set_s) = create_signal(String::from("one"));
        let held = s.get(); // owned String, sound across set()
        set_s.set(String::from("two"));
        assert_eq!(held, "one");
        assert_eq!(s.get(), "two");
        // with() borrows without Clone bound on the value type usage.
        assert_eq!(s.with(|v| v.len()), 3);
    }

    #[test]
    fn disposed_effect_does_not_leak_run() {
        // Regression: disposed observer dropped from signal will not run drafts.
        let (s, set_s) = create_signal(0);
        let runs = Rc::new(Cell::new(0));
        {
            let r = runs.clone();
            let root = Root::new();
            root.create_effect(move || {
                r.set(r.get() + 1);
                let _ = s.get();
                None
            });
            set_s.set(1);
            assert_eq!(runs.get(), 2);
        }
        set_s.set(2);
        set_s.set(3);
        assert_eq!(runs.get(), 2);
    }
}
