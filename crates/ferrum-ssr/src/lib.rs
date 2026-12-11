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
//!
//! Suspended [`Suspense`](ferrum_core::VNode::Suspense) boundaries render
//! their fallback inline in those single-pass APIs. For deferred /
//! out-of-order streaming (Phase 8), [`DeferredStream`] re-renders the tree
//! in passes: the shell carries each suspended fallback in a
//! `<div id="ferrum-seg-N">`, and once a boundary resolves a patch chunk
//! (`<template>` + inline script) swaps the resolved HTML into the shell
//! position. The caller "pumps" its executor between passes (e.g. drains a
//! `ferrum_data` queue executor); see [`DeferredStream`].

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

// ---------------------------------------------------------------------------
// Deferred (multi-pass) streaming for Suspense boundaries (Phase 8)
// ---------------------------------------------------------------------------

/// One suspense segment seen during a render pass.
#[derive(Debug, Clone)]
struct SegmentRecord {
    id: usize,
    suspended: bool,
    /// HTML written for the boundary's children when it did not suspend.
    resolved_html: String,
    /// The segment sat inside a discarded buffer (a suspended ancestor
    /// boundary, or an error boundary that caught) during this pass, so
    /// its fallback marker never reached the output.
    nested_discarded: bool,
}

struct DeferredPass {
    next_id: usize,
    records: Vec<SegmentRecord>,
}

thread_local! {
    static DEFERRED_PASSES: std::cell::RefCell<Vec<Rc<std::cell::RefCell<DeferredPass>>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn current_deferred_pass() -> Option<Rc<std::cell::RefCell<DeferredPass>>> {
    DEFERRED_PASSES.with(|s| s.borrow().last().cloned())
}

fn run_deferred_pass<F: FnOnce() -> VNode>(render: F) -> (String, Vec<SegmentRecord>) {
    let pass = Rc::new(std::cell::RefCell::new(DeferredPass {
        next_id: 0,
        records: Vec::new(),
    }));
    DEFERRED_PASSES.with(|s| s.borrow_mut().push(pass.clone()));
    let html = render_to_string(&render());
    DEFERRED_PASSES.with(|s| {
        s.borrow_mut().pop();
    });
    let records = std::mem::take(&mut pass.borrow_mut().records);
    (html, records)
}

/// Patch chunk swapping resolved content into a shell segment position.
fn segment_patch(id: usize, resolved_html: &str) -> String {
    format!(
        "<template id=\"ferrum-resolved-{id}\">{resolved_html}</template>\
         <script>(function(){{var s=document.getElementById(\"ferrum-seg-{id}\"),\
         t=document.getElementById(\"ferrum-resolved-{id}\");\
         if(t){{if(s){{s.replaceWith(...t.content.childNodes);}}t.remove();}}}})();</script>"
    )
}

/// Multi-pass streaming renderer for trees containing `Suspense`
/// boundaries (Phase 8). Single-pass [`render_stream`] writes fallbacks
/// inline and never revisits them; a `DeferredStream` drives the tree
/// through repeated render passes so boundaries that suspend on
/// not-yet-loaded data can be swapped in later, out of order.
///
/// # Protocol
///
/// 1. [`shell`](Self::shell) renders pass 1. Suspended boundaries emit
///    their fallback inside `<div id="ferrum-seg-N">` (visible until
///    patched — no-JS clients keep the fallback, like the inline
///    single-pass behaviour).
/// 2. Between passes the caller resolves outstanding work — its
///    executor queue, `ferrum_data` fetches, blocking I/O — then calls
///    [`next_patch`](Self::next_patch). Each newly resolved segment
///    yields a patch chunk: a `<template id="ferrum-resolved-N">` with
///    the resolved HTML plus a small inline script moving its nodes
///    into the fallback's position (React `$RC`-style). Patches are
///    id-addressed, so segments resolve out of order. Inline scripts
///    need a CSP allowing `'unsafe-inline'` for this chunk (or a nonce
///    injected by the transport); with scripts blocked the fallback
///    simply stays.
/// 3. Inner boundaries nested inside a suspended ancestor are only
///    announced once the ancestor resolves and its patch carries
///    their fallback marker into the document.
///
/// [`finish_with`](Self::finish_with) automates step 2 in a loop.
///
/// # Constraints (alpha)
///
/// - Segment ids are encounter-order positions. The render closure must
///   return the same-shaped tree on every pass (same boundaries, same
///   order); only the data below a boundary changes as it resolves.
/// - Each pass re-renders the whole tree from scratch (SSR instances
///   are already throwaway per pass; external state such as a
///   `ferrum_data::Client` cache is what carries progress between
///   passes). Very large trees pay a re-render per resolution batch.
/// - `<script>` elements inside resolved content stay inert inside
///   `<template>` (they are moved as nodes, not re-parsed).
/// - Hydration after patching matches the resolved content
///   positionally: `replaceWith` leaves the resolved nodes exactly
///   where the fallback segment stood.
pub struct DeferredStream {
    render: Box<dyn FnMut() -> VNode>,
    /// Segments whose fallback marker is in already-emitted output and
    /// which have not resolved yet (announcement order).
    announced: Vec<usize>,
    started: bool,
    complete: bool,
}

impl DeferredStream {
    /// Create a stream over a re-renderable tree factory.
    pub fn new(render: impl FnMut() -> VNode + 'static) -> Self {
        DeferredStream {
            render: Box::new(render),
            announced: Vec::new(),
            started: false,
            complete: false,
        }
    }

    fn pass(&mut self) -> (String, Vec<SegmentRecord>) {
        run_deferred_pass(&mut self.render)
    }

    /// Render pass 1 and return the shell chunk (write/flush it first).
    ///
    /// # Panics
    ///
    /// Panics if called twice.
    pub fn shell(&mut self) -> String {
        assert!(!self.started, "DeferredStream::shell called twice");
        self.started = true;
        let (html, records) = self.pass();
        self.announced = records
            .iter()
            .filter(|r| r.suspended && !r.nested_discarded)
            .map(|r| r.id)
            .collect();
        self.complete = records.iter().all(|r| !r.suspended);
        html
    }

    /// Re-render and return patch chunks for segments resolved since the
    /// last pass, or `None` when nothing new resolved (the caller should
    /// resolve more work and retry) or the stream is complete.
    ///
    /// # Panics
    ///
    /// Panics if called before [`shell`](Self::shell).
    pub fn next_patch(&mut self) -> Option<String> {
        assert!(self.started, "DeferredStream::next_patch before shell()");
        if self.complete {
            return None;
        }
        let (_html, records) = self.pass();
        let mut patches = String::new();
        let mut still: Vec<usize> = Vec::new();
        for id in std::mem::take(&mut self.announced) {
            match records.iter().find(|r| r.id == id) {
                Some(rec) if !rec.suspended => {
                    patches.push_str(&segment_patch(id, &rec.resolved_html));
                }
                Some(_) => still.push(id),
                // Segment vanished (tree shape changed): drop it rather
                // than patching a position that no longer exists.
                None => {}
            }
        }
        // Announce segments whose markers reached the document via a
        // patch emitted above (or that were nested-discarded before):
        // suspended in this pass and actually written into kept output.
        for rec in &records {
            if rec.suspended && !rec.nested_discarded && !still.contains(&rec.id) {
                still.push(rec.id);
            }
        }
        self.announced = still;
        self.complete = records.iter().all(|r| !r.suspended);
        if patches.is_empty() {
            None
        } else {
            Some(patches)
        }
    }

    /// Segments announced in the output but not yet resolved.
    pub fn pending_count(&self) -> usize {
        self.announced.len()
    }

    /// Whether a pass has seen no suspended boundary.
    pub fn is_complete(&self) -> bool {
        self.complete
    }

    /// Drive resolution until complete: repeatedly call `pump` (resolve
    /// outstanding executor work; return `false` when no work remains)
    /// and collect patches, for at most `max_passes` passes. Returns the
    /// concatenated patch chunks. If the budget runs out (or `pump`
    /// reports no work) with segments pending, those fallbacks stay in
    /// the shell — check [`is_complete`](Self::is_complete).
    ///
    /// # Panics
    ///
    /// Panics if called before [`shell`](Self::shell).
    pub fn finish_with(&mut self, mut pump: impl FnMut() -> bool, max_passes: usize) -> String {
        assert!(self.started, "DeferredStream::finish_with before shell()");
        let mut out = String::new();
        let mut passes = 0;
        while !self.complete && passes < max_passes {
            if !pump() {
                break;
            }
            passes += 1;
            if let Some(patch) = self.next_patch() {
                out.push_str(&patch);
            }
        }
        out
    }
}

/// Render a tree deferred-style in one call: shell + patches from
/// `finish_with(pump, max_passes)`, concatenated. Use
/// [`DeferredStream`] directly when chunks must be flushed as they
/// resolve. Equivalent single-pass output for non-suspending trees is
/// plain [`render_to_string`].
pub fn render_deferred(
    render: impl FnMut() -> VNode + 'static,
    pump: impl FnMut() -> bool,
    max_passes: usize,
) -> String {
    let mut stream = DeferredStream::new(render);
    let mut out = stream.shell();
    out.push_str(&stream.finish_with(pump, max_passes));
    out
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
            // Deferred passes: segments recorded inside a buffer that a
            // caught error discards must not be announced (Phase 8).
            let deferred = current_deferred_pass();
            let records_before = deferred
                .as_ref()
                .map(|p| p.borrow().records.len())
                .unwrap_or(0);
            let mut buf = String::new();
            for child in &b.children {
                write_node(child, &mut buf);
            }
            ferrum_core::hooks::pop_error_boundary();
            let caught = frame.error.borrow_mut().take();
            match caught {
                Some(msg) => {
                    if let Some(pass) = &deferred {
                        let mut p = pass.borrow_mut();
                        for rec in p.records.iter_mut().skip(records_before) {
                            rec.nested_discarded = true;
                        }
                    }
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
            // Deferred multi-pass streaming (Phase 8, `DeferredStream`)
            // wraps that fallback in a `ferrum-seg-N` segment div so a
            // later pass can patch resolved content into its place;
            // single-pass renders keep the plain inline fallback.
            // Segment ids are assigned at boundary entry (encounter
            // order is stable across passes for a stable tree shape).
            let deferred = current_deferred_pass();
            let seg_id = deferred.as_ref().map(|p| {
                let mut p = p.borrow_mut();
                let id = p.next_id;
                p.next_id += 1;
                id
            });
            let frame = Rc::new(ferrum_core::hooks::SuspenseFrame::new());
            ferrum_core::hooks::push_suspense_boundary(frame.clone());
            let mut buf = String::new();
            for child in &b.children {
                write_node(child, &mut buf);
            }
            ferrum_core::hooks::pop_suspense_boundary();
            let suspended = frame.suspended.get();
            if let (Some(pass), Some(id)) = (&deferred, seg_id) {
                let mut p = pass.borrow_mut();
                if suspended {
                    // This boundary's buffer (including any inner
                    // segments recorded under ids > ours) is discarded:
                    // those markers never reach the output this pass.
                    for rec in p.records.iter_mut().filter(|r| r.id > id) {
                        rec.nested_discarded = true;
                    }
                }
                p.records.push(SegmentRecord {
                    id,
                    suspended,
                    resolved_html: if suspended {
                        String::new()
                    } else {
                        buf.clone()
                    },
                    nested_discarded: false,
                });
            }
            if suspended {
                match seg_id {
                    Some(id) => {
                        let _ = write!(out, "<div id=\"ferrum-seg-{id}\">");
                        write_node(&b.fallback, out);
                        let _ = out.write_str("</div>");
                    }
                    None => write_node(&b.fallback, out),
                }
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
