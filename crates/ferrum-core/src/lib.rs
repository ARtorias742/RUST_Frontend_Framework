// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! # ferrum-core
//!
//! Core intermediate representation for the Ferrum frontend framework.
//!
//! This crate is renderer-agnostic: it defines the [`VNode`] tree that the
//! [`rsx!`] macro produces, the [`ComponentProps`] trait that `#[component]`
//! functions implement, stable list [`Key`]s, and the [`FerrumEvent`] type
//! that renderers wrap around platform events.
//!
//! A debug renderer ([`render_debug`]) is included so the IR can be inspected
//! without a DOM (Phase 1 gate).
//!
//! `rsx!` misuse is a compile error, not a runtime surprise (Phase 7
//! compile-fail doctests pin this):
//!
//! ```compile_fail
//! use ferrum_core::{rsx, VNode};
//! let _x: VNode = rsx! { div {
//! ```
//!
//! ```compile_fail
//! use ferrum_core::rsx;
//! let _x = rsx! { Portal {} { div {} } }; // Portal requires `to:`
//! ```
//!
//! ```compile_fail
//! use ferrum_core::rsx;
//! let _x = rsx! { Suspense {} { div {} } }; // Suspense requires `fallback:`
//! ```

mod debug;
mod event;
pub mod head;
pub mod hooks;
pub mod i18n;
mod key;
mod vnode;

pub use debug::render_debug;
pub use event::{EventHandler, FerrumEvent};
pub use head::{
    clear_head, current_title, head_entries, push_link, push_meta, set_title, HeadEntry, LinkTag,
    MetaTag, Title,
};
pub use hooks::{
    catch_unwind_render, current_re_render, flush_effects, panic_message, pop_error_boundary,
    pop_suspense_boundary, push_error_boundary, push_suspense_boundary, record_render_error,
    render_isolated, render_with, set_hook_observer, suspend, use_callback, use_context,
    use_custom_rc, use_effect, use_effect_every, use_id, use_memo, use_reducer, use_ref, use_state,
    BoundaryFrame, Context, EffectCleanup, EffectJob, EffectQueue, HookEvent, HookInfo,
    HookObserver, Instance, ReducerDispatch, StateSetter, SuspenseFrame,
};
pub use i18n::{i18n_context, i18n_provider, use_i18n, Catalog, Locale, Translator};
pub use key::Key;
pub use vnode::{
    AttrValue, ComponentProps, ErrorBoundaryNode, ErrorFallback, ErrorHandler, PortalNode,
    ProviderNode, SuspenseNode, VComponent, VElement, VNode,
};

// Re-export the proc macros so users only need to depend on `ferrum-core`.
pub use ferrum_macro::{component, rsx, server, Route};
