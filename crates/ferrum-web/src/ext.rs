// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Platform helpers (Phase 6): `localStorage`, node refs, file upload
//! access. WebSocket/SSE live in the `websocket`/`event-source`
//! feature modules in `lib.rs` (`client` submodule area).
//!
//! All functions here touch `window`/`document` and will panic on
//! non-wasm targets if called — they are browser-only by design.

use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::JsCast;
use web_sys::Element;

// ---------------------------------------------------------------------------
// localStorage
// ---------------------------------------------------------------------------

fn local_storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

/// Read a `localStorage` value, if present.
pub fn storage_get(key: &str) -> Option<String> {
    local_storage()?.get_item(key).ok().flatten()
}

/// Write a `localStorage` value. Returns `false` when storage is
/// unavailable or quota/permission errors occur (private mode, etc.).
pub fn storage_set(key: &str, value: &str) -> bool {
    match local_storage() {
        Some(s) => s.set_item(key, value).is_ok(),
        None => false,
    }
}

/// Remove a `localStorage` key.
pub fn storage_remove(key: &str) {
    if let Some(s) = local_storage() {
        let _ = s.remove_item(key);
    }
}

/// Whether `localStorage` is available.
pub fn storage_available() -> bool {
    local_storage().is_some()
}

// ---------------------------------------------------------------------------
// Node refs (web-only registry)
// ---------------------------------------------------------------------------
//
// There is no general `ref` prop in `rsx!` yet. Alpha mechanism: mark an
// element with `data-ferrum-ref="name"`; the web backend registers the
// element under that name on mount/hydration and unregisters on
// unmount. Read it after commit (e.g. in `use_effect`) with
// [`node_ref`]. Names must be unique in the document at a time.

thread_local! {
    static NODE_REFS: RefCell<HashMap<String, Element>> = RefCell::new(HashMap::new());
}

/// The element currently registered under `name`, if any.
pub fn node_ref(name: &str) -> Option<Element> {
    NODE_REFS.with(|m| m.borrow().get(name).cloned())
}

pub(crate) fn register_node_ref(name: &str, el: &Element) {
    NODE_REFS.with(|m| {
        m.borrow_mut().insert(name.to_string(), el.clone());
    });
}

pub(crate) fn unregister_node_ref(el: &Element) {
    NODE_REFS.with(|m| {
        let mut map = m.borrow_mut();
        map.retain(|_, v| !v.is_same_node(Some(&**el)));
    });
}

/// Focus the element registered under `name` (convenience for the
/// common menu/dialog/skip-link flow).
pub fn focus_node_ref(name: &str) -> bool {
    match node_ref(name) {
        Some(el) => {
            if let Some(elm) = el.dyn_ref::<web_sys::HtmlElement>() {
                let _ = elm.focus();
                true
            } else {
                false
            }
        }
        None => false,
    }
}
