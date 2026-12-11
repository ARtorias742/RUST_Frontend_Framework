// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

use yew::prelude::*;
#[function_component(App)]
fn app() -> Html {
    let count = use_state(|| 0);
    let onclick = {
        let count = count.clone();
        Callback::from(move |_| count.set(*count + 1))
    };
    html! { <div><h1>{ "Hello Ferrum" }</h1><button {onclick}>{ "+" }</button><span>{ format!("Count: {}", *count) }</span></div> }
}
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() { yew::Renderer::<App>::new().render(); }
