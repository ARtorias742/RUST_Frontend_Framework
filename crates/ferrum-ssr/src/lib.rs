// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! # ferrum-ssr
//!
//! Server-side rendering: turn a [`VNode`] tree into HTML without a DOM.
//!
//! Components, hooks (state/reducer/memo/ref/context/id), fragments and
//! context providers are evaluated exactly once. Effects are **not** run
//! (they are client-only); the SSR pass is pure and side-effect free.
//!
//! ```ignore
//! let html = ferrum_ssr::render_to_string(&rsx! { h1 { "Hello" } });
//! let page = ferrum_ssr::render_document("Home", &html);
//! ```
//!
//! For streaming, [`render_chunks`] splits a top-level fragment into chunks
//! and [`render_stream`] writes them with a flush per chunk (the transport
//! can forward each chunk as it arrives).

use ferrum_core::hooks::{render_with, EffectQueue, Instance};
use ferrum_core::{AttrValue, VNode};
use std::rc::Rc;

/// Render a VNode tree to an HTML string.
pub fn render_to_string(vnode: &VNode) -> String {
    let mut out = String::new();
    write_node(vnode, &mut out);
    out
}

/// Render a VNode tree to any `std::io::Write` (file, socket, response body).
pub fn render_to_writer<W: std::io::Write>(vnode: &VNode, out: &mut W) -> std::io::Result<()> {
    out.write_all(render_to_string(vnode).as_bytes())
}

/// Split a tree into streamable chunks. A top-level fragment becomes one
/// chunk per child; anything else is a single chunk.
pub fn render_chunks(vnode: &VNode) -> Vec<String> {
    match vnode {
        VNode::Fragment(children) => children.iter().map(render_to_string).collect(),
        _ => vec![render_to_string(vnode)],
    }
}

/// Write chunks to `out`, flushing after each one.
pub fn render_stream<W: std::io::Write>(vnode: &VNode, out: &mut W) -> std::io::Result<()> {
    for chunk in render_chunks(vnode) {
        out.write_all(chunk.as_bytes())?;
        out.flush()?;
    }
    Ok(())
}

/// Render a complete HTML document (doctype, head, title, scoped styles).
/// Title/meta/link entries registered via `ferrum_core::head` during the
/// body render are emitted here (a registered title overrides `title`).
pub fn render_document(title: &str, body: &str) -> String {
    render_document_with_state(title, body, None)
}

/// Like [`render_document`], plus an optional hydration-state JSON string
/// embedded as `<script id="ferrum-data" type="application/json">`.
/// The caller serializes (e.g. `serde_json::to_string`); `<` is escaped
/// to `\u003c` so the payload cannot break out of the script element.
pub fn render_document_with_state(title: &str, body: &str, state_json: Option<&str>) -> String {
    let styles = format!(
        "{}\n{}",
        ferrum_styling::base_css(),
        ferrum_styling::stylesheet()
    );
    let entries = ferrum_core::head::head_entries();
    let doc_title = entries
        .iter()
        .find_map(|e| match e {
            ferrum_core::HeadEntry::Title(t) => Some(t.as_str()),
            _ => None,
        })
        .unwrap_or(title);
    let mut head_extra = String::new();
    for e in &entries {
        match e {
            ferrum_core::HeadEntry::Title(_) => {}
            ferrum_core::HeadEntry::Meta {
                name,
                content,
                property,
            } => {
                let attr = if *property { "property" } else { "name" };
                head_extra.push_str(&format!(
                    "<meta {attr}=\"{}\" content=\"{}\" />\n",
                    escape_attr(name),
                    escape_attr(content)
                ));
            }
            ferrum_core::HeadEntry::Link { rel, href } => {
                head_extra.push_str(&format!(
                    "<link rel=\"{}\" href=\"{}\" />\n",
                    escape_attr(rel),
                    escape_attr(href)
                ));
            }
        }
    }
    let state_script = match state_json {
        Some(json) => format!(
            "<script id=\"ferrum-data\" type=\"application/json\">{}</script>\n",
            json.replace('<', "\\u003c")
        ),
        None => String::new(),
    };
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\" />\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n\
         <title>{}</title>\n{head_extra}<style id=\"ferrum-styles\">{}</style>\n</head>\n\
         <body><div id=\"app\">{}</div>{state_script}</body>\n</html>\n",
        escape_text(doc_title),
        styles,
        body,
        head_extra = head_extra,
        state_script = state_script,
    )
}

/// Render a matched route (target + params + nested outlet).
pub fn render_route(m: &ferrum_router::RouteMatch) -> String {
    let vnode = (m.target).render(&m.params, m.outlet.clone());
    render_to_string(&vnode)
}

// ---------------------------------------------------------------------------
// Node writer
// ---------------------------------------------------------------------------

fn write_node<W: std::fmt::Write>(vnode: &VNode, out: &mut W) {
    match vnode {
        VNode::Element(e) => {
            let _ = write!(out, "<{}", e.tag);
            for (name, value) in &e.attrs {
                match value {
                    AttrValue::Bool(true) => {
                        let _ = write!(out, " {}", name);
                    }
                    AttrValue::Bool(false) => {}
                    _ => {
                        let _ = write!(out, " {}=\"{}\"", name, escape_attr(&value.to_string()));
                    }
                }
            }
            let _ = out.write_char('>');
            if is_void(&e.tag) {
                return;
            }
            for child in &e.children {
                write_node(child, out);
            }
            let _ = write!(out, "</{}>", e.tag);
        }
        VNode::Text(text) => {
            let _ = out.write_str(&escape_text(text));
        }
        VNode::Component(c) => {
            // Fresh instance per SSR pass; effects are discarded.
            // Panics are caught into the innermost error boundary
            // (Phase 3); without one they propagate as before.
            let instance = Instance::new(c.name);
            let effects: EffectQueue = Rc::new(std::cell::RefCell::new(Vec::new()));
            match ferrum_core::hooks::catch_unwind_render(|| {
                render_with(&instance, Rc::new(|| {}), effects, || c.props.render())
            }) {
                Ok(rendered) => write_node(&rendered, out),
                Err(_) => { /* boundary records it; render nothing here */ }
            }
        }
        VNode::ErrorBoundary(b) => {
            // Buffer the subtree: on a caught panic the fallback
            // replaces it wholesale (no partial HTML leaks out).
            let frame = Rc::new(ferrum_core::hooks::BoundaryFrame::new());
            ferrum_core::hooks::push_error_boundary(frame.clone());
            let mut buf = String::new();
            for child in &b.children {
                write_node(child, &mut buf);
            }
            ferrum_core::hooks::pop_error_boundary();
            let caught = frame.error.borrow_mut().take();
            match caught {
                Some(msg) => {
                    if let Some(on_error) = &b.on_error {
                        on_error(&msg);
                    }
                    let fb = (b.fallback)(&msg);
                    write_node(&fb, out);
                }
                None => {
                    let _ = out.write_str(&buf);
                }
            }
        }
        VNode::Suspense(b) => {
            // SSR suspense (alpha): children are rendered into a buffer;
            // if anything suspends, the fallback is written inline.
            // Deferred/out-of-order streaming of suspended subtrees is
            // NOT implemented — `render_stream` chunks do not wait for
            // suspended boundaries. Hydration then starts from the
            // fallback and swaps in content once data arrives.
            let frame = Rc::new(ferrum_core::hooks::SuspenseFrame::new());
            ferrum_core::hooks::push_suspense_boundary(frame.clone());
            let mut buf = String::new();
            for child in &b.children {
                write_node(child, &mut buf);
            }
            ferrum_core::hooks::pop_suspense_boundary();
            if frame.suspended.get() {
                write_node(&b.fallback, out);
            } else {
                let _ = out.write_str(&buf);
            }
        }
        VNode::Fragment(children) => {
            for child in children {
                write_node(child, out);
            }
        }
        VNode::Provider(p) => {
            ferrum_core::hooks::push_provider(p.ctx_id, p.value.clone());
            for child in &p.children {
                write_node(child, out);
            }
            ferrum_core::hooks::pop_provider();
        }
        VNode::Portal(p) => {
            // SSR portal (alpha): children are rendered inline at the
            // logical position. Client hydration hydrates them in place
            // and then moves the DOM nodes into the resolved target
            // element (see TreeRenderer::hydrate_vnode). Without
            // hydration (e.g. static HTML) the content simply appears
            // inline — no lost content, position differs from CSR.
            for child in &p.children {
                write_node(child, out);
            }
        }
        VNode::Empty => {}
    }
}

fn is_void(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}

fn escape_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(c),
        }
    }
    out
}
