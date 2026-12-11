# Phase 1: Signals Prototype — Measured Comparison

**Status:** Prototype implemented and measured. **Recommendation: NO-GO for
pivoting the default runtime yet; GO for continuing signals as an opt-in
prototype.** The size criterion in `docs/STRATEGY.md` is not met (and, with
the current toolchain configuration, is not attainable — see “Bundle floor”).
The propagation-performance criterion is met in spirit but is not directly
comparable to a vdom reorder (see caveats).

## What was built

- `crates/ferrum-signals` — dependency-free reactive core (797 lines incl.
  tests): `create_signal` (`ReadSignal`/`WriteSignal`), `create_memo`,
  `create_effect` (`EffectHandle::dispose`, `Root` for scoped disposal),
  `untrack`, `batch` (pass-through, documented limitation).
- Opt-in via the facade feature flag: `ferrum` crate, feature `signals`
  (`ferrum::signals::*`). Hooks runtime remains the default.
- `examples/signals-counter` — native, core-only demo.
- `examples/signals-counter-web` — WASM counter using **only**
  `ferrum-signals` + `wasm-bindgen` + `web-sys` direct DOM effects
  (no `ferrum-core`, no `ferrum-web`, no reconciler). This is the bundle
  measurement vehicle; it is not a proposed view-layer API.
- `crates/ferrum-bench/benches/signals.rs` — propagation benchmarks.

Not built (explicitly remaining): `rsx!` integration, a signal-driven
view/binding layer, `#[component]` auto-tracking variant. The prototype
therefore compares *state propagation + bundle floor*, not final DX.

## Reproduce

```bash
cargo test -p ferrum-signals
cargo bench -p ferrum-bench            # reconcile + signals + startup + soak
cargo run -p example-signals-counter
cargo build --release --target wasm32-unknown-unknown \
  -p example-counter-web -p example-signals-counter-web
gzip -c target/wasm32-unknown-unknown/release/example_counter_web.wasm | wc -c
gzip -c target/wasm32-unknown-unknown/release/example_signals_counter_web.wasm | wc -c
scripts/check-size.sh                  # hooks counter vs 200 KB alpha budget
```

These are single-run numbers on a shared, noisy Codespace (repeat runs varied ±20–50% on the vdom benches); treat orders of magnitude, not the third digit, as the finding.

Environment for the numbers below: x86_64 Linux (Codespace), `rustc 1.100.0`,
workspace release profile (`opt-level="z"`, `lto=true`, `codegen-units=1`,
`panic="abort"`, `strip=true`). WASM sizes are **raw `cargo` cdylib output** —
`wasm-opt` and the `wasm-bindgen` CLI were not available in this environment,
so no `-Oz` pass and no JS glue is included. All three WASM artifacts below
were built the same way, so the comparison is like-for-like.

## Propagation performance (native, release)

| Scenario | Result |
|---|---|
| signals counter: 10,000 `set`s + effect run each | 1.68 ms total (~0.2 µs/set), 10,001 runs |
| signals fan-out: 1,000 signals × 1 effect, set all | **0.181 ms** |
| signals memo: 10,000 sets + memo read each | 1.82 ms total (~0.2 µs/set) |
| signals list anti-pattern: 10 sets in 1,000-item vec, effect re-joins all | 0.648 ms, effect ran 11× (once per set — the thing per-item signals avoid) |
| hooks+vdom reconcile: 1,000 keyed children reordered (`reconcile` bench) | **2.079 ms/update** (83.17 ms / 40 updates) |
| hooks+vdom startup: mount 1,000 rows | 3.913 ms |

**Caveats (read before quoting):**

- The signals fan-out measures *propagation only* — no DOM writes. The
  reconcile bench measures component re-render + VNode construction for
  1,000 items + diff planning + headless-DOM moves. In a real signals app
  each effect would additionally write one DOM text node. The honest claim
  is “propagation is ~10× cheaper than a full vdom list re-render”, not
  “updates are 10× faster end-to-end”.
- The list bench intentionally demonstrates the anti-pattern (single
  `Vec` signal + whole-list effect). Per-item signals are the intended
  model; there is no per-item DOM integration in the prototype to measure.

## Bundle size (WASM, raw cargo cdylib, gzip)

| Artifact | Raw | gzip |
|---|---:|---:|
| Bare baseline: `wasm-bindgen` + `web-sys` only, sets one text node | 580,719 B | **132,761 B** |
| Signals counter (`example-signals-counter-web`) | 719,644 B | **168,878 B** |
| Hooks+vdom counter (`example-counter-web`, via `ferrum-web`) | 763,389 B | **186,469 B** |

Findings:

1. **The floor is the bindgen/std stack, not the framework.** A bare
   hello-world is already ~133 KB gzip in this configuration. The
   STRATEGY target “< 80 KB hello-world” is therefore unattainable
   without changing the toolchain pipeline (e.g. `wasm-opt -Oz`,
   `wasm-bindgen --target web` glue differences, or a different
   std/bindgen configuration) — it must be re-derived after Phase 2
   measures the optimized pipeline, not asserted now.
2. Signals does win, modestly: **186,469 → 168,878 B (−9.4%)** for the
   same counter app, and ~36 KB of that is the signals crate + direct-DOM
   code over the bare baseline vs ~54 KB of framework over baseline for
   hooks+vdom. The absolute saving is small because both pay the floor.
3. The STRATEGY go/no-go criterion “< 100 KB gzip hello-world” is
   **not met** (168,878 B) and could not have been met by any crate on
   this stack. Criterion revised: re-measure after `wasm-opt -Oz` is in
   the size pipeline (Phase 2), comparing all frameworks under the same
   pipeline.

## Ergonomics (honest)

| | Hooks + vdom (today) | Signals prototype |
|---|---|---|
| Counter state | `use_state` in `#[component]`; setter closure cloned into handlers | `create_signal`; `ReadSignal`/`WriteSignal` split handles |
| Derived state | `use_memo(deps)` — manual dependency list | `create_memo` — automatic tracking of reads |
| Effects | `use_effect(f, deps)` — manual deps, cleanup returned | `create_effect(f)` — automatic tracking, cleanup returned |
| View | `rsx!` declarative (real DX win) | Direct imperative DOM in the example (57 lines, worse DX) — **no view layer yet** |
| Rules | Hook order/count enforced at runtime (panic) | No order rules; reads anywhere track |
| LOC (counter, view+state) | `examples/shared` (16) + `counter-web` (27) = 43 | `signals-counter-web` = 57 (incl. imperative DOM plumbing) |

Signals clearly simplify *state logic*; without an `rsx!`/binding layer
they regress *view construction*. A pivot decision needs the view layer
prototyped, which is future work — not claimed here.

## Known prototype limitations / correctness risks

1. **`Signal::get()` soundness — FIXED in Phase 7.** `get()` now returns
   an owned clone (`T: Clone`); `with()` remains the zero-clone
   borrow-scoped read. The prototype's raw-pointer `&T` return is
   removed. Breaking for prototype users: `*sig.get()` → `sig.get()`.
2. **Diamond glitches — FIXED in Phase 7.** Invalidation marks memos
   dirty and queues effects deduplicated (memos before effects); memos
   recompute lazily on read. Remaining limit: self-triggering effects
   (setting a signal read during their own run) are not re-queued.
3. **`batch()` — IMPLEMENTED in Phase 7.** Notifications defer to the
   outermost batch exit; effects run once with final values.
4. Memos recompute lazily on read after invalidation (Phase 7); effects
   run from the scheduling queue, still synchronous with the outermost
   `set()`/`batch()` exit.
5. Single-threaded only; no SSR/hydration story for signals yet.

## Recommendation

**Keep hooks+vdom as the default runtime. Keep `ferrum-signals` as an
opt-in prototype** (`signals` feature on the facade, default off).

Rationale: propagation cost strongly favours signals (0.18 ms fan-out vs
2.08 ms vdom reorder, caveats above), but (a) bundle advantage at
hello-world scale is only −9% because the bindgen floor dominates,
(b) there is no signals view layer, (c) formerly `get()` soundness and diamond
glitches — both fixed in Phase 7, verified by tests. Pivoting the default
now would still trade a working renderer for a reactive core with no view
layer.

**Revisit after:** (1) Phase 2 size pipeline (`wasm-opt -Oz`, twiggy/
cargo-bloat attribution, competitor hello-worlds under identical flags);
(2) a signal-binding view layer over `rsx!` or a `view!` macro with the
counter/todo examples re-built on it; (3) sound read API + levelled
propagation. Success criteria to re-decide then: signals app ≤ hooks app
size under the optimized pipeline **and** ≥3× faster end-to-end
counter/todo updates in a real (headless) DOM, with zero glitch runs
observed in the diamond test.

(Phase 7 update: criteria (3) sound read API + glitch-free propagation
are now met and tested natively; criteria (1) optimized-pipeline size and
(2) the view layer remain open, so the NO-GO-for-pivot decision stands
until those land.)
