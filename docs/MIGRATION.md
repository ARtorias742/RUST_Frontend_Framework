# Ferrum vs. the alternatives — honest tradeoffs

Measured bundle numbers are in `benchmarks/compare/SIZES.md`
(same counter app, same release profile, raw `cargo` WASM gzip).
Reactivity numbers are in `docs/SIGNALS_BENCHMARK.md`.
Everything else here is qualitative — read the linked measurements
before quoting sizes.

| | Ferrum (today) | Leptos | Dioxus | Yew | Sycamore | React (JS) |
|---|---|---|---|---|---|---|
| Model | Hooks + keyed vdom (signals prototype opt-in) | Signals, fine-grained | Hooks-like + vdom | Components + hooks | Signals + view tree | Hooks + vdom |
| Counter gzip (measured) | 189,926 B | 271,295 B (0.7 defaults) | 355,913 B (0.6 web) | 249,071 B (0.21 csr) | 184,655 B (0.9.4) | n/a (JS) |
| SSR | Yes (string/stream/document) | Yes | Yes | Via wasm-ssr crates | Yes | Yes (Next etc.) |
| Full-stack/RPC | Axum + `#[server]` (demo-grade auth in example) | Leptos server fns (mature) | Fullstack (mature) | Separate backend | Separate backend | Server actions etc. |
| Ecosystem size | Small (alpha) | Large | Large | Large | Small | Largest |
| JS toolchain needed to build apps | None for components; trunk/wasm-pack for serving | Leptos tooling (cargo-leptos) | dx CLI | trunk/wasm-pack | wasm-bindgen | Node toolchain |

## For React developers

- `#[component]` + `rsx!` + `use_state`/`use_effect` will feel familiar;
  the differences bite in the usual Rust places: props are a struct
  (missing/unknown fields are compile errors), effects take explicit
  deps (hashed), and there is no `ref`/`forwardRef` (use the
  `data-ferrum-ref` registry, see ECOSYSTEM.md).
- There is no JSX tooling, no npm, and no React compatibility layer —
  that is deliberate (see STRATEGY non-goals). JS libraries are reached
  via wasm-bindgen externs.
- Server components / RSC equivalents do not exist; SSR is one-pass
  string/stream rendering with hydration.

## For Leptos users

- Ferrum’s default model is hooks+vdom, *not* fine-grained signals.
  A signals core exists (`ferrum-signals`, feature `signals`) and
  measured ~10× cheaper propagation (excluding DOM writes) at −9%
  bundle, but has no view layer yet — switching cost is real, and the
  default has not pivoted (SIGNALS_BENCHMARK.md).
- If fine-grained DOM updates are your deciding factor, Leptos is the
  more mature choice today; Ferrum’s bet is the full-stack/dev
  experience around Axum + hooks ergonomics.

## For Dioxus users

- Similar component/hook shape, smaller default bundle in our
  measurement (186–190 KB vs 356 KB for the same counter, features as
  noted in SIZES.md). Dioxus is ahead on desktop/mobile targets and
  tooling maturity; Ferrum is web-only by design (native backend is
  frozen in `experimental/`).
- Dioxus-style signals exist only as the opt-in prototype here.

## For Yew/Sycamore users

- Yew: Ferrum’s hooks API is closer to React than Yew’s component
  lifecycle; bundle measured smaller. Yew has the larger ecosystem.
- Sycamore: closest measured bundle (≈184.7 KB vs Ferrum ≈189.9 KB
  post-Phase-3/4) and also signals-based. Ferrum differentiates on
  Axum full-stack integration and the hooks-shaped API; if you want
  proven signals with minimal runtime, Sycamore/Leptos are safer today.

## What Ferrum is actually competing on

Per `docs/STRATEGY.md`: smallest *complete* Rust web stack (vdom +
router + data + styling + SSR/hydration + Axum RPC) with no JS
toolchain in the component code — not React compatibility, not
native GPU, not the absolute smallest hello-world (the wasm-bindgen
floor dominates everyone, see SIZES.md).
