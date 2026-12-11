// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

use dioxus::prelude::*;
fn App() -> Element {
    let mut count = use_signal(|| 0);
    rsx! {
        div {
            h1 { "Hello Ferrum" }
            button { onclick: move |_| count += 1, "+" }
            span { "Count: {count}" }
        }
    }
}
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() { dioxus::launch(App); }
