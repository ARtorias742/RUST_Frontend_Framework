// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 6 gate: VirtualList windowing, Tabs keyboard navigation.

use ferrum_components::{virtual_window, TabItem, Tabs, VirtualList};
use ferrum_core::{component, rsx, use_state, FerrumEvent, VNode};
use ferrum_testing::TestRenderer;
use std::rc::Rc;

#[test]
fn virtual_window_math() {
    // 1000 items, 20px each, 100px viewport -> 5 visible (+overscan 2)
    assert_eq!(
        virtual_window(1000, 0, 20, 100, 2),
        (0, 9, 0, 1000 * 20 - 9 * 20)
    );
    // scrolled to middle
    let (start, end, top, bottom) = virtual_window(1000, 10_000, 20, 100, 2);
    assert_eq!(start, 498);
    assert_eq!(end, 507);
    assert_eq!(top, 498 * 20);
    assert_eq!(bottom, (1000 - 507) * 20);
    // clamped at end
    let (s2, e2, _, b2) = virtual_window(10, 100_000, 20, 100, 2);
    assert_eq!((s2, e2, b2), (10, 10, 0));
    // edges
    assert_eq!(virtual_window(0, 0, 20, 100, 2), (0, 0, 0, 0));
    assert_eq!(virtual_window(10, 0, 0, 100, 2), (0, 0, 0, 0));
}

#[component]
fn LongList(scroll: i32) -> VNode {
    let items: Vec<VNode> = (0..1000).map(|i| rsx! { div { "item-{i}" } }).collect();
    rsx! {
        VirtualList {
            items: items,
            item_height: 20i32,
            viewport_height: 100i32,
            scroll_top: *scroll,
            overscan: 2usize,
        }
    }
}

#[test]
fn virtual_list_renders_only_window() {
    let r = TestRenderer::new();
    r.render(|| rsx! { LongList { scroll: 0i32 } });
    let html = r.html();
    assert!(html.contains("item-0"), "{html}");
    assert!(html.contains("item-8"), "{html}");
    assert!(
        !html.contains("item-500"),
        "later items must not be in DOM: {html}"
    );
    assert!(!html.contains("item-100"), "{html}");

    let r2 = TestRenderer::new();
    r2.render(|| rsx! { LongList { scroll: 10_000i32 } });
    let html2 = r2.html();
    assert!(html2.contains("item-498"), "{html2}");
    assert!(html2.contains("item-506"), "{html2}");
    assert!(!html2.contains("item-0"), "{html2}");
}

#[component]
fn TabsApp() -> VNode {
    let (active, set_active) = use_state(|| 0usize);
    rsx! {
        Tabs {
            tabs: vec![
                TabItem { label: "One".into(), content: rsx! { p { "first" } } },
                TabItem { label: "Two".into(), content: rsx! { p { "second" } } },
                TabItem { label: "Three".into(), content: rsx! { p { "third" } } },
            ],
            active: active,
            on_change: Some(Rc::new(move |e: &FerrumEvent| {
                if let Some(idx) = e.downcast::<usize>() {
                    set_active.set(*idx);
                }
            }) as ferrum_core::EventHandler),
        }
    }
}

#[test]
fn tabs_keyboard_navigation() {
    let r = TestRenderer::new();
    r.render(|| rsx! { TabsApp {} });
    assert!(r.html().contains("first"), "{}", r.html());
    // Roving tabindex: active tab is the only tabbable one.
    let html = r.html();
    assert!(html.contains("tabindex=\"0\""), "{html}");
    assert!(html.contains("tabindex=\"-1\""), "{html}");

    // ArrowRight on active tab -> second
    r.fire_with_key("keydown", "ArrowRight", 0);
    assert!(r.html().contains("second"), "{}", r.html());

    // End on the (new) active tab's handler -> last
    r.fire_with_key("keydown", "End", 1);
    assert!(r.html().contains("third"), "{}", r.html());

    // ArrowLeft wraps back
    r.fire_with_key("keydown", "ArrowLeft", 2);
    assert!(r.html().contains("second"), "{}", r.html());

    // Unrelated keys are ignored (no panic, no change)
    r.fire_with_key("keydown", "x", 1);
    assert!(r.html().contains("second"), "{}", r.html());
}

// --- derive(Route) ------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, ferrum_core::Route)]
enum AppRoute {
    #[route("/")]
    Home,
    #[route("/users/:id")]
    User { id: u64 },
    #[route("/settings/:section")]
    Settings { section: String },
}

#[test]
fn route_derive_roundtrips() {
    assert_eq!(AppRoute::Home.to_path(), "/");
    assert_eq!(AppRoute::User { id: 42 }.to_path(), "/users/42");
    assert_eq!(
        AppRoute::Settings {
            section: "profile".into()
        }
        .to_path(),
        "/settings/profile"
    );
    assert_eq!(AppRoute::from_path("/"), Some(AppRoute::Home));
    assert_eq!(
        AppRoute::from_path("/users/7"),
        Some(AppRoute::User { id: 7 })
    );
    assert_eq!(
        AppRoute::from_path("/settings/security"),
        Some(AppRoute::Settings {
            section: "security".into()
        })
    );
    assert_eq!(AppRoute::from_path("/users/notanumber"), None);
    assert_eq!(AppRoute::from_path("/nope"), None);
    assert_eq!(AppRoute::User { id: 1 }.pattern(), "/users/:id");
}

#[test]
fn route_derive_rules_render_typed_routes() {
    use ferrum_router::{MemoryHistory, Router};
    let router = Router::new(
        AppRoute::rules(|route, _outlet| match route {
            AppRoute::Home => rsx! { h1 { "home" } },
            AppRoute::User { id } => rsx! { h1 { "user-{id}" } },
            AppRoute::Settings { section } => rsx! { h1 { "settings:{section}" } },
        }),
        Rc::new(MemoryHistory::at("/users/9")),
    );
    let r = TestRenderer::new();
    let router2 = router.clone();
    r.render(move || {
        let m = router2.current();
        m.target.render(&m.params, m.outlet.clone())
    });
    assert!(r.html().contains("user-9"), "{}", r.html());
}
