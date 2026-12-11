// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Signals counter (Phase 1 prototype): the same app as
//! `examples/counter-web`, but with fine-grained reactivity and direct
//! DOM effects — no `rsx!`, no hooks, no vdom reconciler.
//!
//! Serve with `trunk serve examples/signals-counter-web`.

use ferrum_signals::{create_effect, create_signal};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

fn el(document: &web_sys::Document, tag: &str) -> Element {
    document.create_element(tag).expect("create_element")
}

#[wasm_bindgen(start)]
pub fn start() {
    let document = web_sys::window()
        .expect("no window")
        .document()
        .expect("no document");
    let root = document.get_element_by_id("app").expect("#app not found");

    let (count, set_count) = create_signal(0i32);

    let heading = el(&document, "h1");
    heading.set_text_content(Some("Ferrum Counter (signals)"));
    root.append_child(&heading).ok();

    let button = el(&document, "button")
        .dyn_into::<HtmlElement>()
        .expect("button");
    button.set_text_content(Some("+"));
    root.append_child(&button).ok();

    let label = el(&document, "span");
    root.append_child(&label).ok();

    // Fine-grained: this effect re-runs ONLY when `count` changes, and
    // its only job is writing one text node. No tree re-render, no diff.
    let label2 = label.clone();
    let _handle = create_effect(move || {
        label2.set_text_content(Some(&format!("Count: {}", count.get())));
        None
    });

    let set2 = set_count.clone();
    let on_click = wasm_bindgen::closure::Closure::<dyn FnMut(web_sys::Event)>::new(
        move |_ev: web_sys::Event| {
            set2.update(|c| c + 1);
        },
    );
    button
        .add_event_listener_with_callback("click", on_click.as_ref().unchecked_ref())
        .expect("add_event_listener");
    on_click.forget();

    // Keep the effect alive for the page lifetime (dropping the handle
    // does not dispose — only explicit dispose()/Root drop does — but
    // forgetting makes the lifetime intent explicit).
    std::mem::forget(_handle);
}
