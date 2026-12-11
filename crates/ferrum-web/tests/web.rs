// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 2 gate: DOM renderer tests (run in a browser via wasm-bindgen-test).
//!
//! These require a browser driver (chromedriver/geckodriver) and
//! `wasm-bindgen-test-runner`; they cannot run in CI-less sandboxes.

use ferrum_core::{component, rsx};
use ferrum_web::{AppHandle, WebRenderer};
use wasm_bindgen::JsCast;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use web_sys::HtmlElement;

wasm_bindgen_test_configure!(run_in_browser);

fn fresh_root() -> web_sys::Element {
    let window = web_sys::window().unwrap();
    let document = window.document().unwrap();
    document
        .create_element("div")
        .unwrap()
        .dyn_into::<web_sys::HtmlElement>()
        .unwrap()
        .into()
}

fn text_of(el: &web_sys::Element) -> String {
    el.text_content().unwrap_or_default()
}

fn as_element(node: &web_sys::Node) -> web_sys::Element {
    node.dyn_ref::<web_sys::Element>().unwrap().clone()
}

fn html_of(node: &web_sys::Node) -> String {
    as_element(node).inner_html()
}

#[component]
fn Greeting(name: String) -> VNode {
    rsx! { span { class: "greeting", "Hello, {name}" } }
}

#[wasm_bindgen_test]
fn mounts_element_tree() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { div { class: "app", "hi" } });
    assert_eq!(root.inner_html(), "<div class=\"app\">hi</div>");
}

#[wasm_bindgen_test]
fn mounts_component() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { Greeting { name: "Ferrum" } });
    assert_eq!(
        root.inner_html(),
        "<span class=\"greeting\">Hello, Ferrum</span>"
    );
}

#[wasm_bindgen_test]
fn updates_text_in_place() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { p { "one" } });
    let p = root.first_child().unwrap();
    r.render(&rsx! { p { "two" } });
    assert_eq!(root.inner_html(), "<p>two</p>");
    // Same DOM node reused (identity preserved).
    assert_eq!(root.first_child().unwrap(), p);
}

#[wasm_bindgen_test]
fn updates_attrs() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { div { class: "a", id: "x" } });
    r.render(&rsx! { div { class: "b" } });
    assert_eq!(root.inner_html(), "<div class=\"b\"></div>");
}

#[wasm_bindgen_test]
fn keyed_children_reorder_without_remount() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { ul { li { key: 1, "a" } li { key: 2, "b" } } });
    let ul = root.first_child().unwrap();
    let first_li = ul.first_child().unwrap();

    // Reorder: [a, b] -> [b, a]
    r.render(&rsx! { ul { li { key: 2, "b" } li { key: 1, "a" } } });
    assert_eq!(html_of(&ul), "<li>b</li><li>a</li>");
    // The original <li>a</li> node was moved, not recreated.
    let new_first = ul.first_child().unwrap();
    assert_ne!(new_first, first_li);
    let second = ul.last_child().unwrap();
    assert_eq!(second, first_li);
}

#[wasm_bindgen_test]
fn keyed_removal_unmounts() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { ul { li { key: 1, "a" } li { key: 2, "b" } li { key: 3, "c" } } });
    r.render(&rsx! { ul { li { key: 1, "a" } li { key: 3, "c" } } });
    let ul = root.first_child().unwrap();
    assert_eq!(html_of(&ul), "<li>a</li><li>c</li>");
}

#[wasm_bindgen_test]
fn fragment_children_flatten_into_parent() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { div { "x" <> "y" "z" </> "w" } });
    assert_eq!(root.inner_html(), "<div>xyzw</div>");
}

#[wasm_bindgen_test]
fn empty_renders_nothing() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { div { if false { "no" } } });
    assert_eq!(root.inner_html(), "<div></div>");
}

#[wasm_bindgen_test]
fn type_change_replaces_node() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { p { "text" } });
    r.render(&rsx! { span { "text" } });
    assert_eq!(root.inner_html(), "<span>text</span>");
}

#[wasm_bindgen_test]
fn controlled_input_value_property() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { input { value: "one" } });
    let input: web_sys::HtmlInputElement = root.first_child().unwrap().dyn_into().unwrap();
    assert_eq!(input.value(), "one");
    r.render(&rsx! { input { value: "two" } });
    assert_eq!(input.value(), "two");
}

#[wasm_bindgen_test]
fn event_handler_fires() {
    use std::cell::Cell;
    use std::rc::Rc;
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    let fired = Rc::new(Cell::new(0));
    let f = fired.clone();
    r.render(&rsx! { button { onclick: move |_| f.set(f.get() + 1), "go" } });
    let button: HtmlElement = root.first_child().unwrap().dyn_into().unwrap();
    button.click();
    assert_eq!(fired.get(), 1);
    // Re-render replaces listeners with fresh ones; old handler is gone.
    let before = fired.get();
    let f2 = fired.clone();
    r.render(&rsx! { button { onclick: move |_| f2.set(f2.get() + 10), "go" } });
    // Re-query after the update: the renderer may replace the node.
    let button: HtmlElement = root.first_child().unwrap().dyn_into().unwrap();
    button.click();
    assert_eq!(fired.get(), before + 10);
}

#[wasm_bindgen_test]
fn app_handle_mounts_into_root() {
    let root = fresh_root();
    let app = AppHandle::new(root.clone());
    app.render(|| rsx! { div { "hi" } });
    assert_eq!(root.inner_html(), "<div>hi</div>");
}

#[wasm_bindgen_test]
fn if_else_switches_subtree() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    let show = true;
    r.render(&rsx! { div { if show { "yes" } else { "no" } } });
    assert_eq!(root.inner_html(), "<div>yes</div>");
    let show = false;
    r.render(&rsx! { div { if show { "yes" } else { "no" } } });
    assert_eq!(root.inner_html(), "<div>no</div>");
}

#[wasm_bindgen_test]
fn text_content_helper_smoke() {
    // Guards the test helpers themselves.
    let root = fresh_root();
    root.set_inner_html("<b>x</b>");
    assert_eq!(text_of(&root), "x");
}
#[wasm_bindgen_test]
fn component_library_renders_identically_to_native() {
    // Same widget + theme as the native snapshot test in
    // ferrum-testing/tests/styling.rs: the DOM shape must match.
    use ferrum_components::{Button, ThemeRoot};
    use ferrum_styling::{reset_registry, Theme};
    reset_registry();
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    let child = ferrum_core::rsx! { Button { variant: "ghost", on_click: None, "Hi" } };
    let tree = ferrum_core::VNode::component(
        "ThemeRoot",
        None,
        ThemeRoot {
            theme: Theme::light(),
            children: vec![child],
        },
    );
    r.render(&tree);
    let html = root.inner_html();
    assert!(html.contains("<div style=\"--bg: #ffffff"), "{html}");
    assert!(html.contains("dir=\"ltr\""));
    assert!(html.contains("</button></div>"));
}

#[wasm_bindgen_test]
fn hydrates_server_html_and_fixes_text_in_place() {
    let root = fresh_root();
    root.set_inner_html("<div class=\"app\"><h1>Server</h1><p>one</p></div>");
    let h1 = root.first_child().unwrap().first_child().unwrap();

    let mut r = WebRenderer::new(root.clone());
    let stats = r.hydrate(&rsx! {
        div { class: "app",
            h1 { "Server" }
            p { "two" }
        }
    });

    assert_eq!(stats.text_fixed, 1, "{stats:?}");
    assert_eq!(stats.tag_replaced, 0, "{stats:?}");
    assert_eq!(
        root.inner_html(),
        "<div class=\"app\"><h1>Server</h1><p>two</p></div>"
    );
    // Server <h1> reused.
    assert_eq!(h1, root.first_child().unwrap().first_child().unwrap());
}

#[wasm_bindgen_test]
fn hydration_recovers_tag_mismatch() {
    let root = fresh_root();
    root.set_inner_html("<div><p>old</p></div>");
    let mut r = WebRenderer::new(root.clone());
    let stats = r.hydrate(&rsx! { div { span { "new" } } });
    assert_eq!(stats.tag_replaced, 1, "{stats:?}");
    assert_eq!(root.inner_html(), "<div><span>new</span></div>");
}

// --- Phase 3: error boundaries, unmount leak loop, preventDefault -----------

#[component]
fn BoomInBrowser(explode: bool) -> VNode {
    if *explode {
        // Simulated render error (see test note below): records into
        // the innermost boundary exactly like a caught panic would.
        ferrum_core::hooks::record_render_error("browser-boom".to_string());
        return ::ferrum_core::VNode::Empty;
    }
    rsx! { p { "fine" } }
}

#[wasm_bindgen_test]
fn error_boundary_catches_in_browser_and_recovers() {
    // NOTE: a real panic cannot be caught in this environment:
    // wasm32-unknown-unknown's std is built panic=abort (no EH
    // target feature), so catch_unwind traps instead. The component
    // above therefore simulates the error via record_render_error,
    // which is the exact path a caught panic takes on native
    // targets (covered by ferrum-testing/tests/phase3.rs). This
    // test verifies the browser DOM fallback/recovery rendering.
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    let tree = |explode: bool| {
        rsx! {
            div {
                ErrorBoundary {
                    fallback: move |msg: &str| rsx! { p { class: "fb", "caught:{msg}" } },
                } {
                    BoomInBrowser { explode: explode }
                }
            }
        }
    };
    r.render(&tree(false));
    assert!(root.inner_html().contains("fine"), "{}", root.inner_html());
    r.render(&tree(true));
    assert!(
        root.inner_html().contains("caught:browser-boom"),
        "{}",
        root.inner_html()
    );
    r.render(&tree(false));
    assert!(root.inner_html().contains("fine"), "{}", root.inner_html());
}

#[wasm_bindgen_test]
fn unmount_detaches_listeners_repeatedly_without_leaking_dom() {
    use std::cell::Cell;
    use std::rc::Rc;
    let root = fresh_root();
    let fired = Rc::new(Cell::new(0));
    let mut last_button: Option<HtmlElement> = None;
    for _ in 0..50 {
        let mut r = WebRenderer::new(root.clone());
        let f = fired.clone();
        r.render(&rsx! { button { onclick: move |_| f.set(f.get() + 1), "go" } });
        let button: HtmlElement = root.first_child().unwrap().dyn_into().unwrap();
        button.click();
        last_button = Some(button);
        r.unmount();
        assert_eq!(root.inner_html(), "", "DOM leaked after unmount");
        assert!(!root.has_child_nodes());
    }
    // Exactly one fire per mount-loop click.
    assert_eq!(fired.get(), 50);
    // Clicking the detached button must not fire: its listener was
    // removed on unmount (regression: remove used "onclick" not "click").
    if let Some(btn) = last_button {
        btn.click();
    }
    assert_eq!(fired.get(), 50, "listener leaked after unmount");
}

#[wasm_bindgen_test]
fn prevent_default_applies_to_dom_event() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! {
        button {
            onclick: move |e: &ferrum_core::FerrumEvent| e.prevent_default(),
            "go"
        }
    });
    let button: HtmlElement = root.first_child().unwrap().dyn_into().unwrap();
    let init = web_sys::EventInit::new();
    init.set_bubbles(true);
    init.set_cancelable(true);
    let ev = web_sys::Event::new_with_event_init_dict("click", &init).unwrap();
    let not_prevented = button.dispatch_event(&ev).unwrap();
    assert!(
        !not_prevented,
        "dispatchEvent should return false when preventDefault was called"
    );
    assert!(ev.default_prevented());
}

// --- Phase 6: storage, node refs, composition (IME proxy), cursor ----------

#[cfg(feature = "ext")]
#[wasm_bindgen_test]
fn storage_roundtrip() {
    assert!(ferrum_web::storage_available());
    assert!(ferrum_web::storage_set("ferrum.test.k", "v1"));
    assert_eq!(
        ferrum_web::storage_get("ferrum.test.k").as_deref(),
        Some("v1")
    );
    ferrum_web::storage_remove("ferrum.test.k");
    assert_eq!(ferrum_web::storage_get("ferrum.test.k"), None);
}

#[cfg(feature = "ext")]
#[wasm_bindgen_test]
fn node_ref_registers_and_focuses() {
    let root = fresh_root();
    // focus() is a no-op on detached trees: attach this root to <body>
    // (other tests use detached roots and don't care).
    web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .body()
        .unwrap()
        .append_child(&root)
        .unwrap();
    let mut r = WebRenderer::new(root.clone());
    let clicks = std::rc::Rc::new(std::cell::Cell::new(0));
    let clicks2 = clicks.clone();
    r.render(&rsx! {
        div {
            input { type: "text", data-ferrum-ref: "name-input", placeholder: "Name" }
            button {
                onclick: move |_e: &ferrum_core::FerrumEvent| {
                    clicks2.set(clicks2.get() + 1);
                    ferrum_web::focus_node_ref("name-input");
                },
                "focus"
            }
        }
    });
    let input: HtmlElement = root
        .query_selector("input")
        .unwrap()
        .unwrap()
        .dyn_into()
        .unwrap();
    let button: HtmlElement = root
        .query_selector("button")
        .unwrap()
        .unwrap()
        .dyn_into()
        .unwrap();
    assert!(ferrum_web::node_ref("name-input").is_some());
    button.click();
    let active = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .active_element()
        .unwrap();
    assert_eq!(clicks.get(), 1, "button handler did not fire");
    assert!(
        active.is_same_node(Some(input.as_ref())),
        "node_ref focus did not land on input (active={:?})",
        active.tag_name()
    );
    r.unmount();
    assert!(
        ferrum_web::node_ref("name-input").is_none(),
        "node ref leaked after unmount"
    );
    let _ = web_sys::window()
        .unwrap()
        .document()
        .unwrap()
        .body()
        .unwrap()
        .remove_child(&root);
}

#[wasm_bindgen_test]
fn composition_events_reach_handlers() {
    // IME proxy: a real IME cannot be driven headlessly, but the
    // composition lifecycle events must flow through the generic
    // listener mechanism like any other event.
    use std::cell::Cell;
    use std::rc::Rc;
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    let count = Rc::new(Cell::new(0));
    let c2 = count.clone();
    r.render(&rsx! {
        input {
            type: "text",
            oncompositionupdate: move |_e: &ferrum_core::FerrumEvent| c2.set(c2.get() + 1),
        }
    });
    let input: HtmlElement = root.first_child().unwrap().dyn_into().unwrap();
    let ev = web_sys::Event::new("compositionupdate").unwrap();
    input.dispatch_event(&ev).unwrap();
    assert_eq!(count.get(), 1);
}

#[wasm_bindgen_test]
fn controlled_input_preserves_cursor_on_value_update() {
    let root = fresh_root();
    let mut r = WebRenderer::new(root.clone());
    r.render(&rsx! { input { type: "text", value: "hello" } });
    let input: web_sys::HtmlInputElement = root.first_child().unwrap().dyn_into().unwrap();
    input.set_selection_range(1, 3).unwrap();
    // Re-render with a changed value: renderer writes the `value`
    // property; cursor selection must survive the write.
    r.render(&rsx! { input { type: "text", value: "hello!" } });
    let input2: web_sys::HtmlInputElement = root.first_child().unwrap().dyn_into().unwrap();
    assert_eq!(input2.value(), "hello!");
    assert_eq!(input2.selection_start().unwrap(), Some(1));
    assert_eq!(input2.selection_end().unwrap(), Some(3));
}
