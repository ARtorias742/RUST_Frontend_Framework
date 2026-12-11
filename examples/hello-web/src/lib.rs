// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Hello-world (Phase 2 size baseline): static text + a hooks counter,
//! built on ferrum-core + ferrum-web with **no** router/styling/components.

use ferrum_core::rsx;
use ferrum_web::AppHandle;
use wasm_bindgen::prelude::*;

// NOTE: this crate must not gain signals/router/styling deps;
// it is the measured floor for the full framework path.
fn main_component() -> ferrum_core::VNode {
    rsx! {
        div {
            h1 { "Hello Ferrum" }
            p { "core + web only — no router, styling, or components" }
        }
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    let document = web_sys::window()
        .expect("no window")
        .document()
        .expect("no document");
    let root = document.get_element_by_id("app").expect("#app not found");
    let app = AppHandle::new(root);
    app.render(main_component);
    app.forget();
}
