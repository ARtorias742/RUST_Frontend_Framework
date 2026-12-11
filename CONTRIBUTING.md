# Contributing to Ferrum

Ferrum is a public **0.1 alpha**. The architecture is stable enough to build
on; the API is not. Contributions that make the alpha more credible are the
most valuable right now.

## Ground rules

- Be respectful. See [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).
- Discuss large changes in an issue first (especially public API changes).
- Keep the renderer-agnostic boundary: `ferrum-core` must not depend on a
  backend, and backends must not depend on each other.
- No `unsafe` in the facade or core; justify any `unsafe` in a comment.
- Update tests and docs in the same PR.

## Licensing of contributions

Ferrum is dual-licensed: AGPL-3.0-or-later (open source) and a separate
commercial license from the copyright holder. See `LICENSING.md`. By
submitting a contribution you agree that it is licensed under
AGPL-3.0-or-later and that the copyright holder may sublicense it under
commercial terms as well; you must have the right to grant this (including
employer permission where applicable). If you cannot agree, say so before
contributing.

## Development

```bash
rustup target add wasm32-unknown-unknown
cargo test --workspace
cargo bench -p ferrum-bench
```

Browser and E2E suites:

```bash
scripts/wasm-test.sh   # needs wasm-pack + Chrome/Firefox
scripts/e2e.sh         # needs trunk + Playwright
```

## Limiting CPU during builds

Cargo defaults to one rustc job per CPU core, and release/LTO builds
(`codegen-units = 1`) then peg every core at 100% — on a 2 vCPU
Codespace/devcontainer that starves VS Code and the agent. This repo
ships `.cargo/config.toml` with `build.jobs = 2` to soften that.
Controls, from least to most invasive:

```bash
# 1. Per-command parallelism (0 = all cores) — simplest, use this first
cargo build -j 1
cargo build -j 2            # this workspace's committed default

# 2. Environment variable for a whole shell session
export CARGO_BUILD_JOBS=1

# 3. Lower scheduling priority (editor stays responsive even at -j2)
nice -n 10 cargo build      # cargo itself; children inherit the niceness
nice -n 19 cargo build      # maximally deferential

# 4. Pin to specific cores (leave core 0 for the editor/OS)
taskset -c 1 cargo build -j 1

# 5. Runtime CPU cap in percent (needs `cpulimit` installed; SIGSTOP-based)
cpulimit -l 50 -f cargo build
```

Notes:

- Load average above core count right after a build is normal decay,
  not a runaway process: check with `ps aux --sort=-%cpu | head`
  (watch for repeated `rustc`/`cargo` lines) before killing anything.
- VS Code + rust-analyzer also burn CPU on the `target/` tree. Exclude
  it from watchers/search (`files.watcherExclude`, `search.exclude`
  for `**/target/**`) in your local `.vscode/settings.json` (gitignored).
- `cargo bench -p ferrum-bench` is intentionally brief; the heavy CPU
  consumers are `--release` builds, LTO, and `cargo install`.
- CI passes an explicit `-j`, so the committed default does not slow
  runners.

## What to work on

Good first issues:

- A real native backend spike (winit + wgpu + AccessKit).
- More conformance checks (error boundaries, Suspense-like boundaries).
- Browser E2E coverage and visual baselines.
- Docs site and tutorials.
- crates.io release plumbing and signed artifacts.

## Pull requests

1. Fork and create a branch.
2. Keep the diff focused; one logical change per PR.
3. Add or update tests.
4. Run `cargo test --workspace` and `cargo fmt --check`.
5. Describe the user-visible change and any API impact.

## API policy (0.1)

- Breaking changes are allowed in minor releases.
- Every breaking change needs a `CHANGELOG.md` entry and a migration note.
- The `ferrum` facade is the only stability boundary; internal crates may
  change freely.