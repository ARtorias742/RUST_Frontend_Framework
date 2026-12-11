# Changelog

All notable changes to Ferrum. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/); versioning is
semver from 1.0.

## [0.1.0-alpha] — unreleased

First public alpha. The architecture is in place; the API is not stable.

### Added

- `ferrum-core`: `VNode` IR, `rsx!`, `#[component]`, hooks (`use_state`,
  `use_effect`, `use_memo`, `use_callback`, `use_ref`, `use_reducer`,
  `use_context`, `use_id`, `use_custom_rc`).
- `ferrum-reconciler`: keyed diffing, hydration with mismatch recovery.
- `ferrum-web`: `web-sys` backend, `AppHandle`, browser history.
- `ferrum-testing`: headless DOM + `TestRenderer`.
- `ferrum-router`, `ferrum-data`, `ferrum-styling`, `ferrum-lazy`.
- `ferrum-components`: 41 widgets + `CATALOG` + headless behavior
  (`FocusScope`, `RovingTabIndex`, `PortalHost`).
- `ferrum-ssr`: string/writer/stream/document rendering.
- `ferrum-devtools`: inspector, state timeline, network panel, overlay.
- `ferrum-security`: HTML sanitizer, CSP builder, no-eval lint.
- `ferrum`: 0.1 facade + `prelude`.
- **Ecosystem closure (Phase 7)**: DOM portals (`VNode::Portal`,
  `Portal { to: "id" } { children }` in `rsx!`; web + headless backends
  resolve the target by id, inline fallback when missing, SSR renders
  inline and hydration moves nodes into the target preserving instances);
  i18n runtime in `ferrum-core` (`Catalog`/`Translator`/`use_i18n`/
  `i18n_provider`, locale fallback chain, interpolation, simplified
  plurals; CSR/headless/SSR); signals hardening (sound clone-on-read
  `get()` with zero-clone `with()`, real deferring/deduping `batch()`,
  glitch-free diamond propagation — memos invalidated-then-queued,
  effects run once with consistent values); `rsx!` compile-fail doctests.
  Tests: `ferrum-testing/tests/phase7.rs` (8), SSR portal/i18n (2),
  signals (16 lib tests incl. zero-glitch diamond).
- **Deferred rendering (Phase 8)**: streaming SSR suspense
  (`ferrum_ssr::DeferredStream`/`render_deferred`: multi-pass render
  where the shell carries suspended fallbacks in `ferrum-seg-N`
  segments and resolved segments are patched in out of order via
  `<template>` + inline script chunks; the caller pumps its executor
  between passes, e.g. draining a `ferrum_data` queue; single-pass
  `render_to_string`/`render_stream` behaviour unchanged), wired as
  `ssr_stream_deferred` in both `ferrum-axum` and `ferrum-actix`;
  `ferrum-lazy` hardening (`ChunkCache` shared/deduplicating chunk
  loads with `preload` + `LazyChunk`, retryable `FallibleLazy` with
  typed error fallback — `attempt` prop bump reloads); timed exit
  presence (`TransitionTimed` + injected `ExitScheduler`, the timer
  runtime `Transition` was waiting for); native backend parity
  (`ferrum-native` portal targets resolved by `id`, fuller
  accessibility tree — landmarks, heading levels,
  `aria-labelledby`/`label` name resolution, decorative `img`/`hidden`
  exclusion — and `NativeApp::find_by_id`); **reconciler bug fix**:
  mounted components now store their `key`, so keyed *component*
  children actually match by key in `plan_children` (previously only
  elements exposed keys, so keyed components remounted with fresh
  hook state on every update — all backends). Tests:
  `ferrum-ssr/tests/phase8.rs` (9, incl. `use_query_suspend` across
  passes), `ferrum-lazy/tests/phase8.rs` (5), `ferrum-testing/tests/
  phase8.rs` (5), `ferrum-native/tests/phase8.rs` (8), Axum + Actix
  deferred-stream tests. Still blocked, unchanged: runtime-owned
  async streaming (the pump/executor stays the caller's), wasm
  dynamic-`import()` code splitting (needs a bundler pipeline),
  state-preserving hot patching in `ferrum dev`.
- **Phase 7 (second batch)**: drag-and-drop helpers
  (`ferrum_components::dnd`: `DragSession`/`Draggable`/`DropZone`/
  `reorder`), animation (`flip_transform` FLIP math + `Transition`
  presence; catalog now 44 components), IndexedDB wrapper
  (`ferrum_web::idb`, feature `idb`), trybuild exact `rsx!` error
  snapshots (`ferrum-macro/tests/ui`), and `ferrum-actix` crate
  (Actix Web SSR/stream/CSRF-guarded server fns/static assets).
- **DX + ecosystem (Phase 5/6)**: `ferrum new` templates now use git
  deps (work before crates.io publish; spa template compiles verified);
  `ferrum fmt` (cargo fmt + rsx! re-indenter, `crates/ferrum-cli/src/format.rs`);
  type-safe routing `#[derive(Route)]` (typed `to_path`/`from_path`/
  `rules()`); DevTools stays opt-in (separate crate not in minimal apps).
  Ecosystem: `ferrum-web` storage/node-ref/upload helpers, WebSocket +
  EventSource helpers (features), passive-listener suffix convention,
  keyboard `FerrumEvent::key` + controlled-input cursor preservation,
  `VirtualList` component, Tabs arrow/Home/End keyboard navigation,
  Modal Escape-to-close, `docs/ECOSYSTEM.md` + `docs/MIGRATION.md`.
- **UI redesign**: global `base_css()` (reset/typography/focus ring)
  injected by web+SSR, `css_hover!`/`css_focus!` pseudo-class rules
  (Button/Input/Table polish, `--border` token fixes), redesigned
  showcase (hero, theme toggle, card grid, interactive demos);
  axe-core audit on showcase: 0 violations.
- **Full-stack (Phase 4)**: new `ferrum-axum` crate (Axum 0.7 SSR
  document/stream handlers, static assets, CSRF-guarded
  `server_fn_route`); `#[server]` macro in `ferrum-macro`
  (client stub via `ferrum_web::client::call_server`, native-only
  server body/handler/route generation); serialized hydration state
  (`render_document_with_state`, `ferrum_web::hydration_data`,
  `ferrum_data::Client::prime` — no double fetch); head/meta
  management (`Title`/`MetaTag`/`LinkTag` in `ferrum-core`, emitted
  by SSR and applied by the web renderer with SSR-tag dedupe);
  `examples/fullstack` (Axum server + SSR/hydration + `#[server]`
  login/register/list_users over an in-memory demo DB; browser-verified
  sign-in flow in headless Chrome). Actix and edge runtimes documented
  as not implemented (`docs/DEPLOYMENT.md`).
- **Correctness gaps (Phase 3)**: error boundaries (`ErrorBoundary`,
  caught panics → fallback + `on_error`, reported to DevTools; native/
  unwind only — wasm `panic="abort"` cannot catch) and suspense
  (`Suspense`, `ferrum_data::use_query_suspend`; suspended subtrees
  keep hooks/subscriptions with DOM detached) in core, reconciler,
  `rsx!`, and SSR (inline fallback, no streaming deferral);
  generation-guarded `use_query` (invalidate discards in-flight
  results); `FerrumEvent::prevent_default/stop_propagation` applied
  to DOM events; hydration `warnings` surfaced + `console.warn` in
  debug; opt-in `ferrum_web::init_panic_hook()`; listener diffing by
  handler identity (no remove/add churn); **bug fix**: web
  `remove_listener` used the unstripped event name so listeners were
  never removed. Tests: `ferrum-testing/tests/phase3.rs` (11),
  SSR boundary tests (3), browser tests incl. 50× unmount leak loop
  (20/20 in headless Chrome).
- **Size/perf gate (Phase 2)**: `ferrum-web` router/styling are now
  opt-in features (default off; facade enables both); minimal
  `examples/hello-web`; `benchmarks/compare/` size gate
  (`measure.sh` + `budgets.json`, wired into CI) with measured
  competitor table (`SIZES.md`: Ferrum counter 186,495 B gzip vs
  Sycamore 184,655 / Yew 249,071 / Leptos 0.7 271,295 / Dioxus 0.6
  355,913; bare bindgen floor 132,761 B); js-framework-benchmark
  keyed implementation (`examples/js-framework-benchmark`) + vanilla
  baseline + CDP timing harness (`benchmarks/js-framework/`);
  `.cargo/config.toml` caps Cargo parallelism (`jobs = 2`, override
  with `-j`/env) so builds don't peg small machines at 100% CPU —
  see CONTRIBUTING.md. CI fixes: dropped deleted conformance step,
  corrected wasm-pack invocation (17/17 ferrum-web browser tests pass
  in headless Chrome).
- `ferrum-signals` (Phase 1 prototype, opt-in `signals` facade feature):
  dependency-free signals/memos/effects core, `examples/signals-counter`
  + `examples/signals-counter-web`, signals bench (`ferrum-bench`).
  **Not the default runtime** — measured comparison, limitations
  (prototype `get()` tradeoff, diamond glitches, no view layer yet) and
  the no-go-for-pivot decision: `docs/SIGNALS_BENCHMARK.md`,
  the strategy record (§10 of the internal phase log).
- `ferrum-cli`: `new` (4 templates), `dev` (SSE HMR), `build`
  (`--size-budget`), `check`, `doctor`, `release` (SBOM + gates).
  Registry logic folded in; `ferrum add` source distribution.
- CI: native tests, benches, fuzz targets.
- 3 example apps (`showcase`, `dashboard`, `blog`) + 13 total examples.
- `examples/realworld`: persistent task board demo (public API only).
- GitHub Pages docs + demo, release/publish/CodeQL/Dependabot workflows.
- `website-next`: Next.js 14 + Tailwind + shadcn/ui + Framer Motion site.
- `vscode-extension`: commands, snippets, rsx! highlighting, `.vsix` package.
- `scripts/install.sh` CLI installer; local release artifacts in `dist/`.
- `GOVERNANCE.md`, `SUPPORT.md`, `deny.toml`, clippy gate.

### Changed

- **License changed (breaking legal change, no code change)**: Ferrum is
  now dual-licensed — AGPL-3.0-or-later for open-source use, plus a separate
  commercial license from the copyright holder for use on non-AGPL terms
  (see `LICENSING.md`); previously Apache-2.0. Added `COPYRIGHT` notice and
  `SPDX-License-Identifier: AGPL-3.0-or-later` headers to all project source
  files. Releases distributed before this change remain under Apache-2.0 for
  the code exactly as distributed; AGPL applies from this change onward.
  Contribution terms updated in `CONTRIBUTING.md` (contributions are accepted
  under AGPL-3.0-or-later with a sublicense grant for commercial terms).
- **Crate consolidation**: 22 → 12 crates (removed `ferrum-ui`, `ferrum-ui-core`,
  `ferrum-conformance`; merged `ferrum-ui-core` into `ferrum-components`;
  folded `ferrum-registry` into `ferrum-cli`; moved `ferrum-native`,
  `ferrum-spikes` to `experimental/`).
- **README accuracy**: Fixed false claims ("40 components" → 30,
  "wasm tests in CI" → not yet, "deployed demo/docs" → not yet,
  "ferrum-framework crate" → `ferrum` facade, `cd ferrum` → repo dir).
- **Primary target documented**: Web (CSR + SSR + hydration) only.
  Native backend frozen behind `experimental/`.
- **Differentiator under evaluation**: Fine-grained reactivity (signals).
  Phase 1 prototype measured (see SIGNALS_BENCHMARK.md); not adopted as
  the default runtime yet.
- **React-conformance framing dropped**: Not a goal for Rust developers.

### Known limitations

- No real native window/GPU backend (moved to `experimental/`).
- No concurrent rendering or transitions. Error boundaries/Suspense exist with platform limits (see Phase 3 entry above).
- Browser matrix and Lighthouse not verified (zero Playwright runs in CI).
- Sanitizer/CSP not independently audited; fuzzing not yet run in CI.
- Bundle: hello-world 184,577 B gzip (raw cargo wasm). The old "150 KB 1.0 target" is withdrawn as unattainable under the current pipeline (bare wasm-bindgen floor alone is 132,761 B); budgets now gated in `benchmarks/compare/budgets.json`.
- Not published to crates.io; no signed artifacts; no docs site.
- `ferrum dev` HMR not implemented (stub loops forever).

[0.1.0-alpha]: https://github.com/ferrum-rs/ferrum/releases/tag/v0.1.0-alpha