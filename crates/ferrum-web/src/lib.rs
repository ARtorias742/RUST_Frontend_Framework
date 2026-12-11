// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! # ferrum-web
//!
//! Web renderer: a [`Renderer`] backend over `web-sys` + the shared
//! [`TreeRenderer`] reconciler, plus [`AppHandle`], the host that owns the
//! render loop and flushes effects after each commit.
//!
//! ## Event model (Phase 3 justification)
//!
//! Listeners are **per-node** (one `Closure` per element+event), not
//! delegated at the root. Rationale for the alpha: listener lifecycle is
//! then trivially correct — unmount removes exactly the closures it
//! added (verified by a 50× mount/unmount browser test; a wrong-name
//! removal bug here was found and fixed in Phase 3) — and handlers
//! receive the real DOM event via `FerrumEvent` payload downcast.
//! Delegation becomes worthwhile only if profiling shows listener-count
//! overhead matters more than capturing/bubbling semantics we would
//! have to define ourselves; revisit then. Consequences today:
//! `preventDefault`/`stopPropagation` are applied from `FerrumEvent`
//! flags after the handler returns, but there is no synthetic bubble
//! chain to stop (each node's handler is independent). **Passive
//! listeners are not supported yet** (no options plumbed through the
//! `Renderer` trait); composition/IME events work as ordinary
//! per-node listeners (`oncompositionstart`, …) with no special
//! handling. Controlled inputs set the `value` property on update
//! without cursor/selection preservation — known gap.

use ferrum_core::hooks::EffectQueue;
use ferrum_core::{AttrValue, FerrumEvent, VNode};
use ferrum_reconciler::{HydrationStats, ListenerHandle, NodeType, Renderer, TreeRenderer};
#[cfg(feature = "router")]
use ferrum_router::History;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Element, Event, Node};

#[cfg(feature = "ext")]
pub mod ext;
#[cfg(feature = "idb")]
pub mod idb;
#[cfg(feature = "ext")]
pub use ext::{
    focus_node_ref, node_ref, storage_available, storage_get, storage_remove, storage_set,
};

/// The `web-sys` DOM backend.
pub struct WebBackend;

fn document() -> web_sys::Document {
    web_sys::window()
        .expect("no window")
        .document()
        .expect("no document")
}

fn as_element(node: &Node) -> &Element {
    node.dyn_ref::<Element>()
        .expect("backend node is not an element")
}

impl Renderer for WebBackend {
    type Node = Node;

    fn create_element(&self, tag: &str) -> Node {
        document()
            .create_element(tag)
            .expect("create_element")
            .into()
    }

    fn create_text(&self, text: &str) -> Node {
        document().create_text_node(text).into()
    }

    fn set_attribute(&self, node: &Node, name: &str, value: &str) {
        as_element(node).set_attribute(name, value).ok();
        #[cfg(feature = "ext")]
        if name == "data-ferrum-ref" {
            if let Some(el) = node.dyn_ref::<Element>() {
                ext::register_node_ref(value, el);
            }
        }
    }

    fn set_property(&self, node: &Node, name: &str, value: &AttrValue) {
        // Controlled inputs (Phase 3 leftover): preserve cursor
        // selection across value writes. Only for <input value=…>.
        if name == "value" {
            if let Some(input) = node.dyn_ref::<web_sys::HtmlInputElement>() {
                let sel = (
                    input.selection_start().ok().flatten(),
                    input.selection_end().ok().flatten(),
                );
                let js = attr_to_js(value);
                let _ = js_sys::Reflect::set(node.as_ref(), &name.into(), &js);
                if let (Some(start), Some(end)) = sel {
                    let _ = input.set_selection_range(start, end);
                }
                return;
            }
        }
        let js = attr_to_js(value);
        let _ = js_sys::Reflect::set(node.as_ref(), &name.into(), &js);
    }

    fn remove_attribute(&self, node: &Node, name: &str) {
        #[cfg(feature = "ext")]
        if name == "data-ferrum-ref" {
            if let Some(el) = node.dyn_ref::<Element>() {
                ext::unregister_node_ref(el);
            }
        }
        as_element(node).remove_attribute(name).ok();
    }

    fn set_text(&self, node: &Node, text: &str) {
        node.set_node_value(Some(text));
    }

    fn append_child(&self, parent: &Node, child: &Node) {
        parent.append_child(child).ok();
    }

    fn insert_before(&self, parent: &Node, child: &Node, reference: Option<&Node>) {
        parent.insert_before(child, reference).ok();
    }

    fn remove_child(&self, parent: &Node, child: &Node) {
        #[cfg(feature = "ext")]
        if let Some(el) = child.dyn_ref::<Element>() {
            if el.get_attribute("data-ferrum-ref").is_some() {
                ext::unregister_node_ref(el);
            }
        }
        parent.remove_child(child).ok();
    }

    fn next_sibling(&self, node: &Node) -> Option<Node> {
        node.next_sibling()
    }

    fn node_eq(a: &Node, b: &Node) -> bool {
        a == b
    }

    fn node_type(&self, node: &Node) -> NodeType {
        if node.node_type() == web_sys::Node::ELEMENT_NODE {
            if let Some(el) = node.dyn_ref::<Element>() {
                return NodeType::Element(el.tag_name().to_lowercase());
            }
        }
        if node.node_type() == web_sys::Node::TEXT_NODE {
            return NodeType::Text(node.node_value().unwrap_or_default());
        }
        NodeType::Other
    }

    fn first_child(&self, node: &Node) -> Option<Node> {
        node.first_child()
    }

    fn replace_child(&self, parent: &Node, old: &Node, new: &Node) {
        parent.replace_child(new, old).ok();
    }

    fn portal_target(&self, _from: &Node, target: &str) -> Option<Node> {
        // Phase 7 portals: resolve by element id anywhere in the document.
        document().get_element_by_id(target).map(Into::into)
    }

    fn add_listener(
        &self,
        node: &Node,
        name: &str,
        handler: ferrum_core::EventHandler,
    ) -> ListenerHandle {
        let closure = Closure::<dyn FnMut(Event)>::new(move |ev: Event| {
            let key = ev.dyn_ref::<web_sys::KeyboardEvent>().map(|k| k.key());
            let fev = FerrumEvent::with_key(ev.type_(), key, Box::new(ev.clone()));
            handler(&fev);
            // Apply FerrumEvent flags to the real DOM event (Phase 3).
            if fev.default_prevented() {
                ev.prevent_default();
            }
            if fev.propagation_stopped() {
                ev.stop_propagation();
            }
        });
        let function: &js_sys::Function = closure.as_ref().unchecked_ref();
        // DOM event types have no `on` prefix: `onclick` -> `click`.
        // Alpha convention: a trailing "_passive" (e.g. `onscroll_passive`)
        // registers a passive listener and is stripped before use.
        let (event, passive) = match name.strip_suffix("_passive") {
            Some(stripped) => (stripped.strip_prefix("on").unwrap_or(stripped), true),
            None => (name.strip_prefix("on").unwrap_or(name), false),
        };
        if passive {
            let opts = web_sys::AddEventListenerOptions::new();
            opts.set_passive(true);
            let target: &web_sys::EventTarget = node.unchecked_ref();
            target
                .add_event_listener_with_callback_and_add_event_listener_options(
                    event, function, &opts,
                )
                .expect("add_event_listener (passive)");
        } else {
            node.add_event_listener_with_callback(event, function)
                .expect("add_event_listener");
        }
        ListenerHandle(Box::new((name.to_string(), closure)))
    }

    fn remove_listener(&self, node: &Node, handle: ListenerHandle) {
        let boxed = handle
            .0
            .downcast::<(String, Closure<dyn FnMut(Event)>)>()
            .expect("listener handle type");
        let (name, closure) = *boxed;
        let function: &js_sys::Function = closure.as_ref().unchecked_ref();
        // Must strip the `on` prefix exactly like add_listener does
        // (Phase 3 leak fix: removing "onclick" left the "click"
        // listener attached to the DOM node).
        let event = name
            .strip_suffix("_passive")
            .map(|s| s.strip_prefix("on").unwrap_or(s))
            .unwrap_or_else(|| name.strip_prefix("on").unwrap_or(&name));
        node.remove_event_listener_with_callback(event, function)
            .ok();
        drop(closure);
    }
}

fn attr_to_js(value: &AttrValue) -> wasm_bindgen::JsValue {
    match value {
        AttrValue::Str(s) => wasm_bindgen::JsValue::from_str(s),
        AttrValue::Bool(b) => wasm_bindgen::JsValue::from_bool(*b),
        AttrValue::Int(i) => wasm_bindgen::JsValue::from_f64(*i as f64),
        AttrValue::Float(x) => wasm_bindgen::JsValue::from_f64(*x),
    }
}

// ---------------------------------------------------------------------------
// BrowserHistory
// ---------------------------------------------------------------------------

/// Browser history backed by `history.pushState` + `popstate`.
#[cfg(feature = "router")]
type Subs = Rc<RefCell<Vec<Rc<dyn Fn()>>>>;

#[cfg(feature = "router")]
pub struct BrowserHistory {
    subs: Subs,
}

#[cfg(feature = "router")]
impl BrowserHistory {
    pub fn new() -> Rc<Self> {
        let history = Rc::new(BrowserHistory {
            subs: Rc::new(RefCell::new(Vec::new())),
        });
        // popstate -> notify subscribers (kept alive by the closure).
        let subs = history.subs.clone();
        let closure = Closure::<dyn FnMut(Event)>::new(move |_| {
            for cb in subs.borrow().iter() {
                cb();
            }
        });
        let function: &js_sys::Function = closure.as_ref().unchecked_ref();
        web_sys::window()
            .expect("no window")
            .add_event_listener_with_callback("popstate", function)
            .expect("add popstate listener");
        closure.forget(); // lives for the page lifetime
        history
    }
}

#[cfg(feature = "router")]
impl History for BrowserHistory {
    fn current(&self) -> String {
        web_sys::window()
            .expect("no window")
            .location()
            .pathname()
            .unwrap_or_else(|_| "/".to_string())
    }

    fn push(&self, url: &str) {
        let window = web_sys::window().expect("no window");
        window
            .history()
            .expect("no history")
            .push_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(url))
            .expect("push_state");
    }

    fn replace(&self, url: &str) {
        let window = web_sys::window().expect("no window");
        window
            .history()
            .expect("no history")
            .replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(url))
            .expect("replace_state");
    }

    fn back(&self) {
        let _ = web_sys::window()
            .expect("no window")
            .history()
            .expect("no history")
            .back();
    }

    fn subscribe(&self, cb: Rc<dyn Fn()>) {
        self.subs.borrow_mut().push(cb);
    }
}

/// Convenience helpers on [`FerrumEvent`] for web handlers.
pub trait FerrumEventExt {
    /// Call `preventDefault()` on the underlying DOM event.
    fn prevent_default(&self);
    /// The event target, if it is an element.
    fn target_element(&self) -> Option<Element>;
    /// The target's value (input/select/textarea), if any.
    fn target_value(&self) -> Option<String>;
    /// Files selected in a file input (`<input type="file">`), if any.
    /// Empty when the target is not a file input or nothing is selected.
    fn target_files(&self) -> Vec<web_sys::File>;
}

impl FerrumEventExt for FerrumEvent {
    fn prevent_default(&self) {
        // Keep the renderer-agnostic flag in sync (inherent method).
        FerrumEvent::prevent_default(self);
        if let Some(ev) = self.downcast::<web_sys::Event>() {
            ev.prevent_default();
        }
    }

    fn target_element(&self) -> Option<Element> {
        self.downcast::<web_sys::Event>()?
            .target()?
            .dyn_into::<Element>()
            .ok()
    }

    fn target_value(&self) -> Option<String> {
        let el = self.target_element()?;
        if let Some(input) = el.dyn_ref::<web_sys::HtmlInputElement>() {
            return Some(input.value());
        }
        if let Some(select) = el.dyn_ref::<web_sys::HtmlSelectElement>() {
            return Some(select.value());
        }
        None
    }

    fn target_files(&self) -> Vec<web_sys::File> {
        let Some(el) = self.target_element() else {
            return Vec::new();
        };
        let Some(input) = el.dyn_ref::<web_sys::HtmlInputElement>() else {
            return Vec::new();
        };
        let Some(list) = input.files() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for i in 0..list.length() {
            if let Some(f) = list.item(i) {
                out.push(f);
            }
        }
        out
    }
}

// ---------------------------------------------------------------------------
// WebRenderer + AppHandle
// ---------------------------------------------------------------------------

/// Mounts and updates a [`VNode`] tree under a root DOM element.
pub struct WebRenderer {
    inner: TreeRenderer<WebBackend>,
}

impl WebRenderer {
    pub fn new(root: Element) -> Self {
        let effects: EffectQueue = Rc::new(RefCell::new(Vec::new()));
        WebRenderer {
            inner: TreeRenderer::new(WebBackend, root.into(), effects),
        }
    }

    pub fn set_re_render(&mut self, f: Rc<dyn Fn()>) {
        self.inner.set_re_render(f);
    }

    /// Render (mount or update) `vnode` under the root element.
    pub fn render(&mut self, vnode: &VNode) {
        self.inner.render(vnode);
    }

    /// Attach to existing DOM (server-rendered HTML) instead of mounting.
    pub fn hydrate(&mut self, vnode: &VNode) -> HydrationStats {
        self.inner.hydrate(vnode)
    }

    /// Run queued effects (call after `render`).
    pub fn flush_effects(&self) {
        self.inner.flush_effects();
    }

    /// The shared effect queue (cloned by the host before flushing, so an
    /// effect may re-enter the render loop without a `RefCell` conflict).
    pub fn effects(&self) -> &EffectQueue {
        self.inner.effects()
    }

    /// Unmount everything (effect cleanups run).
    pub fn unmount(&mut self) {
        self.inner.unmount();
    }
}

struct AppInner {
    renderer: WebRenderer,
    render_fn: Option<Box<dyn FnMut() -> VNode>>,
    depth: usize,
}

/// Cheaply-cloneable handle that owns the renderer and a user render closure.
///
/// Call [`AppHandle::render`] once to mount, then call [`AppHandle::re_render`]
/// from event handlers or state setters to update. Hooks (Phase 3) use this
/// re-render path via a `Weak` link — no `Rc` cycles.
#[derive(Clone)]
pub struct AppHandle {
    inner: Rc<RefCell<AppInner>>,
}

/// Inject (or update) the `<style id="ferrum-styles">` tag with the current
/// scoped stylesheet (all `css!`/`css()` rules registered so far).
#[cfg(feature = "styling")]
pub fn inject_style_tag(document: &web_sys::Document) {
    let style_el = match document.get_element_by_id("ferrum-styles") {
        Some(el) => el,
        None => {
            let el = document.create_element("style").expect("create style");
            el.set_id("ferrum-styles");
            document
                .head()
                .expect("no head")
                .append_child(&el)
                .expect("append style");
            el
        }
    };
    style_el.set_text_content(Some(&format!(
        "{}\n{}",
        ferrum_styling::base_css(),
        ferrum_styling::stylesheet()
    )));
}

#[cfg(feature = "styling")]
thread_local! {
    static STYLE_VERSION: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Re-inject the style tag if new `css!` rules were registered since the
/// last sync (cheap: only touches the DOM when the registry changed).
#[cfg(feature = "styling")]
fn sync_styles() {
    let v = ferrum_styling::registry_version();
    STYLE_VERSION.with(|sv| {
        if sv.get() != v {
            sv.set(v);
            inject_style_tag(&document());
        }
    });
}

#[cfg(not(feature = "styling"))]
fn sync_styles() {}

/// Apply the current theme's custom properties + `color-scheme` to
/// `<html>` so the whole page (body background, native controls,
/// scrollbars) follows light/dark toggles — ThemeRoot's own style
/// attribute only covers its subtree.
#[cfg(feature = "styling")]
fn sync_theme() {
    if let Some(theme) = ferrum_styling::current_theme() {
        let doc = document();
        if let Some(root) = doc.document_element() {
            let style = format!(
                "{};color-scheme:{}",
                theme.style_string(),
                theme.color_scheme()
            );
            let _ = root.set_attribute("style", &style);
        }
    }
}

#[cfg(not(feature = "styling"))]
fn sync_theme() {}

thread_local! {
    static MANAGED_HEAD: RefCell<Vec<Element>> = const { RefCell::new(Vec::new()) };
}

/// Apply `ferrum_core::head` entries to the document (title + managed
/// meta/link tags). Called after every commit by `AppHandle`.
/// Previously created managed tags are removed first.
#[cfg(feature = "head")]
fn sync_head() {
    use ferrum_core::HeadEntry;
    let entries = ferrum_core::head::head_entries();
    let doc = document();
    MANAGED_HEAD.with(|managed| {
        let mut managed = managed.borrow_mut();
        for el in managed.iter() {
            if let Some(parent) = el.parent_node() {
                let _ = parent.remove_child(el);
            }
        }
        managed.clear();
        if let Some(head) = doc.head() {
            // Adopt-or-replace: drop pre-existing (e.g. SSR-emitted)
            // meta/link tags with the same key so hydration does not
            // duplicate them. Walk via first_child/next_sibling
            // (no NodeList feature needed).
            let existing: Vec<Element> = {
                let mut v = Vec::new();
                let mut cur = head.first_child();
                while let Some(node) = cur {
                    if let Some(el) = node.dyn_ref::<Element>() {
                        v.push(el.clone());
                    }
                    cur = node.next_sibling();
                }
                v
            };
            for el in &existing {
                let tag = el.tag_name().to_lowercase();
                let dup = entries.iter().any(|e| match e {
                    HeadEntry::Meta { name, property, .. } => {
                        tag == "meta"
                            && el
                                .get_attribute(if *property { "property" } else { "name" })
                                .as_deref()
                                == Some(name.as_str())
                    }
                    HeadEntry::Link { rel, .. } => {
                        tag == "link" && el.get_attribute("rel").as_deref() == Some(rel.as_str())
                    }
                    HeadEntry::Title(_) => false,
                });
                if dup {
                    let _ = head.remove_child(el);
                }
            }
            for entry in &entries {
                match entry {
                    HeadEntry::Title(_) => {}
                    HeadEntry::Meta {
                        name,
                        content,
                        property,
                    } => {
                        if let Ok(el) = doc.create_element("meta") {
                            let attr = if *property { "property" } else { "name" };
                            let _ = el.set_attribute(attr, name);
                            let _ = el.set_attribute("content", content);
                            let _ = head.append_child(&el);
                            managed.push(el);
                        }
                    }
                    HeadEntry::Link { rel, href } => {
                        if let Ok(el) = doc.create_element("link") {
                            let _ = el.set_attribute("rel", rel);
                            let _ = el.set_attribute("href", href);
                            let _ = head.append_child(&el);
                            managed.push(el);
                        }
                    }
                }
            }
        }
    });
    if let Some(HeadEntry::Title(t)) = entries.iter().find(|e| matches!(e, HeadEntry::Title(_))) {
        doc.set_title(t);
    }
}

#[cfg(not(feature = "head"))]
fn sync_head() {}

/// Read hydration state embedded by the server
/// (`<script id="ferrum-data" type="application/json">`, see
/// `ferrum_axum::ssr_document`). Requires the `hydration-data` feature.
/// Returns `None` when absent or undecodable (caller falls back to
/// normal fetching).
#[cfg(feature = "hydration-data")]
pub fn hydration_data<T: serde::de::DeserializeOwned>() -> Option<T> {
    let el = document().get_element_by_id("ferrum-data")?;
    let text = el.text_content()?;
    serde_json::from_str(&text).ok()
}

/// Install a panic hook that forwards panics to `console.error`
/// (via `console_error_panic_hook`). Call once at app startup
/// (e.g. top of your `#[wasm_bindgen(start)]` fn); calling again is
/// a no-op (`set_once`).
///
/// Deliberately NOT called by [`AppHandle::new`]: installing global
/// hooks as a constructor side effect breaks test harnesses
/// (`wasm-bindgen-test` installs its own hook per test and panics
/// with "cannot modify the panic hook from a panicking thread" when
/// a caught boundary panic unwinds through it).
///
/// Note: under release `panic="abort"` the hook still runs before the
/// abort, but error boundaries cannot catch (see ferrum-core docs).
pub fn init_panic_hook() {
    #[cfg(target_arch = "wasm32")]
    console_error_panic_hook::set_once();
}

impl AppHandle {
    pub fn new(root: Element) -> Self {
        #[cfg(feature = "styling")]
        inject_style_tag(&document());
        let app = AppHandle {
            inner: Rc::new(RefCell::new(AppInner {
                renderer: WebRenderer::new(root),
                render_fn: None,
                depth: 0,
            })),
        };
        // Wire the hook re-render callback (Weak: no cycle).
        let weak = Rc::downgrade(&app.inner);
        let rr: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(inner) = weak.upgrade() {
                AppHandle::rerender(&inner);
            }
        });
        app.inner.borrow_mut().renderer.set_re_render(rr);
        app
    }

    /// Mount the tree produced by `f` and store `f` for future re-renders.
    pub fn render(&self, mut f: impl FnMut() -> VNode + 'static) {
        {
            let mut inner = self.inner.borrow_mut();
            let vnode = f();
            inner.render_fn = Some(Box::new(f));
            inner.renderer.render(&vnode);
        }
        sync_styles();
        sync_theme();
        sync_head();
        let effects = self.inner.borrow().renderer.effects().clone();
        ferrum_core::hooks::flush_effects(&effects);
    }

    /// Attach to server-rendered DOM instead of mounting fresh.
    pub fn hydrate(&self, mut f: impl FnMut() -> VNode + 'static) -> HydrationStats {
        let stats = {
            let mut inner = self.inner.borrow_mut();
            let vnode = f();
            inner.render_fn = Some(Box::new(f));
            inner.renderer.hydrate(&vnode)
        };
        if cfg!(debug_assertions) {
            for w in &stats.warnings {
                web_sys::console::warn_1(&wasm_bindgen::JsValue::from_str(w));
            }
        }
        sync_styles();
        sync_theme();
        sync_head();
        let effects = self.inner.borrow().renderer.effects().clone();
        ferrum_core::hooks::flush_effects(&effects);
        stats
    }

    /// Re-run the stored render closure and diff the result into the DOM.
    pub fn re_render(&self) {
        AppHandle::rerender(&self.inner);
    }

    /// Keep the app alive for the page lifetime.
    ///
    /// `AppHandle` unmounts on drop. A `#[wasm_bindgen(start)]` function
    /// returns immediately, so a local handle would unmount the tree as soon
    /// as `start` returns. Call `forget()` after the initial render (or store
    /// the handle in a `thread_local!`/`static`).
    pub fn forget(self) {
        std::mem::forget(self);
    }

    /// Unmount the tree (effect cleanups run).
    pub fn unmount(&self) {
        self.inner.borrow_mut().renderer.unmount();
    }

    fn rerender(inner: &Rc<RefCell<AppInner>>) {
        {
            let mut i = inner.borrow_mut();
            if i.depth >= 50 {
                panic!(
                    "Ferrum: maximum update depth exceeded (50 nested renders). \
                     An effect or state setter is updating state in a loop."
                );
            }
            i.depth += 1;
            let AppInner {
                renderer,
                render_fn,
                ..
            } = &mut *i;
            if let Some(f) = render_fn.as_mut() {
                let vnode = f();
                renderer.render(&vnode);
            }
        }
        sync_styles();
        sync_theme();
        sync_head();
        // Effects run after the commit borrow is dropped: they may re-enter
        // `rerender` (nested update) safely.
        let effects = inner.borrow().renderer.effects().clone();
        ferrum_core::hooks::flush_effects(&effects);
        inner.borrow_mut().depth -= 1;
    }
}

// ---------------------------------------------------------------------------
// Server-function client (Phase 4)
// ---------------------------------------------------------------------------
//
// Runtime for the `#[server]` macro's client stubs. See
// `ferrum_axum::server_fn_route` for the server side and the macro docs.

/// Client-side transport for `#[server]` functions.
/// (Feature `server-fn-client`; apps using `#[server]` must enable it.)
#[cfg(feature = "server-fn-client")]
pub mod client {
    use serde::de::DeserializeOwned;
    use serde::Serialize;

    /// POST `args` as JSON to `path` and decode the JSON response.
    ///
    /// Sends `x-ferrum-request: 1` (CSRF guard checked server-side by
    /// `ferrum_axum::server_fn_route`) and decodes a `Result<T, E>`
    /// wire payload. Transport failures become `Err(String)`.
    pub async fn call_server<A, T>(path: &str, args: &A) -> Result<T, String>
    where
        A: Serialize,
        T: DeserializeOwned,
    {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (path, args);
            panic!("ferrum server fn client stub called on a non-wasm target")
        }
        #[cfg(target_arch = "wasm32")]
        {
            call_server_wasm(path, args).await
        }
    }

    #[cfg(target_arch = "wasm32")]
    async fn call_server_wasm<A, T>(path: &str, args: &A) -> Result<T, String>
    where
        A: Serialize,
        T: DeserializeOwned,
    {
        use wasm_bindgen::JsCast;
        use wasm_bindgen_futures::JsFuture;

        let body = serde_json::to_string(args)
            .map_err(|e| format!("server fn {path}: args encode failed: {e}"))?;
        let headers = web_sys::Headers::new()
            .map_err(|e| format!("server fn {path}: headers failed: {e:?}"))?;
        headers
            .append("Content-Type", "application/json")
            .map_err(|e| format!("server fn {path}: header failed: {e:?}"))?;
        headers
            .append("x-ferrum-request", "1")
            .map_err(|e| format!("server fn {path}: header failed: {e:?}"))?;
        let init = web_sys::RequestInit::new();
        init.set_method("POST");
        init.set_headers(&headers);
        init.set_body(&wasm_bindgen::JsValue::from_str(&body));
        let request = web_sys::Request::new_with_str_and_init(path, &init)
            .map_err(|e| format!("server fn {path}: request failed: {e:?}"))?;
        let window = web_sys::window().ok_or_else(|| "server fn: no window".to_string())?;
        let promise = window.fetch_with_request(&request);
        let response = JsFuture::from(promise)
            .await
            .map_err(|e| format!("server fn {path}: fetch rejected: {e:?}"))?
            .dyn_into::<web_sys::Response>()
            .map_err(|_| format!("server fn {path}: bad response type"))?;
        let text_promise = response
            .text()
            .map_err(|e| format!("server fn {path}: text() failed: {e:?}"))?;
        let text_js = JsFuture::from(text_promise)
            .await
            .map_err(|e| format!("server fn {path}: body read failed: {e:?}"))?;
        let text = text_js
            .as_string()
            .ok_or_else(|| format!("server fn {path}: body not text"))?;
        serde_json::from_str(&text)
            .map_err(|e| format!("server fn {path}: response decode failed: {e}"))
    }
}

// ---------------------------------------------------------------------------
// WebSocket (feature `websocket`) & EventSource (feature `event-source`)
// ---------------------------------------------------------------------------

/// Message callback for socket/source messages.
pub type MessageHandler = std::rc::Rc<dyn Fn(String)>;

/// Live WebSocket connection. Dropping the handle drops the message
/// closure; call [`WebSocketHandle::close`] for a clean close frame.
#[cfg(feature = "websocket")]
pub struct WebSocketHandle {
    inner: web_sys::WebSocket,
    _on_message: Closure<dyn FnMut(web_sys::MessageEvent)>,
}

#[cfg(feature = "websocket")]
impl WebSocketHandle {
    /// Send a text frame.
    pub fn send(&self, text: &str) -> Result<(), wasm_bindgen::JsValue> {
        self.inner.send_with_str(text)
    }
    /// Close the connection.
    pub fn close(&self) {
        let _ = self.inner.close();
    }
    /// Underlying socket (readyState checks, binary sends, …).
    pub fn inner(&self) -> &web_sys::WebSocket {
        &self.inner
    }
}

/// Connect a WebSocket; `on_message` receives each text message.
/// (Binary messages are ignored by `as_string` filtering.)
#[cfg(feature = "websocket")]
pub fn websocket_connect(
    url: &str,
    on_message: MessageHandler,
) -> Result<WebSocketHandle, wasm_bindgen::JsValue> {
    let ws = web_sys::WebSocket::new(url)?;
    let closure =
        Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |ev: web_sys::MessageEvent| {
            if let Some(text) = ev.data().as_string() {
                on_message(text);
            }
        });
    ws.set_onmessage(Some(closure.as_ref().unchecked_ref()));
    Ok(WebSocketHandle {
        inner: ws,
        _on_message: closure,
    })
}

/// Live Server-Sent Events connection.
#[cfg(feature = "event-source")]
pub struct EventSourceHandle {
    inner: web_sys::EventSource,
    _on_message: Closure<dyn FnMut(web_sys::MessageEvent)>,
}

#[cfg(feature = "event-source")]
impl EventSourceHandle {
    /// Close the connection.
    pub fn close(&self) {
        self.inner.close();
    }
    /// Underlying source.
    pub fn inner(&self) -> &web_sys::EventSource {
        &self.inner
    }
}

/// Connect an `EventSource`; `on_message` receives each event’s data.
#[cfg(feature = "event-source")]
pub fn event_source_connect(
    url: &str,
    on_message: MessageHandler,
) -> Result<EventSourceHandle, wasm_bindgen::JsValue> {
    let source = web_sys::EventSource::new(url)?;
    let closure =
        Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |ev: web_sys::MessageEvent| {
            if let Some(text) = ev.data().as_string() {
                on_message(text);
            }
        });
    source.set_onmessage(Some(closure.as_ref().unchecked_ref()));
    Ok(EventSourceHandle {
        inner: source,
        _on_message: closure,
    })
}
