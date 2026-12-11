# Ferrum Fullstack Example (Axum + SSR + `#[server]`)

One shared component tree (`src/shared.rs`) used by:

- the **Axum server** (`src/main.rs`, native binary): SSR for `/`,
  `#[server]` endpoints (`/api/login`, `/api/register`, `/api/list_users`),
  static client assets. User DB is in-memory with demo seeds
  `ada/lovelace` and `grace/hopper` — **demo auth only** (plain-text
  passwords, counter tokens; do not ship this shape).
- the **WASM client** (`src/lib.rs`): hydrates the SSR document when
  present (else client-renders), primes the `ferrum-data` cache from
  the embedded hydration state (no double fetch for the user list),
  and signs in via the generated `login` client stub.

## Run (dev)

On a small machine, cap parallelism first (see CONTRIBUTING.md):
`export CARGO_BUILD_JOBS=1` or use `-j 2`.

```bash
# 1. Build the client (dev profile: trunk release currently fails in
#    wasm-opt feature detection — see "Known issue" below)
cd examples/fullstack && trunk build --dist dist-client

# 2. Run the server (from repo root)
FERRUM_STATIC_DIR=$PWD/examples/fullstack/dist-client \
  cargo run -p example-fullstack --bin example-fullstack-server
# → http://localhost:3000  (PORT env to change)
```

Verify without a browser:

```bash
curl -s localhost:3000/ | grep -o 'ada\|ferrum-data'        # SSR + primed state
curl -s -X POST localhost:3000/api/login \
  -H 'content-type: application/json' \
  -d '{"username":"ada","password":"lovelace"}'              # expect 403 (CSRF header)
curl -s -X POST localhost:3000/api/login \
  -H 'content-type: application/json' -H 'x-ferrum-request: 1' \
  -d '{"username":"ada","password":"lovelace"}'              # expect {"Ok":{...}}
```

## How the pieces fit

- `#[ferrum_core::server]` on `login`/`register`/`list_users` generates
  client stubs (POST JSON via `ferrum_web::client::call_server`), server
  bodies (`*_server`, native only), Axum handlers, and `*_route()`
  mounters. Args/returns must be `Serialize + DeserializeOwned`;
  return type must be `Result<T, E>`. User crates need a direct
  `serde` (derive) dependency.
- CSRF: server routes reject POSTs without `x-ferrum-request: 1`.
  That is a deterrent (custom headers can’t be sent by simple
  cross-site forms), **not authentication** — validate sessions in
  the server fn body, as `login` shows.
- Hydration data: the server primes its own cache and embeds the same
  payload (`ferrum_axum::ssr_document`); the client reads it with
  `ferrum_web::hydration_data` (feature `hydration-data`) and calls
  `Client::prime`, so `use_query("users:0")` is `Ok` on first render.
- Head/meta: `Title`/`MetaTag` components register entries during
  render; SSR emits them in `<head>`, the client applies them after
  commit (and de-dupes against SSR-emitted tags).

## Known issue: `trunk build --release`

Trunk’s `wasm-opt` step currently fails validating this workspace’s
WASM (bulk-memory ops emitted by rustc 1.100 are rejected without
feature flags; trunk derives flags from a `target_features` section
that `strip=true` removes — see benchmarks/compare/SIZES.md). Workarounds
today: dev `trunk build`, or `wasm-pack build --release` + manual
`wasm-opt -Oz --enable-bulk-memory …` (see SIZES.md for exact flags).
Fixing the shipped pipeline (strip vs wasm-opt) is a Phase 2 follow-up.

## Deployment

Static CSR: serve the trunk/wasm-pack `dist-client` output from any
static host. SSR: run the server binary (one process; put it behind
your platform’s reverse proxy / container build). See
`docs/DEPLOYMENT.md`. Actix support is not implemented (Axum is
priority 1); an Actix adapter would implement the same
`render_document` / server-fn handler contract.
