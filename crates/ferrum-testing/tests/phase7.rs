// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 7 gate: DOM portals + i18n runtime (headless).
//!
//! Portals: children render into the element with the target id, update
//! and unmount follow them there, a missing target falls back to the
//! logical position, and hydration moves SSR-inline children into the
//! target (test renderer stands in for the server DOM, like the Phase 3
//! hydration suite).

use ferrum_core::i18n::{i18n_provider, use_i18n, Catalog, Translator};
use ferrum_core::{component, rsx, use_state, VNode};
use ferrum_reconciler::Renderer;
use ferrum_testing::TestRenderer;
use std::cell::RefCell;
use std::rc::Rc;

#[component]
fn ModalLike(open: bool, label: String) -> VNode {
    if *open {
        rsx! {
            Portal { to: "modal-root" } {
                div { class: "modal", "{label}" }
            }
        }
    } else {
        VNode::Empty
    }
}

#[component]
fn Shell(open: bool, label: String) -> VNode {
    rsx! {
        div { class: "app",
            div { id: "modal-root" }
            main { "page" }
            ModalLike { open: *open, label: label.clone() }
        }
    }
}

#[test]
fn portal_renders_into_target_not_logical_position() {
    let r = TestRenderer::new();
    r.render(|| rsx! { Shell { open: true, label: "hi".to_string() } });
    let html = r.html();
    // Modal markup is inside #modal-root, i.e. before <main>.
    let modal_pos = html.find("class=\"modal\"").expect("modal markup in html");
    let main_pos = html.find("main").expect("main in html");
    assert!(
        modal_pos < main_pos,
        "portal content precedes <main>: {html}"
    );
    assert!(html.contains("hi"), "{html}");
}

#[test]
fn portal_updates_and_unmounts_inside_target() {
    let r = TestRenderer::new();
    let state = Rc::new(RefCell::new(("one".to_string(), true)));
    let st = state.clone();
    r.render(move || {
        let (label, open) = st.borrow().clone();
        rsx! { Shell { open: open, label: label } }
    });
    assert!(r.html().contains("one"));
    // Update label through the portal.
    state.borrow_mut().0 = "two".to_string();
    r.re_render();
    assert!(r.html().contains("two"), "{}", r.html());
    assert!(!r.html().contains("one"));
    // Close: portal subtree leaves the target.
    state.borrow_mut().1 = false;
    r.re_render();
    assert!(!r.html().contains("two"), "{}", r.html());
    assert!(r.html().contains("modal-root"));
}

#[test]
fn portal_with_missing_target_falls_back_inline() {
    let r = TestRenderer::new();
    r.render(|| {
        rsx! {
            div {
                Portal { to: "nope" } {
                    span { "inline" }
                }
            }
        }
    });
    assert!(r.html().contains("inline"), "{}", r.html());
}

#[test]
fn portal_content_survives_sibling_reorder() {
    // Portal contributes no nodes at its logical position, so keyed
    // sibling reordering must not rip portal content out of the target.
    let order = Rc::new(RefCell::new(vec!["a", "b", "c"]));
    r#try_reorder(&order);
}

fn r#try_reorder(order: &Rc<RefCell<Vec<&'static str>>>) {
    let r = TestRenderer::new();
    let o = order.clone();
    r.render(move || {
        let keys = o.borrow().clone();
        rsx! {
            div {
                div { id: "modal-root" }
                Portal { to: "modal-root" } {
                    p { "stuck" }
                }
                div {
                    for k in keys {
                        span { "{k}" }
                    }
                }
            }
        }
    });
    order.borrow_mut().reverse();
    r.re_render();
    let html = r.html();
    assert!(html.contains("stuck"), "{html}");
    assert!(
        html.find("stuck").unwrap() < html.find("<span>c</span>").unwrap(),
        "portal content stayed in target after reorder: {html}"
    );
}

#[test]
fn portal_hydration_moves_inline_children_into_target() {
    // Server DOM as SSR emits it: empty #modal-root, portal children
    // inline at the logical position.
    let server = TestRenderer::new();
    server.render(|| {
        rsx! {
            div {
                div { id: "modal-root" }
                main { "page" }
                span { class: "modal", "from server" }
            }
        }
    });
    let root = server.root();
    let span_before = server.find_all("span")[0].clone();

    // Client hydration over the same DOM.
    let client = TestRenderer::with_root(root);
    let stats = client.hydrate(|| {
        rsx! {
            div {
                div { id: "modal-root" }
                main { "page" }
                Portal { to: "modal-root" } {
                    span { class: "modal", "from server" }
                }
            }
        }
    });
    let html = client.html();
    assert!(
        html.find("from server").unwrap() < html.find("page").unwrap(),
        "hydrated portal content moved into #modal-root: {html} ({stats:?})"
    );
    // Same DOM node reused (instances/nodes preserved through the move).
    assert!(ferrum_testing::HeadlessBackend::node_eq(
        &span_before,
        &client.find_all("span")[0]
    ));
}

// -- i18n -------------------------------------------------------------------

fn translator(locale: &str) -> Translator {
    let mut c = Catalog::new("en");
    c.add("en", "hello", "Hello, {name}!");
    c.add("fr", "hello", "Bonjour, {name} !");
    c.add_plural(
        "en",
        "items",
        Some("nothing"),
        Some("{count} thing"),
        "{count} things",
    );
    c.add_plural("fr", "items", None, Some("{count} truc"), "{count} trucs");
    Translator::new(c, locale)
}

#[component]
fn Greeting() -> VNode {
    let tr = use_i18n();
    let name = "Ada";
    rsx! { p { "{tr.t(\"hello\", &[(\"name\", name)])}" } }
}

#[test]
fn i18n_provider_renders_and_locale_switch_rerenders() {
    let locale = Rc::new(RefCell::new("en".to_string()));
    let loc = locale.clone();
    let r = TestRenderer::new();
    r.render(move || {
        let tr = translator(&loc.borrow().clone());
        i18n_provider(tr, vec![rsx! { Greeting {} }])
    });
    assert!(r.html().contains("Hello, Ada!"), "{}", r.html());
    *locale.borrow_mut() = "fr-FR".to_string();
    r.re_render();
    assert!(r.html().contains("Bonjour, Ada !"), "{}", r.html());
}

#[component]
fn Counter() -> VNode {
    let tr = use_i18n();
    let (n, set_n) = use_state(|| 0i64);
    rsx! {
        button { onclick: move |_| set_n.update(|v| v + 1),
            "{tr.t_count(\"items\", n, &[])}" }
    }
}

#[test]
fn i18n_plural_with_state_clicks() {
    let r = TestRenderer::new();
    r.render(|| i18n_provider(translator("en"), vec![rsx! { Counter {} }]));
    assert!(r.html().contains("nothing"), "{}", r.html());
    r.fire("click", 0);
    assert!(r.html().contains("1 thing"), "{}", r.html());
    r.fire("click", 0);
    assert!(r.html().contains("2 things"), "{}", r.html());
}

#[test]
fn portal_state_inside_target_keeps_hooks() {
    // A stateful component inside a portal keeps hook state across
    // re-renders rooted elsewhere in the tree.
    #[component]
    fn Inner() -> VNode {
        let (n, set_n) = use_state(|| 0i32);
        rsx! { button { onclick: move |_| set_n.update(|v| v + 1), "n={n}" } }
    }
    let r = TestRenderer::new();
    r.render(|| {
        rsx! {
            div {
                div { id: "modal-root" }
                Portal { to: "modal-root" } {
                    Inner {}
                }
            }
        }
    });
    r.fire("click", 0);
    r.fire("click", 0);
    assert!(r.html().contains("n=2"), "{}", r.html());
    assert!(
        r.html().contains("id=\"modal-root\"><button>n=2"),
        "button lives inside portal target: {}",
        r.html()
    );
}

// -- drag-and-drop + transition (Phase 7 second batch) -----------------------

#[test]
fn drag_and_drop_flow_end_to_end() {
    use ferrum_components::{DragSession, Draggable, DropZone};
    use ferrum_core::FerrumEvent;
    use std::cell::RefCell as StdRefCell;
    use std::rc::Rc as StdRc;

    let session = StdRc::new(StdRefCell::new(DragSession::new()));
    let dropped: StdRc<StdRefCell<Vec<(String, String)>>> = StdRc::new(StdRefCell::new(Vec::new()));
    let dropped2 = dropped.clone();
    let on_drop: ferrum_core::EventHandler = StdRc::new(move |e: &FerrumEvent| {
        if let Some(pair) = e.downcast::<(String, String)>() {
            dropped2.borrow_mut().push(pair.clone());
        }
    });

    #[component]
    fn Board(
        session: StdRc<StdRefCell<DragSession>>,
        on_drop: Option<ferrum_core::EventHandler>,
    ) -> VNode {
        rsx! {
            div {
                DropZone { id: "todo", session: session.clone(), on_drop: None } {
                    Draggable { id: "task-1", session: session.clone() } {
                        span { "Task 1" }
                    }
                }
                DropZone { id: "done", session: session.clone(), on_drop: on_drop.clone() } {
                    span { "Done" }
                }
            }
        }
    }

    let r = TestRenderer::new();
    let sess_render = session.clone();
    let handler_render = on_drop.clone();
    r.render(move || rsx! { Board { session: sess_render.clone(), on_drop: Some(handler_render.clone()) } });
    assert!(r.html().contains("Task 1"), "{}", r.html());

    r.fire("dragstart", 0);
    assert_eq!(session.borrow().source(), Some("task-1"));

    // dragover fires on both zones; the second is "done".
    r.fire("dragover", 1);
    assert_eq!(session.borrow().over(), Some("done"));

    r.fire("drop", 1); // drop listeners in tree order: todo=#0, done=#1
    assert_eq!(
        dropped.borrow().clone(),
        vec![("task-1".to_string(), "done".to_string())],
        "drop payload (source,target); html={}",
        r.html()
    );
}

#[test]
fn transition_presence_lifecycle() {
    use ferrum_components::Transition;
    let show = Rc::new(RefCell::new(true));
    let s = show.clone();
    let r = TestRenderer::new();
    r.render(move || {
        rsx! {
            Transition { show: *s.borrow(), enter_class: "enter".to_string(), exit_class: "exit".to_string() } {
                p { "hi" }
            }
        }
    });
    assert!(r.html().contains("hi"), "{}", r.html());
    assert!(
        r.html().contains("enter"),
        "enter class applied: {}",
        r.html()
    );
    *show.borrow_mut() = false;
    r.re_render();
    assert!(!r.html().contains("hi"), "exited after flush: {}", r.html());
    *show.borrow_mut() = true;
    r.re_render();
    assert!(r.html().contains("hi"), "re-entered: {}", r.html());
}
