# Ferrum

> **Alpha — 0.1.0. Not production-ready. Do not ship to end users yet.**
>
> Ferrum is a Rust frontend framework with a React-shaped API: `rsx!` +
> `#[component]`, hooks, keyed reconciliation, SSR/hydration, routing, data,
> scoped styling, a 44-component library, DevTools, and a native scene-graph
> backend (experimental). This is a **public alpha** to validate the architecture
> and API with real users. Expect breaking changes before 1.0.

Ferrum is developed in the open. The goal is a small, explicit, safe
alternative to JS-first frameworks — not a React clone.

## Status (Verified)

| Area | State |
|---|---|
| Core IR, `rsx!`, components, hooks | Working, tested natively |
| Keyed reconciler + hydration | Working, tested natively; **browser hydration not verified** |
| Web renderer (`web-sys`) | Implemented; **WASM tests not in CI** |
| SSR (string/stream/document) | Working, tested natively; deferred Suspense streaming (Phase 8, `DeferredStream`) also tested natively, browser patch execution not verified |
| Full-stack (Axum + `#[server]` + hydration state) | Working (`ferrum-axum`, `ferrum-actix`, `examples/fullstack`, browser-verified login flow) |
| Router + data (`use_query`) | Working, tested natively |
| Styling + themes + 44 components | Working; axe audit on showcase: **0 violations** (2025-11-25) |
| DevTools (inspector/timeline/network) | Working; **not stripped from release by default** |
| Native renderer | **Experimental** — scene graph + accessibility tree + portal-by-id (Phase 8); no window/GPU |
| Signals prototype (`ferrum-signals`, feature `signals`) | Working core (signals/memos/effects); **not the default runtime** — see `docs/SIGNALS_BENCHMARK.md` |
| Security (sanitizer/CSP) | Basic, **not audited**; fuzz targets exist, not run in CI |
| Browser matrix / Lighthouse | **Not verified** |
| API stability | **None** — 0.1 alpha |
| Bundle | hello-world 184,577 B gzip, counter 186,495 B (raw cargo wasm; gate: `benchmarks/compare/measure.sh`, budgets in `benchmarks/compare/budgets.json`). Bare wasm-bindgen floor is 132,761 B — see `benchmarks/compare/SIZES.md` incl. competitor table |

## Install

The crates are not on crates.io yet. Use the workspace directly:

```bash
# 1. Clone and run examples
git clone https://github.com/ARtorias742/RUST_Frontend_Framework
cd RUST_Frontend_Framework

# 2. CLI from source (scaffold, dev server, build, release)
cargo install --path crates/ferrum-cli --locked

# 3. VS Code extension: build from source
cd vscode-extension && npm install && npm run build && npm run package
```

## Ferrum UI

```bash
ferrum add button dialog menu tabs toast
ferrum list
```

Source-distributed components land in `src/ui/`; edit them freely. The
headless behavior (focus scope, roving tabindex) lives in `ferrum-components`.

## Quickstart

```bash
git clone https://github.com/ARtorias742/RUST_Frontend_Framework
cd RUST_Frontend_Framework

# Native debug render (no browser needed)
cargo run -p example-counter

# Browser (requires trunk)
rustup target add wasm32-unknown-unknown
cargo install trunk
trunk serve examples/counter-web
```

A minimal component:

```rust
use ferrum_core::{component, rsx, use_state, VNode};
use ferrum_web::AppHandle;
use wasm_bindgen::prelude::*;

#[component]
fn Counter() -> VNode {
    let (count, set) = use_state(|| 0i32);
    rsx! {
        div {
            h1 { "Ferrum" }
            button { onclick: move |_| set.update(|c| c + 1), "Count: {count}" }
        }
    }
}

#[wasm_bindgen(start)]
pub fn start() {
    let document = web_sys::window().unwrap().document().unwrap();
    let root = document.get_element_by_id("app").unwrap();
    let app = AppHandle::new(root);
    app.render(|| rsx! { Counter {} });
    app.forget();
}
```

More examples: `examples/counter`, `todo`, `form`, `hooks`, `spa`, `ssr`,
`devtools`, `showcase`, `dashboard`, `blog`, `realworld`.

**Note:** The live demo and docs site are **not yet deployed**.

## Website & VS Code Extension

The marketing site (`website-next/`) and VS Code extension (`vscode-extension/`)
are maintained but **not on the critical path**. They may move to separate repos.

```bash
# Website (Next.js 14 + Tailwind)
cd website-next && npm install && npm run dev

# VS Code Extension
cd vscode-extension && npm install && npm run build && npm run package
```

## Architecture

| Crate | Role |
|---|---|
| `ferrum-core` | `VNode` IR, hooks runtime, events, `rsx!`/`#[component]` macros |
| `ferrum-macro` | Proc macros (`rsx!`, `#[component]`, `css!`) |
| `ferrum-reconciler` | Renderer-agnostic keyed diffing + hydration |
| `ferrum-web` | `web-sys` backend + `AppHandle` |
| `ferrum-testing` | Headless DOM + `TestRenderer` |
| `ferrum-router` | Routes, params, redirects, nested layouts |
| `ferrum-data` | Query cache, dedup, `use_query` |
| `ferrum-styling` | Scoped CSS, design tokens, themes |
| `ferrum-components` | 44 widgets + `CATALOG` + headless behavior |
| `ferrum-ssr` | String/writer/stream/document rendering |
| `ferrum-cli` | Scaffolding, dev server, build, release gates |

**Experimental (not on critical path):** `ferrum-native`, `ferrum-devtools`, `ferrum-security`, `ferrum-lazy` — feature-gated or in `experimental/`.

## Testing

```bash
cargo test --workspace            # native suite (all passing)
cargo bench -p ferrum-bench       # reconcile / startup / soak
scripts/check-size.sh             # gzip wasm budget (after release build)
```

**Not yet in CI:**
- WASM tests (`wasm-pack test --chrome --firefox`)
- Browser matrix (Playwright: Chrome, Firefox, Safari/WebKit)
- Fuzzing (`cargo-fuzz` on sanitizer, reconciler, SSR)
- Accessibility (axe-core)

## Known Gaps (Blocking Real Apps)

- **Error boundaries exist but are platform-limited** — `ErrorBoundary { fallback, on_error }` catches render panics on native/unwind targets and records errors on wasm; under the release profile (`panic="abort"`, and wasm32 std generally) panics abort and cannot be caught.
- **Suspense exists (CSR)** — `Suspense { fallback }` + `use_query_suspend`; suspended subtrees keep state/subscriptions (DOM detached). SSR suspense has inline fallback (single-pass) plus **deferred multi-pass streaming** (Phase 8: `ferrum_ssr::DeferredStream`, shell `ferrum-seg-N` segments patched out-of-order via `<template>` + inline script; caller pumps its executor between passes) — but the streaming is **caller-driven, not runtime-owned async**, and browser patch execution + streaming-SSR hydration are not yet verified in a browser
- **Events: per-node listeners** (justified in `ferrum-web` docs; no delegation; passive via `_passive` suffix convention, e.g. `onscroll_passive`). `prevent_default`/`stop_propagation` on `FerrumEvent` are applied to the DOM event. IME/composition passes through as ordinary listeners (dispatch-tested in browser; no real-IME test).
- **No controlled input cursor preservation** (value property is reset per update)
- **Memory:** native soak bench + 50× mount/unmount browser leak test (listeners + DOM) pass; **no heap-snapshot proof in a real browser session yet**
- **Panics:** `ferrum_web::init_panic_hook()` (console.error) is opt-in — call it at startup; it is deliberately not auto-installed in `AppHandle::new` (breaks wasm test harnesses)
- **Hydration mismatches** now surface as `HydrationStats.warnings` and `console.warn` in debug builds, with client-render recovery per subtree
- **Server functions exist for Axum and Actix** (`#[server]`, CSRF header guard, JSON wire format) — demo-grade auth in the example is in-memory/plain-quoted and must not ship as-is
- **Head/meta management exists** (`Title`/`MetaTag`/`LinkTag`, SSR + CSR)
- **Code-splitting boundary exists** (`ferrum-lazy`: fallback-until-loaded, Phase 8 `ChunkCache` dedup/preload + retryable `FallibleLazy`) — but **no dynamic `import()` integration** yet (needs a bundler pipeline; the loader future is where `import()` plugs in)
- **Full-stack example exists** (`examples/fullstack/`: Axum + SSR/hydration-primed data + login/register server fns; in-memory demo DB)
- **No crates.io release**, docs site, or signed artifacts

## Why Ferrum (Current)

- **Rust end to end.** One language, one type system, no JS bridge in your component code.
- **Small explicit core.** A tiny VNode IR; web and headless are replaceable backends over one reconciler.
- **Safe by default.** No `eval`, escaped SSR, allowlist sanitizer, nonce CSP.
- **Batteries for the 80%.** Router, data, styling, 44 components, DevTools, SSR — without leaving the Rust crate graph.

**Differentiator under evaluation:** Fine-grained reactivity (signals). Phase 1 prototype measured: propagation ~10× cheaper than a vdom list re-render (excl. DOM writes), bundle only −9% at hello-world scale (bindgen floor dominates). **Not yet the default runtime.** See `docs/SIGNALS_BENCHMARK.md`.

*It is not trying to be React. It is trying to be the smallest Rust framework that can build a real app without a JS toolchain.*

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md),
[GOVERNANCE.md](GOVERNANCE.md), [SUPPORT.md](SUPPORT.md), and
[CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md). Security reports:
[SECURITY.md](SECURITY.md).

## Release

```bash
scripts/alpha-check.sh
# build wasm + SBOM + checksums into dist/
git tag -a v0.1.0-alpha -m "Ferrum 0.1.0-alpha"
git push origin main --follow-tags
```

Pushing the tag triggers `.github/workflows/release.yml` (GitHub release,
SBOM, checksums). Publishing to crates.io is a separate workflow that needs
`CARGO_REGISTRY_TOKEN`.

## License

Copyright (c) 2025-2026 Ferrum contributors. Ferrum is **dual-licensed**: free
software under the GNU Affero General Public License, version 3 or (at your
option) any later version (AGPL-3.0-or-later) — see [LICENSE](LICENSE). If you
want to use Ferrum commercially on terms the AGPL does not allow (e.g. in a
proprietary-closed product or a hosted service without AGPL source
disclosure), you need a separate commercial license from the copyright
holder. See [LICENSING.md](LICENSING.md) and [COPYRIGHT](COPYRIGHT).

---

## Configuration

No runtime configuration is required; sensible defaults are built in.
