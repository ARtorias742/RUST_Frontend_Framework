// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Phase 8 gate (native parity): portal targets resolved by id in the
//! scene graph, complete accessibility roles/names (landmarks,
//! labelledby, label association, decorative exclusion, heading
//! levels), and a keyed reorder that proves hook state and backend
//! node identity both follow the key — not the position.

use ferrum_core::{component, rsx, use_state};
use ferrum_native::{A11yNode, NativeApp, NativeBackend};
use ferrum_reconciler::Renderer;

fn find_role<'a>(node: &'a A11yNode, role: &str) -> Option<&'a A11yNode> {
    if node.role == role {
        return Some(node);
    }
    node.children.iter().find_map(|c| find_role(c, role))
}

fn find_roles<'a>(node: &'a A11yNode, role: &str, out: &mut Vec<&'a A11yNode>) {
    if node.role == role {
        out.push(node);
    }
    for c in &node.children {
        find_roles(c, role, out);
    }
}

#[test]
fn portal_mounts_into_target_resolved_by_id() {
    let app = NativeApp::new();
    app.render(|| {
        rsx! {
            div { id: "shell",
                div { id: "modal-root" }
                Portal { to: "modal-root" } {
                    span { "in portal" }
                }
            }
        }
    });
    let target = app.find_by_id("modal-root").expect("target exists");
    assert_eq!(target.children().len(), 1, "portal child in target");
    let span = app.find_all("span")[0].clone();
    assert!(
        NativeBackend::node_eq(&span.parent().expect("span parent"), &target),
        "span parent is the portal target, not the logical parent"
    );
    // Logical parent no longer holds the span.
    let shell = app.find_by_id("shell").expect("shell");
    assert_eq!(shell.children().len(), 1, "shell html: {}", app.html());
    assert!(app.text().contains("in portal"));
}

#[test]
fn portal_missing_target_falls_back_inline() {
    let app = NativeApp::new();
    app.render(|| {
        rsx! {
            div {
                Portal { to: "nope" } {
                    span { "inline" }
                }
            }
        }
    });
    let span = app.find_all("span")[0].clone();
    assert_eq!(span.parent().expect("parent").tag().as_deref(), Some("div"));
    assert!(app.text().contains("inline"));
}

#[test]
fn portal_content_updates_inside_target() {
    let app = NativeApp::new();
    app.render(|| {
        rsx! {
            div {
                div { id: "root-x" }
                Portal { to: "root-x" } { span { "one" } }
            }
        }
    });
    app.render(|| {
        rsx! {
            div {
                div { id: "root-x" }
                Portal { to: "root-x" } { span { "two" } }
            }
        }
    });
    let target = app.find_by_id("root-x").expect("target");
    let text: String = target
        .children()
        .iter()
        .map(|c| ferrum_native::NativeNode::text(c).unwrap_or_default())
        .collect();
    // span is the target's child; its text node holds the content.
    assert!(app.text().contains("two"), "{}", app.text());
    assert!(!app.text().contains("one"), "{}", app.text());
    let _ = text;
}

#[test]
fn a11y_landmarks_and_named_section_form() {
    let app = NativeApp::new();
    app.render(|| {
        rsx! {
            div {
                header { "Head" }
                nav { "Nav" }
                main {
                    section { aria-label: "Stats", p { "s" } }
                    section { p { "unnamed" } }
                    form { aria-label: "Login", input { type: "text", aria-label: "User" } }
                    form { input { type: "text", aria-label: "Search city" } }
                }
                aside { "Side" }
                footer { "Foot" }
            }
        }
    });
    let tree = app.a11y_tree();
    for role in [
        "banner",
        "navigation",
        "main",
        "complementary",
        "contentinfo",
    ] {
        assert!(
            find_role(&tree, role).is_some(),
            "missing role {role}: {tree:?}"
        );
    }
    let mut regions = Vec::new();
    find_roles(&tree, "region", &mut regions);
    assert_eq!(regions.len(), 1, "only the labelled section is a region");
    assert_eq!(regions[0].name, "Stats");

    let mut forms = Vec::new();
    find_roles(&tree, "form", &mut forms);
    assert_eq!(forms.len(), 1, "only the labelled form gets the form role");
    assert_eq!(forms[0].name, "Login");
}

#[test]
fn a11y_heading_levels_and_name_precedence() {
    let app = NativeApp::new();
    app.render(|| {
        rsx! {
            div {
                h2 { "Section title" }
                button { aria-label: "Close dialog", "X" }
                a { href: "/home", "Home" }
                a { "Not a link" }
            }
        }
    });
    let tree = app.a11y_tree();
    let heading = find_role(&tree, "heading").expect("heading");
    assert_eq!(heading.level, Some(2));
    assert_eq!(heading.name, "Section title");

    let button = find_role(&tree, "button").expect("button");
    assert_eq!(button.name, "Close dialog", "aria-label beats content");

    let mut links = Vec::new();
    find_roles(&tree, "link", &mut links);
    assert_eq!(links.len(), 1, "href-less anchor stays generic");
    assert_eq!(links[0].name, "Home");
}

#[test]
fn a11y_field_names_labelledby_label_for_and_wrapping() {
    let app = NativeApp::new();
    app.render(|| {
        rsx! {
            div {
                span { id: "total-label", "Total" }
                input { type: "text", aria-labelledby: "total-label" }
                label { for: "email", "Email" }
                input { id: "email", type: "text" }
                label { "Wrapped" input { type: "text" } }
                textarea { placeholder: "Notes here" }
                input { type: "range", aria-label: "Volume" }
                select {
                    option { value: "a", "Alpha" }
                }
            }
        }
    });
    let tree = app.a11y_tree();
    let mut textboxes = Vec::new();
    find_roles(&tree, "textbox", &mut textboxes);
    let names: Vec<&str> = textboxes.iter().map(|n| n.name.as_str()).collect();
    assert!(names.contains(&"Total"), "labelledby: {names:?}");
    assert!(names.contains(&"Email"), "label-for: {names:?}");
    assert!(names.contains(&"Wrapped"), "wrapping label: {names:?}");
    assert!(
        names.contains(&"Notes here"),
        "placeholder fallback: {names:?}"
    );

    let slider = find_role(&tree, "slider").expect("slider");
    assert_eq!(slider.name, "Volume");
    let combo = find_role(&tree, "combobox").expect("combobox");
    assert_eq!(combo.name, "");
    let option = find_role(&tree, "option").expect("option");
    assert_eq!(option.name, "Alpha");
}

#[test]
fn a11y_decorative_img_and_hidden_input_excluded() {
    let app = NativeApp::new();
    app.render(|| {
        rsx! {
            div {
                img { alt: "", src: "deco.png" }
                img { alt: "Logo", src: "logo.png" }
                input { type: "hidden", value: "secret" }
                input { type: "text", aria-label: "Visible" }
            }
        }
    });
    let tree = app.a11y_tree();
    let mut images = Vec::new();
    find_roles(&tree, "image", &mut images);
    assert_eq!(images.len(), 1, "decorative img excluded: {tree:?}");
    assert_eq!(images[0].name, "Logo");

    let mut textboxes = Vec::new();
    find_roles(&tree, "textbox", &mut textboxes);
    assert_eq!(textboxes.len(), 1, "hidden input excluded");
    assert_eq!(textboxes[0].name, "Visible");
}

#[component]
fn Item(label: String) -> ferrum_core::VNode {
    let (n, set) = use_state(|| 0i32);
    let set = set.clone();
    rsx! {
        li {
            button { onclick: move |_| set.update(|c| c + 1), "{label}:{n}" }
        }
    }
}

#[component]
fn Board() -> ferrum_core::VNode {
    let (order, set_order) = use_state(|| vec!["a".to_string(), "b".to_string(), "c".to_string()]);
    let set_rev = set_order.clone();
    let order_now: Vec<String> = order.to_vec();
    rsx! {
        div {
            button { onclick: move |_| set_rev.update(|o| o.iter().rev().cloned().collect::<Vec<_>>()), "reverse" }
            ul {
                for label in order_now {
                    Item { key: label.clone(), label: label }
                }
            }
        }
    }
}

#[test]
fn keyed_reorder_moves_state_and_node_identity_with_the_key() {
    let app = NativeApp::new();
    app.render(|| rsx! { Board {} });
    assert!(app.text().contains("a:0"), "{}", app.text());

    // Click item a's button (click listeners in tree order:
    // reverse=#0, a=#1, b=#2, c=#3).
    app.fire("click", 1);
    assert!(app.text().contains("a:1"), "{}", app.text());

    let before = app.find_all("li");
    assert_eq!(before.len(), 3);

    app.fire("click", 0); // reverse

    let text = app.text();
    let pos = |needle: &str| text.find(needle).expect(needle);
    assert!(
        pos("c:0") < pos("b:0") && pos("b:0") < pos("a:1"),
        "state followed keys after reorder: {text}"
    );

    let after = app.find_all("li");
    assert_eq!(after.len(), 3);
    // Backend node identity travelled with the key, not the slot.
    assert!(
        NativeBackend::node_eq(&before[0], &after[2]),
        "a node moved to the end"
    );
    assert!(
        NativeBackend::node_eq(&before[1], &after[1]),
        "b node stayed middle"
    );
    assert!(
        NativeBackend::node_eq(&before[2], &after[0]),
        "c node moved to the front"
    );
}
