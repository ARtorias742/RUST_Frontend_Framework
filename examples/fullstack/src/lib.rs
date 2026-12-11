// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! WASM client entry: prime the data cache from hydration state, then
//! mount the shared App. Server-side rendering happens in `main.rs`.

pub mod shared;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    use ferrum_core::rsx;
    use ferrum_web::AppHandle;

    let client = shared::make_client();
    if let Some(state) = ferrum_web::hydration_data::<shared::HydrationState>() {
        // No double fetch: users are already in the cache.
        client.prime("users:0", state.users);
    }
    let document = web_sys::window()
        .expect("no window")
        .document()
        .expect("no document");
    let root = document.get_element_by_id("app").expect("#app not found");
    let has_ssr = root.first_child().is_some();
    let app = AppHandle::new(root);
    let c = client.clone();
    use shared::App;
    if has_ssr {
        // SSR document was served: attach to it instead of remounting.
        let _stats = app.hydrate(move || rsx! { App { client: c.clone() } });
    } else {
        app.render(move || rsx! { App { client: c.clone() } });
    }
    app.forget();
}
