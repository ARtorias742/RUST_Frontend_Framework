# js-framework-benchmark (krausest-style, keyed) — Ferrum + vanilla

Ferrum implementation: `examples/js-framework-benchmark` (hooks + keyed
reconciler, standard krausest button ids `#run #add #update #select
#swap #remove #hide #clear`, 1,000-row table keyed by row id).
Vanilla baseline: `vanilla/index.html` in this directory (own implementation,
same DOM shape and operations; `innerHTML` string building for create/append,
direct DOM ops elsewhere — the usual vanilla-keyed approach).

This is **not** the official krausest driver: timings below use
`timeit.mjs` (click → 2×`requestAnimationFrame`, median of 3 rounds) on
headless Chrome in a shared 2-vCPU Codespace. Use it to reproduce locally
and compare relative ordering, not to quote against published krausest
numbers from other machines.

## Reproduce

```bash
# Ferrum app
cargo build --release --target wasm32-unknown-unknown -p example-js-framework-benchmark
# (or) trunk:  cd examples/js-framework-benchmark && trunk build --release --dist /tmp/jsf-dist
python3 -m http.server 8931 --directory /tmp/jsf-dist &
python3 -m http.server 8932 --directory benchmarks/js-framework/vanilla &

google-chrome --headless=new --no-sandbox --disable-gpu \
  --remote-debugging-port=9222 about:blank &
node benchmarks/js-framework/timeit.mjs http://127.0.0.1:8931/ ferrum
node benchmarks/js-framework/timeit.mjs http://127.0.0.1:8932/ vanilla
```

On small machines, cap build parallelism first (see CONTRIBUTING.md
“Limiting CPU during builds”): `CARGO_BUILD_JOBS=1 nice -n 10 cargo …`.

## Measured results (2025-11-25, headless Chrome, 2-vCPU Codespace)

Median ms per operation (click + 2 rAF; ~30 ms floor is rAF pacing in
headless mode and affects both):

| op | Ferrum | Vanilla (this repo) |
|---|---:|---:|
| run (create 1,000) | 181.50 | 99.60 |
| update (every 10th) | 83.10 | 49.40 |
| select (every 10th) | 42.40 | 33.60 |
| swap (2nd ↔ 1000th) | 66.80 | 32.70 |
| remove (every 10th) | 53.20 | 33.30 |
| add (append 1,000) | 183.30 | 116.60 |
| hide (all rows) | 82.10 | 33.40 |

Raw runs and assertions (rows after clear = 0 for both) are printed by
`timeit.mjs`; re-running will differ (±20–50% on this box). First round
includes JIT/warmup and is consistently slowest for Ferrum.

## Reading of the results

- Ferrum completes every operation correctly (row counts verified by the
  harness) at roughly **1.3–2.5× the vanilla time** on this machine.
  The gap is the expected vdom cost: every op re-renders the component
  and rebuilds 1,000 `VNode`s (plus, for `run`/`add`, the string labels)
  before keyed reconciliation touches the DOM. Vanilla create/append via
  one `innerHTML` string is hard to beat.
- `hide` is disproportionately slow for Ferrum (82 ms) because clearing
  1,000 rows goes through full reconciliation/unmount (listener teardown
  per row) rather than one `innerHTML=""`.
- No results for Leptos/Dioxus/Yew/Sycamore are recorded here: a fair
  table needs the same harness driven against those apps on the same
  machine, which was out of scope/budget for this pass. Do not copy
  published krausest numbers into this table — machines and drivers
  differ. The harness above accepts any app URL, so adding them is
  mechanical (build each framework’s krausest port, serve, run timeit).

## Bundle size of the Ferrum bench app

`example_js_framework_benchmark.wasm`: 194,052 B gzip (raw cargo build,
same flags as `benchmarks/compare/SIZES.md`). Not size-gated in
`budgets.json` (bench app, not a shipped example), but tracked there
by hand if it changes materially.
