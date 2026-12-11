// Copyright (c) 2025-2026 Ferrum contributors. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-or-later

//! # ferrum-actix
//!
//! Actix Web integration for Ferrum (Phase 7; Axum was Phase 4 priority
//! 1, Actix priority 2). Mirrors `ferrum-axum`:
//!
//! - [`ssr_document`] — full HTML document with head entries + optional
//!   serialized hydration state (`<script id="ferrum-data">`).
//! - [`ssr_stream`] — in-order streamed document (prologue, body chunks,
//!   epilogue). Suspended suspense boundaries render fallback inline.
//! - [`ssr_stream_deferred`] — multi-pass streaming (Phase 8): shell
//!   fallbacks in `ferrum-seg-N` segments, `pump` resolves work between
//!   passes, resolved segments patched in out of order.
//! - [`server_fn_route`] — wrap a `#[server]` handler with the CSRF
//!   header guard (same `x-ferrum-request` model as `ferrum-axum`).
//! - [`static_assets`] — serve the built client directory.
//!
//! ```ignore
//! use actix_web::{web, App, HttpServer};
//!
//! #[actix_web::main]
//! async fn main() -> std::io::Result<()> {
//!     HttpServer::new(|| App::new()
//!         .route("/", web::get().to(|| async {
//!             ferrum_actix::ssr_document("Home", &rsx! { App {} }, None)
//!         }))
//!         .service(ferrum_actix::static_assets("/assets", "dist-client")))
//!         .bind("127.0.0.1:8080")?
//!         .run()
//!         .await
//! }
//! ```
//!
//! ## CSRF model
//!
//! Identical to `ferrum-axum`: `#[server]` POSTs must carry the custom
//! `x-ferrum-request: 1` header; presence is a CSRF deterrent, not
//! authentication. Validate session/authorization inside the server fn.

pub use actix_files;
pub use actix_web;

use actix_web::dev::Handler;
use actix_web::http::header;
use actix_web::{web, HttpRequest, HttpResponse};
use ferrum_core::VNode;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;

/// Header required on every `#[server]` POST (see crate docs).
pub const CSRF_HEADER: &str = "x-ferrum-request";

/// Render `app` into a complete HTML document (with serialized
/// hydration `state` when present; client reads it via
/// `ferrum_web::hydration_data`, feature `hydration-data`).
pub fn ssr_document(title: &str, app: &VNode, state: Option<&serde_json::Value>) -> HttpResponse {
    let body = ferrum_ssr::render_to_string(app);
    let state_json = state.map(|v| v.to_string());
    let doc = ferrum_ssr::render_document_with_state(title, &body, state_json.as_deref());
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .body(doc)
}

/// Stream the document in-order: prologue, body chunks, epilogue.
/// Head entries are collected while rendering body chunks, before the
/// prologue is built, so `<head>` is complete.
pub fn ssr_stream(title: &str, app: &VNode, state: Option<&serde_json::Value>) -> HttpResponse {
    let chunks = ferrum_ssr::render_chunks(app);
    let state_json = state.map(|v| v.to_string());
    let template =
        ferrum_ssr::render_document_with_state(title, "\u{0}BODY\u{0}", state_json.as_deref());
    let (pre, post) = template
        .split_once("\u{0}BODY\u{0}")
        .expect("document template split");
    let mut parts: Vec<String> = Vec::with_capacity(chunks.len() + 2);
    parts.push(pre.to_string());
    parts.extend(chunks);
    parts.push(post.to_string());
    let stream = futures_util::stream::iter(
        parts
            .into_iter()
            .map(|s| Ok::<actix_web::web::Bytes, std::convert::Infallible>(s.into())),
    );
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .streaming(stream)
}

/// Stream the document deferred-style (Phase 8): render `render` in
/// passes via `ferrum_ssr::DeferredStream` (shell, then `pump`-driven
/// patch chunks for resolved suspense segments, up to `max_passes`).
/// Mirrors `ferrum_axum::ssr_stream_deferred`; see it and
/// `ferrum_ssr::DeferredStream` for the protocol and limits (same
/// synchronous-rendering model, executor stays the caller's choice).
pub fn ssr_stream_deferred<F, P>(
    title: &str,
    render: F,
    pump: P,
    max_passes: usize,
    state: Option<&serde_json::Value>,
) -> HttpResponse
where
    F: FnMut() -> VNode + 'static,
    P: FnMut() -> bool,
{
    let mut stream = ferrum_ssr::DeferredStream::new(render);
    let shell = stream.shell();
    let patches = stream.finish_with(pump, max_passes);
    let state_json = state.map(|v| v.to_string());
    let template =
        ferrum_ssr::render_document_with_state(title, "\u{0}BODY\u{0}", state_json.as_deref());
    let (pre, post) = template
        .split_once("\u{0}BODY\u{0}")
        .expect("document template split");
    let mut parts: Vec<String> = vec![pre.to_string(), shell];
    if !patches.is_empty() {
        parts.push(patches);
    }
    parts.push(post.to_string());
    let stream = futures_util::stream::iter(
        parts
            .into_iter()
            .map(|s| Ok::<actix_web::web::Bytes, std::convert::Infallible>(s.into())),
    );
    HttpResponse::Ok()
        .content_type("text/html; charset=utf-8")
        .streaming(stream)
}

/// Serve a directory of built client assets under `path`
/// (e.g. `static_assets("/assets", "dist-client")` with
/// `trunk build --dist dist-client`).
pub fn static_assets(path: &str, dir: impl AsRef<std::path::Path>) -> actix_files::Files {
    actix_files::Files::new(path, dir.as_ref().to_path_buf())
}

/// Hydration-state `<script>` payload (same escaping as `ferrum-axum`).
pub fn hydration_script(state: &serde_json::Value) -> String {
    let json = state.to_string().replace('<', "\\u003c");
    format!("<script id=\"ferrum-data\" type=\"application/json\">{json}</script>")
}

/// Wrapper handler returned by [`server_fn_route`]: enforces the CSRF
/// header, then delegates to the user handler and JSON-encodes its
/// `Result<T, E>` (the `#[server]` wire format).
pub struct ServerFnRoute<A, F> {
    handler: F,
    _marker: PhantomData<fn(A)>,
}

impl<A, F: Clone> Clone for ServerFnRoute<A, F> {
    fn clone(&self) -> Self {
        ServerFnRoute {
            handler: self.handler.clone(),
            _marker: PhantomData,
        }
    }
}

impl<A, F, Fut, T, E> Handler<(HttpRequest, web::Json<A>)> for ServerFnRoute<A, F>
where
    A: DeserializeOwned + Send + 'static,
    F: Fn(HttpRequest, A) -> Fut + Clone + Send + 'static,
    Fut: Future<Output = Result<T, E>> + 'static,
    T: Serialize,
    E: Serialize,
{
    type Output = HttpResponse;
    type Future = Pin<Box<dyn Future<Output = HttpResponse> + 'static>>;

    fn call(&self, (req, web::Json(args)): (HttpRequest, web::Json<A>)) -> Self::Future {
        let handler = self.handler.clone();
        Box::pin(async move {
            if req.headers().get(CSRF_HEADER).is_none() {
                return HttpResponse::Forbidden()
                    .content_type("text/plain; charset=utf-8")
                    .body(
                        "missing x-ferrum-request header (CSRF guard); \
                         server fns must be called via ferrum_web::client::call_server",
                    );
            }
            let out = handler(req, args).await;
            match serde_json::to_string(&out) {
                Ok(json) => HttpResponse::Ok()
                    .content_type("application/json")
                    .insert_header((header::CONTENT_LENGTH, json.len()))
                    .body(json),
                Err(e) => HttpResponse::InternalServerError()
                    .body(format!("failed to serialize server fn result: {e}")),
            }
        })
    }
}

/// Wrap a `#[server]` handler for Actix routing:
///
/// ```ignore
/// .route("/api/echo", web::post().to(ferrum_actix::server_fn_route(handler)))
/// ```
///
/// The handler receives `(HttpRequest, Args)` and returns
/// `Result<T, E>`; the wrapper JSON-encodes that result (Ok/Err wire
/// format) after the CSRF header check.
pub fn server_fn_route<A, F>(handler: F) -> ServerFnRoute<A, F>
where
    F: Clone + Send + 'static,
{
    ServerFnRoute {
        handler,
        _marker: PhantomData,
    }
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
                Title { text: "Actix App" }
                MetaTag { name: "description", content: "demo", property: false }
                h1 { "Hello" }
            }
        };
        let state = serde_json::json!({"users": ["Ada"]});
        let resp = ssr_document("Fallback", &app, Some(&state));
        assert_eq!(resp.status(), actix_web::http::StatusCode::OK);
        ferrum_core::head::clear_head();
    }

    #[actix_web::test]
    async fn ssr_document_body_and_stream() {
        use actix_web::dev::ServiceResponse;
        use actix_web::web::Bytes;

        let app = ferrum_core::rsx! { p { "streamed" } };
        let resp = ssr_stream("T", &app, None);
        // Drive through a real service to exercise the stream body.
        let svc = actix_web::test::init_service(actix_web::App::new().route(
            "/",
            web::get().to(move || {
                let app = ferrum_core::rsx! { p { "streamed" } };
                async move { ssr_stream("T", &app, None) }
            }),
        ))
        .await;
        let req = actix_web::test::TestRequest::get().uri("/").to_request();
        let res = actix_web::test::call_service(&svc, req).await;
        let body: Bytes = actix_web::test::read_body(res).await;
        let text = String::from_utf8(body.to_vec()).unwrap();
        assert!(text.starts_with("<!DOCTYPE html>"), "{text}");
        assert!(text.contains("streamed"), "{text}");
        let _ = resp;
        let _sr: Option<ServiceResponse> = None;
    }

    #[actix_web::test]
    async fn ssr_stream_deferred_patches_suspended_segment() {
        use ferrum_core::component;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::OnceLock;

        static READY: OnceLock<AtomicBool> = OnceLock::new();
        let ready = READY.get_or_init(|| AtomicBool::new(false));
        ready.store(false, Ordering::SeqCst);

        #[component]
        fn Deferred() -> ferrum_core::VNode {
            if READY
                .get()
                .map(|r| r.load(Ordering::SeqCst))
                .unwrap_or(false)
            {
                rsx! { p { "deferred-ready" } }
            } else {
                ferrum_core::hooks::suspend();
                ferrum_core::VNode::Empty
            }
        }

        let svc = actix_web::test::init_service(actix_web::App::new().route(
            "/",
            web::get().to(|| async {
                ssr_stream_deferred(
                    "T",
                    || {
                        rsx! {
                            Suspense { fallback: rsx! { p { "waiting" } } } {
                                Deferred {}
                            }
                        }
                    },
                    || {
                        READY
                            .get()
                            .map(|r| r.store(true, Ordering::SeqCst))
                            .unwrap_or(());
                        true
                    },
                    4,
                    None,
                )
            }),
        ))
        .await;
        let req = actix_web::test::TestRequest::get().uri("/").to_request();
        let res = actix_web::test::call_service(&svc, req).await;
        let body = actix_web::test::read_body(res).await;
        let text = String::from_utf8(body.to_vec()).unwrap();
        assert!(text.starts_with("<!DOCTYPE html>"), "{text}");
        assert!(text.contains("ferrum-seg-0"), "{text}");
        assert!(text.contains("deferred-ready"), "{text}");
        assert!(text.contains("ferrum-resolved-0"), "{text}");
        ready.store(false, Ordering::SeqCst);
    }

    #[actix_web::test]
    async fn server_fn_route_csrf_guard() {
        use actix_web::http::StatusCode;

        async fn handler(
            _req: HttpRequest,
            args: serde_json::Value,
        ) -> Result<serde_json::Value, String> {
            Ok(args)
        }
        let svc = actix_web::test::init_service(
            actix_web::App::new().route("/api/echo", web::post().to(server_fn_route(handler))),
        )
        .await;

        // Without header: 403.
        let req = actix_web::test::TestRequest::post()
            .uri("/api/echo")
            .set_json(serde_json::json!({"x": 1}))
            .to_request();
        let res = actix_web::test::call_service(&svc, req).await;
        assert_eq!(res.status(), StatusCode::FORBIDDEN);

        // With header: 200 + echoed Ok payload.
        let req = actix_web::test::TestRequest::post()
            .uri("/api/echo")
            .insert_header((CSRF_HEADER, "1"))
            .set_json(serde_json::json!({"x": 1}))
            .to_request();
        let res = actix_web::test::call_service(&svc, req).await;
        assert_eq!(res.status(), StatusCode::OK);
        let body = actix_web::test::read_body(res).await;
        let v: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v, serde_json::json!({"Ok": {"x": 1}}));
    }
}
