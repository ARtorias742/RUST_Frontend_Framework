// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Axum server for the fullstack example (native only).
//!
//! Run: `cargo run -p example-fullstack --bin example-fullstack-server`
//! Env: `PORT` (default 3000), `FERRUM_STATIC_DIR` (default `dist-client`,
//! the trunk-built client; see README.md in this directory).

#[cfg(not(target_arch = "wasm32"))]
#[tokio::main]
async fn main() {
    use example_fullstack::shared::{
        list_users_route, login_route, make_client, register_route, seeded_usernames, App,
        HydrationState,
    };
    use ferrum_axum::axum::{routing::get, Router};
    use ferrum_core::rsx;

    async fn ssr_home(
        ferrum_axum::axum::Extension(assets): ferrum_axum::axum::Extension<
            Option<(String, String)>,
        >,
    ) -> ferrum_axum::axum::response::Html<String> {
        let client = make_client();
        let users = seeded_usernames();
        client.prime("users:0", users.clone());
        let state = serde_json::json!(HydrationState { users });
        let ferrum_axum::axum::response::Html(mut doc) = ferrum_axum::ssr_document(
            "Ferrum Fullstack",
            &rsx! { App { client: client } },
            Some(&state),
        );
        // Load the trunk-built client so the browser hydrates this SSR
        // document. Filenames are content-hashed by trunk; discovered
        // at startup from FERRUM_STATIC_DIR. Absent assets = SSR-only.
        if let Some((js, wasm)) = assets {
            let tag = format!(
                "<script type=\"module\">import init from '/{js}'; init('/{wasm}');</script>"
            );
            doc = doc.replace("</body>", &format!("{tag}</body>"));
        }
        ferrum_axum::axum::response::Html(doc)
    }

    fn client_assets(dir: &str) -> Option<(String, String)> {
        let read = std::fs::read_dir(dir).ok()?;
        let mut js = None;
        let mut wasm = None;
        for entry in read.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.ends_with(".js") {
                js = Some(name);
            } else if name.ends_with("_bg.wasm") {
                wasm = Some(name);
            }
        }
        Some((js?, wasm?))
    }

    let static_dir =
        std::env::var("FERRUM_STATIC_DIR").unwrap_or_else(|_| "dist-client".to_string());
    let (login_path, login_mr) = login_route();
    let (register_path, register_mr) = register_route();
    let (users_path, users_mr) = list_users_route();

    let assets = client_assets(&static_dir);
    let app = Router::new()
        .route(
            "/",
            get(ssr_home).layer(ferrum_axum::axum::Extension(assets)),
        )
        .route(login_path, login_mr)
        .route(register_path, register_mr)
        .route(users_path, users_mr)
        .fallback_service(ferrum_axum::static_assets(static_dir));

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(3000);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .expect("bind failed");
    println!("ferrum fullstack listening on http://0.0.0.0:{port}");
    ferrum_axum::axum::serve(listener, app)
        .await
        .expect("server error");
}

#[cfg(target_arch = "wasm32")]
fn main() {}
