# Deployment

## Static hosting (CSR only)

Build the client and serve the directory; no server runtime needed:

```bash
cd examples/todo && trunk build --release --dist dist   # or: wasm-pack build --release
# serve dist/ from any static host / CDN
```

Caveat: `trunk build --release` currently fails in its `wasm-opt` step
for this workspace (feature-detection vs `strip=true`; see
`benchmarks/compare/SIZES.md` and `examples/fullstack/README.md`).
Dev trunk builds and `wasm-pack build --release` work today.

## SSR on a server (Axum)

```bash
cargo build --release -p example-fullstack --bin example-fullstack-server
FERRUM_STATIC_DIR=/path/to/dist-client PORT=3000 ./target/release/example-fullstack-server
```

`ferrum-axum` provides the building blocks for your own app:
`ssr_document` / `ssr_stream` handlers, `static_assets` (Tower
`ServeDir`), and `server_fn_route` for `#[server]` functions.
Streaming is in-order chunk streaming of a pre-rendered tree;
suspended suspense boundaries emit their fallback inline.

For deferred suspense streaming (Phase 8), use `ssr_stream_deferred`
(pump + max-passes): the shell carries fallbacks in `ferrum-seg-N`
segments, the pump closure resolves outstanding work between render
passes (e.g. drains your executor), and resolved segments are
patched into the shell out of order (`<template>` + inline script —
allow `'unsafe-inline'` for those chunks in your CSP, or keep the
fallbacks). See `ferrum_ssr::DeferredStream` for the protocol.

## Actix

`ferrum-actix` (Phase 7) mirrors `ferrum-axum`: `ssr_document` /
`ssr_stream` / `ssr_stream_deferred` (Phase 8), `static_assets`, and
`server_fn_route` with the same `#[server]` wire format
(`POST /api/<fn>` with JSON args, `x-ferrum-request: 1` header).

## Edge / Wasm runtimes

Not supported or measured yet. Ferrum’s server path assumes a native
Axum/Actix process; nothing in `ferrum-axum`/`ferrum-actix`/`ferrum-ssr` is tested on
edge Wasm runtimes (no threads, no `std::net`). Treat as future work.
