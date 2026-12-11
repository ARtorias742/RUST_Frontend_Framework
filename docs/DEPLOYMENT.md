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
suspended suspense boundaries emit their fallback inline (no deferred
streaming yet).

## Edge / Wasm runtimes

Not supported or measured yet. Ferrum’s server path assumes a native
Axum/tokio process; nothing in `ferrum-axum`/`ferrum-ssr` is tested on
edge Wasm runtimes (no threads, no `std::net`). Treat as future work.

## Actix

Not implemented. Axum is the priority-1 integration (Phase 4); an
Actix adapter would reuse `ferrum_ssr::render_document_with_state`,
head entries, and the `#[server]` wire format
(`POST /api/<fn>` with JSON args, `x-ferrum-request: 1` header).
