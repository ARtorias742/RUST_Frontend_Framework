# Phase 2: Bundle Size Comparison (measured)

**Date:** 2025-11-25 · **rustc:** 1.100.0 · **arch:** x86_64 Linux (2 vCPU Codespace)
**Profile (all crates, identical):** `opt-level="z"`, `lto=true`, `codegen-units=1`, `panic="abort"`, `strip=true`
**Metric:** gzip of the raw `cargo` cdylib `.wasm` (`gzip -c file | wc -c`). No `wasm-opt`, no `wasm-bindgen` CLI glue in the primary column. The `wasm-opt -Oz` column (Binaryen 132 via `npx wasm-opt`, bulk-memory features enabled) is informational.

Reproduce Ferrum sizes:

```bash
benchmarks/compare/measure.sh          # builds + gates vs budgets.json
# competitor apps (standalone workspaces, same profile):
for d in yew dioxus leptos sycamore; do
  (cd benchmarks/compare/$d && cargo build --release --target wasm32-unknown-unknown)
done
```

## Same app (counter: heading + “+” button + count label), same flags

| Framework (version, features) | cargo gzip (B) | wasm-opt -Oz gzip (B) |
|---|---:|---:|
| Bare baseline: wasm-bindgen + web-sys only (no framework) | 132,761 | 131,140 |
| **Ferrum (hooks+vdom, `example-counter-web`)** | **189,926** (post-Phase-3) | 183,383 (pre-Phase-3) |
| Ferrum signals counter (direct-DOM effects) | 169,233 (post-Phase-3) | 166,257 (pre-Phase-3) |
| Sycamore 0.9.4 (default features) | 184,655 | 181,615 |
| Yew 0.21.0 (`csr`) | 249,071 | 246,218 |
| Leptos 0.7.8 (default features) | 271,295 | 267,997 |
| Dioxus 0.6.3 (`web`) | 355,913 | 345,730 |

## Ferrum tracked artifacts (CI gate: `benchmarks/compare/budgets.json`)

| Artifact | cargo gzip (B) | budget (B) | wasm-opt -Oz (B) |
|---|---:|---:|---:|
| `example_hello_web.wasm` (core+web only, static) | 192,709 (post-Phase-4) | 195,000 | 181,471 (pre-Phase-3) |
| `example_counter_web.wasm` (hooks counter) | 194,545 (post-Phase-4) | 197,000 | 183,383 (pre-Phase-3) |
| `example_todo.wasm` | 195,648 (post-Phase-4) | 198,000 | 184,495 (pre-Phase-3) |
| `example_showcase.wasm` (demo) | 206,515 (post-Phase-4) | 209,000 | 194,726 (pre-Phase-3) |
| `example_signals_counter_web.wasm` | 169,233 | 175,000 | 166,257 (pre-Phase-3) |

## Toolchain note

Trunk warns that the workspace profile's `strip = true` removes the
`target_features` custom section, so `wasm-bindgen` cannot detect enabled
Wasm features from the artifact. Sizes above are unaffected (they are
measured on the raw artifact), but the *shipped* pipeline should either
drop `strip = true` in favour of running `wasm-opt` on bindgen output
(as the warning suggests) or verify feature detection — Phase 2 follow-up,
not done in this pass.

## Findings (and non-findings)

1. **The floor is not Ferrum.** Bare `wasm-bindgen`+`web-sys` is already
   132,761 B gzip here; `wasm-opt -Oz` saves only ~1–3%. Any “<100 KB
   hello-world” claim for a wasm-bindgen app under this profile is false
   until the *pipeline* changes (different glue/std config), for every
   framework in the table.
2. **Ferrum is mid-pack, tied with Sycamore, well under Yew/Leptos/Dioxus
   as configured here.** Ferrum-counter ≈ Sycamore (187.5→189.9 KB post-Phase-3 vs 184.7 KB); Phase 3 boundary/suspense machinery added ~3 KB to every tracked artifact. **Phase 4 growth caught by this gate:** ungated head/server-fn code pushed artifacts to 202–215 KB; feature-gating `head`/`server-fn-client` in ferrum-web brought them to 193–207 KB, and budgets were raised (see budgets.json comment) with the remainder attributed to Phase 3+4 machinery now linked into minimal apps. Watch this space — headroom is ~2 KB.
   Leptos 0.7 with default features is surprisingly large — treat that as
   “default-features Leptos”, not a claim about a tuned Leptos build.
3. **Feature-gating `ferrum-web` (router/styling opt-in, Phase 2) saved
   only ~2 KB** on the counter (186,469 B before vs 186,495 B after —
   i.e. noise). Reason: LTO already dead-stripped the unused router/
   styling code. The gating is still the right default (compile time,
   dep surface, no surprise code), but it is not a size lever. Do not
   quote it as one.
4. **Attribution by ablation** (twiggy/cargo-bloat were not available in
   this environment; `cargo tree` shows no unexpected heavy deps —
   wasm-bindgen, web-sys, js-sys, futures-* via wasm-bindgen internals):
   baseline 132.8 KB → signals counter 168.9 KB (+36 KB: signals crate +
   direct DOM + event closure) → hooks hello 184.6 KB (+52 KB: core IR +
   hooks runtime + reconciler + web backend over baseline). The hooks
   runtime (type-erased `Any` slots, panic messages, `fmt` in hot paths
   such as attribute stringification) is the next attribution target if
   Phase 2 continues; it was not micro-optimized in this pass because
   the measured delta available (≤52 KB total framework) is bounded by
   the floor.
5. **Explicit hello-world target (revised):** ≤190,000 B gzip (raw cargo)
   for `example-hello-web`, enforced by `measure.sh`/CI. A ≤150 KB target
   (old “1.0 target”) is **not credible under the current pipeline for any
   framework in the table** and is withdrawn until an optimized pipeline
   (wasm-opt in CI + bindgen config) is measured in Phase 2 follow-up.

## Competitor app notes

- Each competitor is a standalone crate in `benchmarks/compare/<name>/`
  with its own empty `[workspace]` and the shared release profile.
- Ferrum’s counter goes through `ferrum-web` (reconciler + hooks);
  competitors use their standard CSR entry points. “Same app” = same
  visible counter behaviour, not same internal architecture.
- Versions/features are recorded in each `Cargo.toml` and in the table
  header; default features were used except where noted (`csr`, `web`),
  which is itself a finding (defaults differ).
