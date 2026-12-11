// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

use leptos::prelude::*;
#[component]
fn App() -> impl IntoView {
    let (count, set_count) = signal(0);
    view! {
        <div>
            <h1>"Hello Ferrum"</h1>
            <button on:click=move |_| set_count.update(|c| *c += 1)>"+"</button>
            <span>{move || format!("Count: {}", count.get())}</span>
        </div>
    }
}
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    leptos::mount::mount_to_body(|| view! { <App /> });
}
