// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! # ferrum-axum
//!
//! Axum integration for Ferrum (Phase 4, priority 1):
//!
//! - [`ssr_document`] — render a component tree to a full HTML document
//!   with `<title>`/meta/link head entries (from `ferrum_core::head`) and
//!   optional serialized hydration state.
//! - [`ssr_stream`] — same document streamed as in-order chunks
//!   (document prologue, body chunks via `ferrum_ssr::render_chunks`,
//!   epilogue). Suspended suspense boundaries render their fallback
//!   inline — deferred/out-of-order streaming is **not** implemented.
//! - [`server_fn_route`] — mount a `#[server]` handler with a CSRF guard
//!   (see below).
//! - [`static_assets`] — serve the built WASM client directory.
//!
//! ```ignore
//! #[tokio::main]
//! async fn main() {
//!     let app = axum::Router::new()
//!         .route("/", axum::routing::get(|| async { ferrum_axum::ssr_document("Home", rsx!{ App {} }, None) }))
//!         .route("/assets", axum::routing::get_service(ferrum_axum::static_assets("dist-client")));
//!     axum::Server::bind(&"0.0.0.0:3000".parse().unwrap()).serve(app.into_make_service()).await.unwrap();
//! }
//! ```
//!
//! ## CSRF model for server functions
//!
//! `#[server]` POSTs must carry the custom `x-ferrum-request: 1` header.
//! Browsers cannot attach custom headers cross-origin without a CORS
//! preflight, and simple cross-site form posts cannot set it — so its
//! presence is a *CSRF deterrent*, not authentication. Real auth
//! (cookies/session tokens) remains the app’s job; always validate
//! session/authorization inside the server fn body. Documented limits:
//! a same-site attacker who can set headers (or a malicious subdomain
//! with loose CORS) bypasses this check.

pub use axum;

use axum::http::{HeaderMap, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::MethodRouter;
use axum::Json;
use ferrum_core::VNode;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::future::Future;
use std::path::Path;

/// Header required on every `#[server]` POST (see crate docs).
pub const CSRF_HEADER: &str = "x-ferrum-request";

/// Render `app` into a complete HTML document.
///
/// `state`, when present, is serialized (JSON) into
/// `<script id="ferrum-data" type="application/json">`; the client reads
/// it with `ferrum_web::hydration_data::<T>()` (feature `hydration-data`)
/// and primes query caches, avoiding a double fetch after hydration.
pub fn ssr_document(title: &str, app: &VNode, state: Option<&serde_json::Value>) -> Html<String> {
    let body = ferrum_ssr::render_to_string(app);
    let state_json = state.map(|v| v.to_string());
    Html(ferrum_ssr::render_document_with_state(
        title,
        &body,
        state_json.as_deref(),
    ))
}

/// Stream the document in-order: prologue, body chunks, epilogue.
/// Body chunks come from `ferrum_ssr::render_chunks` (one per top-level
/// fragment child). Head entries are collected while rendering the body
/// chunks, before the prologue is built, so `<head>` is complete.
pub fn ssr_stream(title: &str, app: &VNode, state: Option<&serde_json::Value>) -> Response {
    let chunks = ferrum_ssr::render_chunks(app);
    let state_json = state.map(|v| v.to_string());
    let template =
        ferrum_ssr::render_document_with_state(title, "\u{0}BODY\u{0}", state_json.as_deref());
    let (pre, post) = template
        .split_once("\u{0}BODY\u{0}")
        .expect("document template split");
    let mut parts: Vec<Result<String, std::convert::Infallible>> =
        Vec::with_capacity(chunks.len() + 2);
    parts.push(Ok(pre.to_string()));
    parts.extend(chunks.into_iter().map(Ok));
    parts.push(Ok(post.to_string()));
    let stream = futures_util::stream::iter(parts);
    axum::body::Body::from_stream(stream).into_response()
}

/// Serve a directory of built client assets (WASM/JS/CSS) with Tower.
/// Build the client with `trunk build --dist <dir>` (see the fullstack
/// example README) and mount it, e.g.
/// `.route_service("/assets/*file", ferrum_axum::static_assets("dist-client"))`
/// or as a fallback.
pub fn static_assets(dir: impl AsRef<Path>) -> tower_http::services::ServeDir {
    tower_http::services::ServeDir::new(dir)
}

/// Wrap a `#[server]` handler as a POST `MethodRouter` with the CSRF
/// header guard. The handler receives `(HeaderMap, Json<Args>)` and
/// returns `Json<Result<T, E>>` (the `#[server]` macro generates this).
pub fn server_fn_route<A, F, Fut, T, E>(path: &'static str, handler: F) -> MethodRouter
where
    A: DeserializeOwned + Send + 'static,
    F: Fn(HeaderMap, Json<A>) -> Fut + Clone + Send + Sync + 'static,
    Fut: Future<Output = Json<Result<T, E>>> + Send + 'static,
    T: Serialize,
    E: Serialize,
{
    let _ = path; // path is owned by the caller's .route(...) call
    axum::routing::post(move |headers: HeaderMap, body: Json<A>| {
        let handler = handler.clone();
        async move {
            if headers.get(CSRF_HEADER).is_none() {
                return (
                    StatusCode::FORBIDDEN,
                    "missing x-ferrum-request header (CSRF guard); \
                         server fns must be called via ferrum_web::client::call_server",
                )
                    .into_response();
            }
            handler(headers, body).await.into_response()
        }
    })
}

/// Hydration-state `<script>` payload for `state` (escaped JSON inside a
/// `application/json` script element). Exposed for custom document
/// assembly; most apps should use [`ssr_document`] instead.
pub fn hydration_script(state: &serde_json::Value) -> String {
    let json = state.to_string().replace('<', "\\u003c");
    format!("<script id=\"ferrum-data\" type=\"application/json\">{json}</script>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferrum_core::rsx;

    #[test]
    fn ssr_document_includes_head_and_state() {
        use ferrum_core::{MetaTag, Title};
        ferrum_core::head::clear_head();
        let app = rsx! {
            div {
                Title { text: "Axum App" }
                MetaTag { name: "description", content: "demo \"quoted\"", property: false }
                h1 { "Hello" }
            }
        };
        let state = serde_json::json!({"users": ["Ada"]});
        let Html(doc) = ssr_document("Fallback Title", &app, Some(&state));
        assert!(doc.contains("<title>Axum App</title>"), "{doc}");
        assert!(doc.contains("name=\"description\""), "{doc}");
        assert!(doc.contains("&quot;quoted&quot;"), "{doc}");
        assert!(doc.contains("id=\"ferrum-data\""), "{doc}");
        assert!(doc.contains("Ada"), "{doc}");
        assert!(doc.contains("<div id=\"app\"><div>"), "{doc}");
        ferrum_core::head::clear_head();
    }

    #[tokio::test]
    async fn server_fn_route_rejects_missing_csrf_header() {
        use axum::body::Body;
        use axum::http::Request;
        use tower::ServiceExt;

        async fn handler(
            _h: HeaderMap,
            Json(args): Json<serde_json::Value>,
        ) -> Json<Result<serde_json::Value, String>> {
            Json(Ok(args))
        }
        let app = axum::Router::new().route("/api/echo", server_fn_route("/api/echo", handler));

        // Without the header: 403.
        let res = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/echo")
                    .header("content-type", "application/json")
                    .body(Body::from("{\"x\":1}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN);

        // With the header: 200 and echoed payload.
        let res = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/echo")
                    .header("content-type", "application/json")
                    .header(CSRF_HEADER, "1")
                    .body(Body::from("{\"x\":1}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let bytes = axum::body::to_bytes(res.into_body(), usize::MAX)
            .await
            .unwrap();
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(v, serde_json::json!({"Ok": {"x": 1}}));
    }

    #[tokio::test]
    async fn ssr_stream_yields_document_in_order() {
        use axum::body::to_bytes;
        let app = rsx! {
            <>
                h1 { "Title" }
                p { "body" }
            </>
        };
        let resp = ssr_stream("T", &app, None);
        let bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.starts_with("<!DOCTYPE html>"), "{text}");
        assert!(text.contains("<h1>Title</h1>"), "{text}");
        assert!(text.contains("<p>body</p>"), "{text}");
        assert!(text.trim_end().ends_with("</html>"), "{text}");
    }
}
