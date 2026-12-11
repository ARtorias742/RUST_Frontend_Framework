// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Head/meta management (Phase 4).
//!
//! Components register `<title>`/`<meta>`/`<link>` entries during render:
//!
//! ```ignore
//! rsx! {
//!     Title { text: "Dashboard" }
//!     MetaTag { name: "description", content: "Your data" }
//!     LinkTag { rel: "canonical", href: "https://example.com/dash" }
//!     MetaTag { name: "og:title", content: "Dashboard", property: true }
//! }
//! ```
//!
//! Registration is a render-time side effect into a thread-local registry.
//! - SSR: `ferrum_ssr::render_document` emits the entries collected while
//!   rendering the body (render the body *before* calling it, as usual).
//! - CSR: `ferrum-web`'s `AppHandle` applies entries to `document` after
//!   every commit (title + managed meta/link tags).
//!
//! Last registration wins per key (title singleton; meta by
//! `(property, name)`; link by `rel`). Entries persist for the page
//! lifetime until replaced; call [`clear_head`] in tests.

use std::cell::RefCell;

use crate::{ComponentProps, VNode};

thread_local! {
    static ENTRIES: RefCell<Vec<HeadEntry>> = const { RefCell::new(Vec::new()) };
}

/// One `<head>` entry registered during render.
#[derive(Debug, Clone, PartialEq)]
pub enum HeadEntry {
    Title(String),
    /// `property=true` renders `property=` (Open Graph), else `name=`.
    Meta {
        name: String,
        content: String,
        property: bool,
    },
    Link {
        rel: String,
        href: String,
    },
}

/// Remove all registered entries (tests, route changes).
pub fn clear_head() {
    ENTRIES.with(|e| e.borrow_mut().clear());
}

/// All currently registered entries (clone).
pub fn head_entries() -> Vec<HeadEntry> {
    ENTRIES.with(|e| e.borrow().clone())
}

/// Register/replace the document title.
pub fn set_title(title: impl Into<String>) {
    let title = title.into();
    ENTRIES.with(|e| {
        let mut entries = e.borrow_mut();
        entries.retain(|en| !matches!(en, HeadEntry::Title(_)));
        entries.push(HeadEntry::Title(title));
    });
}

/// Register/replace a `<meta name=|property= …>` entry.
pub fn push_meta(name: impl Into<String>, content: impl Into<String>, property: bool) {
    let (name, content) = (name.into(), content.into());
    ENTRIES.with(|e| {
        let mut entries = e.borrow_mut();
        entries.retain(|en| !matches!(en, HeadEntry::Meta { name: n, property: p, .. } if *n == name && *p == property));
        entries.push(HeadEntry::Meta { name, content, property });
    });
}

/// Register/replace a `<link rel=… href=…>` entry.
pub fn push_link(rel: impl Into<String>, href: impl Into<String>) {
    let (rel, href) = (rel.into(), href.into());
    ENTRIES.with(|e| {
        let mut entries = e.borrow_mut();
        entries.retain(|en| !matches!(en, HeadEntry::Link { rel: r, .. } if *r == rel));
        entries.push(HeadEntry::Link { rel, href });
    });
}

/// `<title>` component: registers the document title, renders nothing.
/// (Manual `ComponentProps` impls — the `#[component]` macro emits
/// `::ferrum_core::…` paths that don't resolve inside ferrum-core itself.)
pub struct Title {
    pub text: String,
    /// Present so `rsx!` component syntax compiles; ignored.
    #[allow(dead_code)]
    pub children: Vec<VNode>,
}

impl ComponentProps for Title {
    fn render(&self) -> VNode {
        set_title(self.text.clone());
        VNode::Empty
    }
}

/// `<meta>` component: registers a meta tag, renders nothing.
/// Set `property: true` for Open Graph (`og:*`) tags.
pub struct MetaTag {
    pub name: String,
    pub content: String,
    pub property: bool,
    #[allow(dead_code)]
    pub children: Vec<VNode>,
}

impl ComponentProps for MetaTag {
    fn render(&self) -> VNode {
        push_meta(self.name.clone(), self.content.clone(), self.property);
        VNode::Empty
    }
}

/// `<link>` component: registers a link tag, renders nothing.
pub struct LinkTag {
    pub rel: String,
    pub href: String,
    #[allow(dead_code)]
    pub children: Vec<VNode>,
}

impl ComponentProps for LinkTag {
    fn render(&self) -> VNode {
        push_link(self.rel.clone(), self.href.clone());
        VNode::Empty
    }
}

/// Convenience: the currently registered title, if any.
pub fn current_title() -> Option<String> {
    ENTRIES.with(|e| {
        e.borrow().iter().find_map(|en| match en {
            HeadEntry::Title(t) => Some(t.clone()),
            _ => None,
        })
    })
}
