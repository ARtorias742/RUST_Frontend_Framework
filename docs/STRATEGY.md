# Ferrum Strategy

**Status:** Phase 0 decision record; Phase 1 outcome appended below  
**Date:** 2025-11-25  
**Context:** Audit complete (`docs/AUDIT.md`). 22 crates, alpha core works, critical gaps block real apps.

---

## 1. Primary Target: WEB (CSR + SSR + Hydration)

**Decision:** Ferrum is a **web-first framework**. All core investment goes to:
- Client-side rendering (WASM + `web-sys`)
- Server-side rendering (string/stream + hydration)
- Full-stack integration (Axum first, Actix second)

**Freeze `ferrum-native`:**
- Move to `experimental/ferrum-native/`
- Keep scene graph + a11y tree (valuable for headless testing, snapshot diffing)
- **Do not advertise** as a backend until a real `winit`/`wgpu`/`AccessKit` platform adapter exists
- Gate behind `experimental-native` feature flag (default off)

**Marketing site & VS Code extension:**
- Keep `website-next/` and `vscode-extension/` but **remove from critical path**
- Consider moving `website-next/` to separate repo (`ferrum-website`)
- VS Code extension: syntax highlighting + snippets only; **no diagnostics** until `rust-analyzer` macro support exists

---

## 2. Crate Consolidation (22 → 12)

| Current | Target | Rationale |
|---|---|---|
| `ferrum-core` | `ferrum-core` | Keep — IR, hooks, macros |
| `ferrum-macro` | `ferrum-macro` | Keep — proc macros separate for compile time |
| `ferrum-reconciler` | `ferrum-reconciler` | Keep — renderer-agnostic diffing |
| `ferrum-web` | `ferrum-web` | Keep — web-sys backend |
| `ferrum-router` | `ferrum-router` | Keep — routing is distinct |
| `ferrum-data` | `ferrum-data` | Keep — data layer is distinct |
| `ferrum-styling` | `ferrum-styling` | Keep — CSS/tokens are distinct |
| `ferrum-components` | `ferrum-components` | Keep — component library |
| `ferrum-ui-core` | **merge into `ferrum-components`** | Artificial split; headless behavior only used by components |
| `ferrum-ui` | **remove** | Empty re-export; `ferrum-components` is the public API |
| `ferrum-ssr` | `ferrum-ssr` | Keep — SSR is distinct |
| `ferrum-lazy` | **feature-gate in `ferrum-core`** | Single `Lazy` component; not worth a crate |
| `ferrum-devtools` | **feature-gate `devtools` in `ferrum-core`** | Strip from release by default; 20 KB gzip savings |
| `ferrum-security` | **feature-gate `security` in `ferrum-core`** | Small; keep as optional dependency |
| `ferrum-registry` | **fold into `ferrum-cli`** | Only used by CLI (`add`, `release`) |
| `ferrum-conformance` | **remove** | No tests; constant only |
| `ferrum-spikes` | **move to `experimental/`** | Prototypes, not product |
| `ferrum-native` | **move to `experimental/ferrum-native`** | No window/GPU path |
| `ferrum-testing` | `ferrum-testing` | Keep — headless test renderer |
| `ferrum-cli` | `ferrum-cli` | Keep — scaffolding + dev server |
| `example-shared` | **inline into examples** | Not a reusable crate |

**Result:** 12 publishable crates + 2 experimental. Fewer crates = easier publishing, versioning, onboarding.

---

## 3. Differentiator: Fine-Grained Reactivity (Signals)

**Decision:** **Option (c) — Fine-grained reactivity (signals) with a simpler mental model than hooks and no vdom diff.**

### Why Not the Others?

| Option | Rejected Because |
|---|---|
| (a) Smallest WASM bundle | Leptos/Sycamore already own this; hard to beat without sacrificing ergonomics. Bundle size is a **hygiene factor**, not a differentiator. |
| (b) Best DX/compile errors/hot reload | Requires massive compiler plugin investment; `rust-analyzer` macro support is the real lever, not framework-specific. |
| (d) Strongest a11y + security defaults | Table stakes for 1.0; not a *primary* differentiator. Everyone claims this. |

### Why Signals?

1. **Rust ownership model fits signals better than hooks.** Hooks require runtime order enforcement, `Rc<RefCell<>>` everywhere, and closure cloning. Signals are `Clone` handles to immutable state — natural in Rust.
2. **No vdom diff = smaller bundle + faster updates.** (Phase 2 measured: Leptos 0.7 defaults 271,295 B gzip for a counter — the earlier “~50 KB” claim here was unverified and is superseded by §11. Ferrum hooks counter: 186,495 B.)
3. **Simpler mental model.** `create_signal` → `read` / `write` / `track` vs. `use_state` + `use_effect` + dependency arrays + stale closure bugs.
4. **Compile-time reactivity tracking possible.** With a `#[component]` macro, we can auto-track signal reads (like Solid) without runtime dependency arrays.
5. **Differentiates from Dioxus/Yew/Leptos.** Leptos has signals *and* vdom; Ferrum can be **signals-only** (no vdom) — the "Solid of Rust".

### Prototype Plan: `ferrum-signals` (feature-gated)

| Metric | Hooks + vdom (current) | Signals (prototype) |
|---|---|---|
| Hello-world gzip | 186 KB | Target: **< 80 KB** |
| Counter update (1k nodes) | ~2-3 ms | Target: **< 0.5 ms** |
| Lines of runtime code | ~2,500 | Target: **~800** |
| Mental model complexity | High (hooks rules, deps) | Low (read/write) |
| Migration path | — | `use_state` → `create_signal` shim |

**Prototype scope (2 weeks):**
1. `ferrum-signals` crate: `Signal<T>`, `ReadSignal<T>`, `WriteSignal<T>`, `create_signal`, `create_memo`, `create_effect`
2. `#[component]` macro variant that auto-tracks reads (no dependency arrays)
3. `rsx!` integration (same syntax, different runtime)
4. Benchmark: counter, todo, 1k list reorder vs. current hooks+vdom
5. Report numbers in `docs/SIGNALS_BENCHMARK.md`

**Go/No-Go:** If signals prototype meets **< 100 KB gzip hello-world** and **< 1 ms for 1k reorder**, pivot the *default* runtime to signals. Keep hooks+vdom as `legacy-hooks` feature for migration.

---

## 4. Drop "React-Subset Conformance" Framing

**Decision:** Remove "20-check React-subset gate" from README, marketing, and roadmap.

**Rationale:**
- Matching React is not a selling point for Rust developers
- The conformance crate has **zero tests** — it was aspirational
- React's API is designed for JS (classes, `this`, mutable refs); Rust has better primitives
- **Goal:** "The smallest Rust framework that builds real apps without a JS toolchain" — not "React in Rust"

**Keep:** The test infrastructure (headless renderer, reconciler tests) — repurpose for *Ferrum's own* correctness suite.

---

## 5. Phase 1 Deliverables (Next 4 Weeks)

| Week | Deliverable |
|---|---|
| 1 | Consolidate crates (22 → 12); move native/spikes/conformance to `experimental/`; fix README |
| 2 | `ferrum-signals` prototype + benchmarks; go/no-go decision |
| 3 | Error boundaries + Suspense (blocking real apps) |
| 4 | Axum integration crate (`ferrum-axum`); full-stack example skeleton |

---

## 6. Non-Goals (Explicit)

- Native GPU backend (winit/wgpu/AccessKit) — **not before 1.0**
- React compatibility / JSX interop — **never**
- WASM GC / component model — **watch, don't build**
- Custom compiler / rustc plugin — **upstream to rust-analyzer**
- Visual editor / no-code — **out of scope**

---

## 7. Success Metrics for 0.2 (3 Months)

| Metric | Target |
|---|---|
| Hello-world gzip (signals) | **< 80 KB** |
| Counter update (1k items) | **< 1 ms** |
| TodoMVC lines of code | **< 150** (vs. ~200 hooks) |
| Full-stack example (auth + DB) | **Working end-to-end** |
| Browser matrix (Playwright) | **Chrome + Firefox + WebKit green** |
| A11y audit (axe-core) | **0 violations on 10 core components** |
| Fuzzing (CI) | **0 crashes in 24h** |
| Published crates | **12 on crates.io** |

---

## 8. Risk Mitigation

| Risk | Mitigation |
|---|---|
| Signals prototype fails size/perf | Keep hooks+vdom as default; signals stay experimental |
| Crate consolidation breaks downstream | No downstream yet (pre-1.0); do it now |
| Axum integration too complex | Start with minimal `render_to_string` + hydration handler; iterate |
| Team bandwidth | Scope is fixed: **web only, 12 crates, signals pivot** |

---

## 9. Updated "Why Ferrum" (For README)

> **Ferrum is the smallest Rust frontend framework that builds real apps without a JS toolchain.**
>
> - **Fine-grained reactivity (signals)** — no vdom diff, no hook rules, no dependency arrays. State is `Signal<T>`; reads auto-track; updates are surgical.
> - **Tiny WASM** — < 80 KB gzip hello-world (vs. 150-200 KB for Leptos/Dioxus/Yew).
> - **One language, full stack** — Axum server functions with type-safe RPC, streaming SSR, serialized hydration (no double fetch).
> - **Safe by default** — no `eval`, escaped SSR, allowlist sanitizer, nonce CSP, `#![forbid(unsafe_code)]` in core.
> - **Batteries included** — router, data, styling, 30 accessible components, DevTools — all opt-in, tree-shaken.
>
> *Not a React clone. Not a Leptos clone. The Rust-native choice.*


---

## 10. Phase 1 Outcome (measured — see docs/SIGNALS_BENCHMARK.md)

Prototype built (`crates/ferrum-signals`, facade feature `signals`, default
off) and measured 2025-11-25 / rustc 1.100.0:

- Propagation: 1,000-signal fan-out 0.181 ms vs hooks+vdom 1,000-child
  reorder 2.079 ms/update. **Not apples-to-apples** (signals bench excludes
  DOM writes; reconcile includes re-render + diff + DOM moves).
- Bundle (raw cargo wasm, gzip, no wasm-opt available): bare
  wasm-bindgen+web-sys floor **132,761 B**; signals counter **168,878 B**;
  hooks counter **186,469 B** (−9.4%). The “< 100 KB” go/no-go criterion
  is **not met and was unattainable on this stack** (floor alone exceeds
  it); it is superseded by “re-measure after the Phase 2 wasm-opt pipeline”.
- Ergonomics: signals simplify state logic, but with no view layer yet the
  signals counter is *more* imperative-DOM code than the `rsx!` counter.
- Unresolved before any pivot: sound `get()` API (current `&T` via raw
  pointer is prototype-only), diamond glitches, `batch()` deferral,
  signals view layer + SSR story.

**Decision: NO-GO for pivoting the default runtime now. GO for continuing
signals as an opt-in prototype.** Hooks+vdom stays default. Re-decide
after Phase 2 (optimized size pipeline, competitor baselines) and a
signals view-layer prototype, against the revised criteria in
`SIGNALS_BENCHMARK.md`.

Section 9 below is the *target* positioning, not measured fact; claims
like “< 80 KB” and competitor sizes are unverified until Phase 2.

---

## 11. Phase 2 Outcome (measured — see benchmarks/compare/SIZES.md)

Same-counter gzip (raw cargo wasm, identical release profile):
Ferrum 186,495 B · Sycamore 0.9.4 184,655 B · Yew 0.21 249,071 B ·
Leptos 0.7.8 (defaults) 271,295 B · Dioxus 0.6.3 355,913 B ·
bare wasm-bindgen+web-sys floor 132,761 B. `wasm-opt -Oz` saves only
1–3%. Feature-gating ferrum-web router/styling saved ~0 B on the
counter (LTO already stripped them) — kept for dep hygiene, not size.

Decisions recorded:

- **Hello-world target revised to ≤190,000 B gzip** (enforced by
  `benchmarks/compare/measure.sh` in CI). The inherited “150 KB 1.0
  target” and Phase 1 “<80 KB” are withdrawn: both are below the
  measured bindgen floor under the current pipeline.
- **js-framework-benchmark implemented** (`examples/js-framework-benchmark`)
  and timed against a vanilla baseline in headless Chrome with a local
  CDP harness (`benchmarks/js-framework/`): Ferrum correct on all ops,
  ~1.3–2.5× vanilla time on a 2-vCPU box (vdom re-render cost; `hide`
  is the worst op). No competitor krausest timings recorded — that
  needs the same harness against their ports; do not transplant
  published numbers.
- **CPU control**: committed `.cargo/config.toml` (`jobs = 2`,
  overridable with `-j`/`CARGO_BUILD_JOBS`); CONTRIBUTING.md documents
  `nice`/`taskset`/`cpulimit` options. CI passes explicit `-j`.
- Remaining size levers (not done, bounded upside ≤52 KB over floor):
  hooks-runtime `fmt`/panic-string diet, `strip` vs `wasm-opt`
  pipeline fix (trunk warning re `target_features`), twiggy
  attribution (tool unavailable in this env).

---

## 12. Phase 3 Outcome (correctness gaps)

Implemented and tested (native + headless Chrome):

- **Error boundaries** (`ErrorBoundary { fallback, on_error }` in
  `rsx!`, `VNode::ErrorBoundary`): component-render panics are caught
  (`catch_unwind_render`), recorded into the innermost boundary,
  reported to DevTools (`component_error`), and the subtree is replaced
  by the fallback; parent re-render retries. **Platform limit:**
  catching needs unwind-capable std — native tests pass; wasm32 std is
  abort-only without EH, and the release profile is `panic="abort"`,
  so browser panics abort (recorded-error path still renders fallback).
  This is a toolchain property, not a logic gap; revisiting requires
  the EH/unwind pipeline measured in Phase 2 follow-up.
- **Suspense** (`Suspense { fallback }`, `use_query_suspend`): suspended
  subtrees are DOM-detached but keep instances/hooks/subscriptions
  (found via test: naive unmount killed the query watcher and the
  boundary never recovered). SSR renders fallback inline; deferred
  streaming is **not** implemented and not claimed.
- **Async races**: `use_query` completions are generation-guarded;
  `invalidate()` during flight discards the result (tested). In-flight
  futures are not aborted (executor limitation, documented).
- **Effects**: ordering/cleanup guarantees documented in `hooks.rs`
  and pinned by tests (cleanup-before-rerun, reverse-order unmount
  cleanups, unchanged-deps skip).
- **Events**: per-node listeners retained with documented justification;
  `prevent_default`/`stop_propagation` flags now applied to the DOM
  event; listener diffing by `Rc` identity; **fixed a real bug** —
  web listener removal used the unstripped name (`"onclick"`), so
  listeners leaked (50× mount/unmount browser loop now passes).
  Passive listeners, IME-specific handling, and controlled-input
  cursor preservation remain open gaps.
- **Hydration**: mismatches produce `HydrationStats.warnings`
  (surfaced via `console.warn` in debug) with per-subtree client
  recovery; boundary/suspense hydration falls back to client mount
  (documented position limitation).
- **Panics in wasm**: opt-in `ferrum_web::init_panic_hook()`
  (`console_error_panic_hook`); deliberately not auto-installed
  (breaks `wasm-bindgen-test`’s hook when a caught panic unwinds).

Verification: `cargo test --workspace` green; `ferrum-testing`
phase3 suite 11/11; SSR boundary tests 3/3; `wasm-pack test`
(Chrome, headless) 20/20; clippy `-D warnings` and `cargo fmt` clean
on touched crates (workspace-wide re-verified at Phase 2 values).

---

## 13. Phase 4 Outcome (full-stack)

Delivered: `ferrum-axum` (SSR document/stream, static assets,
CSRF-guarded server-fn routing), `#[server]` macro + wasm client
transport in `ferrum-web`, hydration-state transfer
(`prime` + `<script id="ferrum-data">`), head/meta management in core
(SSR-emitted, CSR-applied with dedupe), and `examples/fullstack`
(Axum server + shared components + in-memory demo DB auth).

Verified end-to-end in headless Chrome: SSR page → hydration (single
meta tag after dedupe fix) → type credentials → `#[server]` login →
“signed in as ada”. HTTP-level: 403 without CSRF header, JSON
`Ok`/`Err` wire format, register/list, static asset serving.

Limits (documented, not hidden): demo auth is plain-text/in-memory;
trunk **release** builds currently fail in wasm-opt feature detection
(`strip=true` vs bulk-memory ops — dev trunk builds work); streaming
is in-order only, suspense falls back inline; no Actix, no edge
runtime support. `docs/DEPLOYMENT.md` covers static/SSR deployment.

---

## 14. Phase 5/6 Outcome (DX + ecosystem + UI)

Delivered: `ferrum new` git-dep templates (spa template compile-verified
against local crates), `ferrum fmt` (cargo fmt + conservative `rsx!`
re-indenter with tests), `#[derive(Route)]` typed routing
(`to_path`/`from_path`/`rules()`), `ferrum-web` platform helpers
(localStorage, node-ref registry + focus, file-upload access,
WebSocket/EventSource behind features, passive-listener suffix,
keyboard events on `FerrumEvent`, cursor-preserving controlled
inputs), `VirtualList`, Tabs keyboard navigation, Modal Escape.

UI redesign: `base_css()` global reset/typography/focus ring in
ferrum-styling (injected by web + SSR), pseudo-class scoped rules
(`css_hover!`/`css_focus!`) applied to Button/Input/Table, `--border`
token fixes, and a redesigned showcase (hero, light/dark toggle,
responsive card grid, interactive counter/input/tabs). Verified by
headless-Chrome screenshot and axe-core: **0 violations** on the
showcase page.

Still open (documented in ECOSYSTEM.md): DOM portals, i18n runtime,
animation/FLIP runtime, drag-and-drop helpers, IndexedDB wrapper,
trybuild UI snapshots for `rsx!` errors, state-preserving hot
patching in `ferrum dev` (rebuild+reload is the current behaviour).

---

## 15. Phase 7 outcome (ecosystem closure, in progress)

Precondition (user-directed, done first): the project license changed from
Apache-2.0 to **dual licensing** — AGPL-3.0-or-later open source plus a
separate commercial license from the copyright holder for use on non-AGPL
terms (see `LICENSING.md`/`COPYRIGHT`). Earlier Apache releases keep their
original terms for the code as distributed.

Delivered in this batch (closing §14 items, all natively tested):

- **DOM portals**: `VNode::Portal` + `Portal { to: "id" } { children }` in
  `rsx!`; `TreeRenderer` mounts/updates/hydrates/unmounts portal subtrees
  in the resolved target element (`Renderer::portal_target`, default
  inline fallback), implemented by the web backend (`getElementById`) and
  the headless backend. Missing target = inline fallback; a target that
  appears later takes over on next render (subtree remounts — targets are
  expected to be stable app-shell nodes). SSR renders children inline;
  hydration moves the (instance-preserving) DOM into the target. Portal
  children contribute no nodes at the logical position, so sibling
  reordering cannot rip them out. Tests: `ferrum-testing/tests/phase7.rs`
  (portal mount/update/unmount/reorder/hooks/hydration), SSR inline test.
- **i18n runtime**: `ferrum_core::i18n` — `Catalog`/`Translator` with
  locale fallback chain (`fr-ca → fr → default`), `{placeholder}`
  interpolation with `{{`/`}}` escapes, simplified `zero/one/other`
  plurals, and Context integration (`i18n_provider`/`use_i18n`) working
  in CSR, headless, and SSR. Unit + headless + SSR tests.
- **Signals hardening** (Phase 1 revisit criteria 1 & 3 + `batch`):
  `get()` is now sound clone-on-read (`with()` stays zero-clone);
  `batch()` defers and deduplicates; propagation is glitch-free —
  invalidation marks memos dirty and queues effects (memos prioritized),
  so effects never observe stale memos and run once per change
  (diamond/chained-memo tests pin zero glitch runs). Examples/bench
  updated to the owned-read API. Still open from the revisit list: the
  signals view layer and any pivot decision (unchanged: not default).
- **`rsx!` compile-fail doctests** in `ferrum-core` (unbalanced `rsx!`,
  `Portal` without `to:`, `Suspense` without `fallback:`) — the cheap
  stand-in for trybuild UI snapshots; exact-stderr snapshots remain open.

Still open after Phase 7: animation/FLIP runtime, drag-and-drop helpers,
IndexedDB wrapper, exact trybuild snapshots, state-preserving hot
patching in `ferrum dev`, streaming/deferred SSR suspense, wasm dynamic
`import()` code splitting (blocked on the component model), Actix.

**Phase 7 second batch (same phase, follow-up):** drag-and-drop helpers
(`ferrum_components::dnd`: `DragSession`, `Draggable`, `DropZone`,
`reorder` — catalog 41 → 44 with `Transition`), animation helpers
(`anim::flip_transform` FLIP math + `Transition` presence, one-frame
exit pending a timer runtime), IndexedDB wrapper (`ferrum_web::idb`,
feature `idb`, callback string-KV, wasm-verified), exact `rsx!`
compile-error snapshots via trybuild (`ferrum-macro/tests/ui`, 4 cases;
re-bless with `TRYBUILD=overwrite`), and `ferrum-actix` (Actix Web SSR
document/stream + CSRF-guarded `#[server]` routing + static assets,
mirroring `ferrum-axum`, 3 tests). Still genuinely blocked, unchanged:
state-preserving hot patching (needs wasm state transfer), deferred
streaming suspense (needs async SSR resolution), wasm dynamic-`import()`
code splitting (needs the component model).
