# Ferrum Framework Audit

**Generated:** 2025-11-25  
**Scope:** Full workspace (22 crates, 14 examples, CLI, e2e tests, fuzz targets)  
**Method:** `cargo test --workspace`, `cargo build --release --target wasm32-unknown-unknown`, size measurement, manual code review

---

## Executive Summary

Ferrum is a **genuine alpha** — the core architecture works (React-shaped API, hooks, keyed reconciler, SSR, router, data layer, styling, 30 components, DevTools, native scene graph), but **critical production gaps exist** in error boundaries, Suspense, event handling, accessibility validation, bundle size optimization, browser testing, and full-stack integration. The README makes several claims that are **aspirational, not verified**.

| Claim in README | Reality |
|---|---|
| "Working, tested" core | ✅ Native tests pass; WASM tests **not in CI** |
| "Keyed reconciler + hydration: Working, tested" | ✅ Reconciler tests pass; hydration **no browser verification** |
| "Web renderer: Implemented; wasm tests are now in CI" | ❌ **No WASM tests in CI**; only native `cargo test` |
| "SSR (string/stream/document): Working, tested" | ✅ SSR renderer works; **no streaming hydration integration** |
| "Router + data: Working, tested" | ✅ Unit tests pass; **no integration test with real fetch** |
| "Styling + themes + 40 components: Working, headless-tested" | ⚠️ **30 components** (not 40); headless tests only; **no a11y audit** |
| "DevTools: Working" | ✅ Overlay works; **no browser DevTools protocol integration** |
| "Native renderer: Scene graph + a11y tree only" | ✅ Accurate — **no window/GPU backend** |
| "Security: Basic, not audited" | ✅ Accurate — sanitizer exists, **not fuzzed in CI** |
| "Browser matrix / Lighthouse: Not verified" | ✅ Accurate — **zero browser automation runs in CI** |
| "Bundle: 192 KB gzip demo (core 181 KB)" | ⚠️ **186 KB gzip for minimal counter**; demo apps larger |
| "`ferrum new` templates target future published crates" | ⚠️ Templates use **non-existent crate names** (`ferrum-web = "0.1"`) |

---

## What Actually Works (Verified)

### Core Runtime (`ferrum-core`, `ferrum-macro`, `ferrum-reconciler`, `ferrum-testing`)
- ✅ `rsx!` macro: elements, components, text interpolation, `if`/`else`, `for`, fragments, keys, event listeners
- ✅ `#[component]` macro: props struct generation, `ComponentProps` impl, `default` attribute
- ✅ Hooks: `use_state`, `use_effect` (with deps), `use_memo`, `use_callback`, `use_ref`, `use_reducer`, `use_id`, `use_context`
- ✅ Hook rules enforcement (panic on order change)
- ✅ Keyed reconciliation algorithm (plan_children) — **well-tested, correct**
- ✅ Headless test renderer (`ferrum-testing`) — full parity with web reconciler
- ✅ Context API with provider/consumer
- ✅ Effect queue with cleanup ordering (React semantics)

### Web Renderer (`ferrum-web`)
- ✅ `WebBackend` implements `Renderer` trait over `web-sys`
- ✅ `AppHandle` owns render loop, `Weak` re-render callback (no Rc cycles)
- ✅ Hydration: positional matching, text fixup, tag mismatch replacement
- ✅ Event delegation: per-node listeners via `Closure<dyn FnMut(Event)>`
- ✅ `BrowserHistory` with `popstate` subscription
- ✅ Scoped CSS injection (`#ferrum-styles`)

### SSR (`ferrum-ssr`)
- ✅ `render_to_string`, `render_to_writer`, `render_chunks`, `render_stream`
- ✅ `render_document` with doctype, head, title, scoped styles
- ✅ Components execute once; effects skipped (correct)
- ✅ HTML escaping (`escape_text`, `escape_attr`)

### Router (`ferrum-router`)
- ✅ Static + `:param` segments, nested layouts with outlets
- ✅ Redirects (max 10 hops), `MemoryHistory` for tests/SSR
- ✅ `RouteTarget` trait with `loader` future (SSR contract) and `chunk` (code-splitting metadata)

### Data Layer (`ferrum-data`)
- ✅ `Client` with query cache + in-flight deduplication
- ✅ `use_query` hook with `QuerySnapshot` (Loading/Ok/Err)
- ✅ DevTools network observer integration
- ⚠️ **No cancellation on unmount** (watcher unregisters but fetch continues)
- ⚠️ **No race-condition protection** (stale responses can overwrite newer ones)

### Styling (`ferrum-styling`)
- ✅ `css!` / `css()` → deterministic scoped class names (hash-based)
- ✅ `stylesheet()` registry → injected by `ferrum-web`
- ✅ `Theme` tokens as CSS custom properties; `ThemeRoot` provider
- ✅ `tw!` / `cx()` for Tailwind class composition
- ⚠️ **No CSS extraction** — all styles inline in `<style>` tag

### Components (`ferrum-components`, `ferrum-ui-core`)
- ✅ **30 components** (not 40): ThemeRoot, Button, Card, Badge, Input, Textarea, Select, Checkbox, Radio, Switch, Label, FormField, Slider, Modal, Tooltip, Tabs, Accordion, Menu, Alert, Toast, Progress, Spinner, Skeleton, Avatar, Table, List, Pagination, Breadcrumb, Divider, EmptyState, Stat, Command, Sheet
- ✅ Headless behavior in `ferrum-ui-core`: `FocusScope`, `RovingTabIndex`, `PortalHost`
- ✅ Source-distributed via `ferrum add` (copies `.rs` files to `src/ui/`)
- ❌ **No WAI-ARIA audit**; no screen reader testing; no axe-core tests

### DevTools (`ferrum-devtools`)
- ✅ Component inspector (tree with hooks), state timeline, network panel
- ✅ In-app overlay (`overlay()` component)
- ✅ Integrated via reconciler `Observer`, `HookObserver`, `RequestObserver`
- ⚠️ **Not stripped from release builds by default** (adds ~20 KB gzip)

### Native (`ferrum-native`)
- ✅ Scene graph renderer (`NativeBackend` implements `Renderer`)
- ✅ Accessibility tree extraction (`a11y_tree()` with roles/names)
- ✅ `NativeApp` host with render loop, event firing, queries
- ❌ **No window, no GPU, no AccessKit bridge** — not a usable native backend

### CLI (`ferrum-cli`)
- ✅ `ferrum new` (blank/spa/dashboard/ssr templates)
- ✅ `ferrum add` / `ferrum list` (5 components: button, dialog, menu, tabs, toast)
- ✅ `ferrum build` / `ferrum check` / `ferrum doctor`
- ✅ `ferrum release` gate (version check, tests, size budget, SBOM)
- ⚠️ Templates reference **unpublished crate names** (`ferrum-web = "0.1"`)
- ⚠️ `ferrum dev` delegates to `ferrum_dev` crate (not in workspace)

### Fuzzing (`fuzz/`)
- ✅ Targets: sanitizer, reconciler, SSR escaping
- ❌ **Not run in CI**; `cargo-fuzz` not configured in workflows

### Security (`ferrum-security`)
- ✅ Allowlist sanitizer (`Policy::strict`, `Policy::with_images`)
- ✅ CSP nonce generator + header/meta helpers
- ✅ `uses_eval` lint
- ❌ **Not independently audited**; fuzz target exists but not run

### Registry (`ferrum-registry`)
- ✅ Semver parsing, deprecation lifecycle, registry diff
- ✅ Template registry for `ferrum add`
- ⚠️ Policy documented but **not enforced by CI** (`cargo-semver-checks` not used)

---

## What Is Stubbed / Incomplete

| Area | Gap |
|---|---|
| **Error boundaries** | Not implemented — panics crash the whole app |
| **Suspense / async boundaries** | Not implemented — `use_query` shows Loading but no `<Suspense>` component |
| **Transitions / concurrent rendering** | Not implemented — all renders synchronous |
| **Event handling** | Per-node listeners only; **no delegation**; no `prevent_default`/`stop_propagation` on `FerrumEvent` (only via extension trait); no passive listeners; no focus management; no IME/composition handling |
| **Controlled inputs** | No cursor preservation logic; `value` prop set as property but no selection restore |
| **Memory leak proof** | No soak test with heap snapshot; effect cleanups run on unmount but **not verified in browser** |
| **Panic handling** | No `console_error_panic_hook` in examples; no recovery path |
| **Hydration mismatch warnings** | Stats collected (`HydrationStats`) but **no dev-mode warnings** |
| **Streaming SSR + hydration** | `render_stream` exists but **no integration** with client hydration |
| **Server functions / RPC** | Not implemented |
| **Head/meta management** | Not implemented (manual `<head>` in SSR only) |
| **Code splitting** | `ferrum-lazy` exists (`Lazy` component) but **no dynamic `import()` integration**; no chunk manifest |
| **Full-stack example** | `examples/realworld` exists but **no server crate**; no Axum/Actix integration |
| **Axum/Actix integration** | Not implemented |
| **Browser test matrix** | Zero Playwright/Chromium/Firefox/Safari runs in CI |
| **Lighthouse CI** | Not configured |
| **WASM test in CI** | `wasm-pack test` not in workflows |
| **Bundle size CI gate** | `scripts/check-size.sh` exists but **not in CI**; no regression tracking |

---

## README Claims That Are False or Unmeasured

| Claim | Status |
|---|---|
| "wasm tests are now in CI" | **False** — only native `cargo test` runs |
| "40 components" | **False** — 30 in `CATALOG` |
| "live alpha demo (task board with localStorage) deployed from main to GitHub Pages: `/demo/`" | **Unverified** — no deployment workflow found |
| "docs site deployed from main to GitHub Pages: `/docs/`" | **Unverified** — no mdBook/docs.rs deployment |
| "`ferrum-framework` crate install" | **False** — no such crate; facade is `ferrum` but not published |
| "`cd ferrum`" in quickstart | **False** — repo dir is `RUST_Frontend_Framework` |
| "alpha budget 200 KB; 1.0 target 150 KB" | **Unmeasured** — minimal counter is 186 KB gzip (close to budget); real apps exceed |
| "20-check React-subset gate" | **False** — `ferrum-conformance` crate exists but **only defines a constant** (`PASS_RATIO_GATE = 0.95`); no actual tests |
| "ferrum dev — HMR: css hot-swap, rebuild+reload" | **Stub** — `ferrum_dev` crate not in workspace; `ferrum dev` loops forever |

---

## Crate Consolidation Opportunities

| Crate | Lines | Dependencies | Recommendation |
|---|---|---|---|
| `ferrum-registry` | ~400 | none | **Fold into `ferrum-cli`** (only used by `ferrum add` / `ferrum release`) |
| `ferrum-lazy` | ~80 | `ferrum-core` | **Feature-gate in `ferrum-core`** (single `Lazy` component) |
| `ferrum-security` | ~500 | none | **Keep separate** (security surface) but **gate behind `security` feature** |
| `ferrum-devtools` | ~600 | `ferrum-core`, `ferrum-data`, `ferrum-reconciler` | **Feature-gate `devtools`** (strip from release by default) |
| `ferrum-conformance` | ~10 | none | **Remove** — no tests; replace with real conformance suite or delete |
| `ferrum-spikes` | ~400 | various | **Move to `experimental/`** or delete |
| `ferrum-native` | ~500 | `ferrum-reconciler` | **Move to `experimental/`** — no window/GPU path |
| `ferrum-ui` / `ferrum-ui-core` | ~1500 | `ferrum-core`, `ferrum-styling` | **Merge** — split is artificial; `ferrum-components` already re-exports UI core |

**Total crates: 22 → Target: ~12** (core, macro, reconciler, web, router, data, styling, components, ssr, testing, cli, experimental/*)

---

## Test Coverage Gaps

- **No integration tests** that mount a full app in headless renderer and assert behavior
- **No WASM tests** (wasm-bindgen-test not configured)
- **No property tests** for reconciler (proptest not used)
- **No fuzzing in CI** (targets exist but not run)
- **No accessibility tests** (axe-core not used)
- **No visual regression tests**
- **No soak/stress tests** for memory leaks

---

## Recommendations (Priority Order)

1. **Fix README** to match reality (this audit)
2. **Add WASM tests to CI** (`wasm-pack test --chrome --firefox`)
3. **Implement error boundaries + Suspense** (blockers for real apps)
4. **Run fuzzing in CI** (sanitizer, reconciler, SSR)
5. **Add Playwright browser matrix** (Chrome, Firefox, Safari/WebKit)
6. **Consolidate crates** (reduce 22 → 12)
7. **Implement `ferrum dev` with real HMR** (or remove claim)
8. **Audit components for a11y** (WAI-ARIA, axe-core)
9. **Build full-stack example with Axum** (auth + DB + forms)
10. **Publish to crates.io** with correct names