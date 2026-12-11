// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 7 gate: SSR rendering (components/hooks/context/escaping/void/stream).

use ferrum_core::{component, rsx, use_context, use_state, Context, VNode};
use ferrum_ssr::{render_chunks, render_document, render_stream, render_to_string};

#[test]
fn renders_elements_text_and_escapes() {
    let html = render_to_string(&rsx! {
        div { class: "a", "<script> & \"q\"" }
    });
    assert_eq!(html, "<div class=\"a\">&lt;script&gt; &amp; \"q\"</div>");
}

#[test]
fn renders_void_elements_without_closing_tag() {
    assert_eq!(render_to_string(&rsx! { br {} }), "<br>");
    assert_eq!(
        render_to_string(&rsx! { input { value: "x", disabled: true } }),
        "<input value=\"x\" disabled>"
    );
}

#[test]
fn renders_components_and_hooks_without_effects() {
    #[component]
    fn Counter() -> VNode {
        let (count, _set) = use_state(|| 7i32);
        rsx! { span { class: "n", "count={count}" } }
    }

    let html = render_to_string(&rsx! { Counter {} });
    assert_eq!(html, "<span class=\"n\">count=7</span>");
}

#[test]
fn renders_context_providers() {
    thread_local! {
        static CTX: Context<String> = Context::new();
    }

    #[component]
    fn Reader() -> VNode {
        let value = use_context(&CTX.with(|c| c.clone()));
        rsx! { p { "{value}" } }
    }

    let tree = CTX.with(|c| c.provider("dark".to_string(), vec![rsx! { Reader {} }]));
    assert_eq!(render_to_string(&tree), "<p>dark</p>");
}

#[test]
fn renders_fragments_transparently() {
    let html = render_to_string(&rsx! {
        div { "a" <> "b" "c" </> "d" }
    });
    assert_eq!(html, "<div>abcd</div>");
}

#[test]
fn document_includes_title_and_scoped_styles() {
    let page = render_document("Home", "<h1>Hi</h1>");
    assert!(page.starts_with("<!DOCTYPE html>"));
    assert!(page.contains("<title>Home</title>"));
    assert!(page.contains("<div id=\"app\"><h1>Hi</h1></div>"));
    assert!(page.contains("id=\"ferrum-styles\""));
}

#[test]
fn stream_writes_flushed_chunks() {
    let tree =
        ferrum_core::VNode::fragment(vec![rsx! { section { "one" } }, rsx! { section { "two" } }]);
    let chunks = render_chunks(&tree);
    assert_eq!(chunks.len(), 2);
    assert!(chunks[0].contains("one"));
    assert!(chunks[1].contains("two"));

    let mut buf = Vec::new();
    render_stream(&tree, &mut buf).unwrap();
    assert_eq!(String::from_utf8(buf).unwrap(), chunks.concat());
}

// --- Phase 3: SSR error boundaries & suspense --------------------------------

#[test]
fn ssr_error_boundary_replaces_panicking_subtree() {
    #[component]
    fn Boom() -> VNode {
        panic!("ssr-boom");
    }
    #[component]
    fn Fine() -> VNode {
        rsx! { p { "fine" } }
    }
    let html = render_to_string(&rsx! {
        div {
            ErrorBoundary { fallback: move |m: &str| rsx! { p { class: "fb", "caught:{m}" } } } {
                Boom {}
            }
            Fine {}
        }
    });
    assert!(html.contains("caught:ssr-boom"), "{html}");
    assert!(html.contains("fine"), "{html}");
    assert!(!html.contains("Boom"), "{html}");
}

#[test]
fn ssr_suspense_fallback_written_inline_when_suspended() {
    #[component]
    fn NeedsData() -> VNode {
        ferrum_core::hooks::suspend();
        VNode::Empty
    }
    let html = render_to_string(&rsx! {
        div {
            Suspense { fallback: rsx! { p { "loading" } } } {
                NeedsData {}
            }
        }
    });
    assert_eq!(html, "<div><p>loading</p></div>");
}

#[test]
fn ssr_suspense_renders_content_when_not_suspended() {
    #[component]
    fn Ready() -> VNode {
        rsx! { p { "ready" } }
    }
    let html = render_to_string(&rsx! {
        Suspense { fallback: rsx! { p { "loading" } } } {
            Ready {}
        }
    });
    assert_eq!(html, "<p>ready</p>");
}

#[test]
fn ssr_portal_renders_children_inline() {
    // Phase 7 alpha semantics: SSR has no target element to move nodes
    // into, so portal children render at the logical position. Client
    // hydration moves them into the target (phase7 testing suite).
    let html = render_to_string(&rsx! {
        div {
            div { id: "modal-root" }
            Portal { to: "modal-root" } {
                span { "in portal" }
            }
        }
    });
    assert_eq!(
        html,
        "<div><div id=\"modal-root\"></div><span>in portal</span></div>"
    );
}

#[test]
fn ssr_i18n_provider_translates() {
    use ferrum_core::i18n::{i18n_provider, use_i18n, Catalog, Translator};
    #[component]
    fn Label() -> VNode {
        let tr = use_i18n();
        rsx! { p { "{tr.t(\"hello\", &[(\"name\", \"Ada\")])}" } }
    }
    let mut c = Catalog::new("en");
    c.add("fr", "hello", "Bonjour, {name} !");
    let tr = Translator::new(c, "fr-CA");
    let html = render_to_string(&i18n_provider(tr, vec![rsx! { Label {} }]));
    assert_eq!(html, "<p>Bonjour, Ada !</p>");
}
