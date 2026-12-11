// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

use sycamore::prelude::*;
fn App() -> View {
    let count = create_signal(0);
    view! {
        div {
            h1 { "Hello Ferrum" }
            button(on:click=move |_| count.set(count.get() + 1)) { "+" }
            span { (move || format!("Count: {}", count.get())) }
        }
    }
}
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    sycamore::render(App);
}
