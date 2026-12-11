# Running Ferrum Locally

> Not committed (`.gitignore` → `/docs/`).

## Prerequisites

```bash
rustup target add wasm32-unknown-unknown
cargo install trunk
# optional
cargo install wasm-pack mdbook
```

## Native examples

```bash
cargo run -p example-counter
cargo run -p example-hooks
cargo run -p example-native
cargo run -p example-ssr
```

## Web examples

```bash
cd examples/realworld && trunk serve
# or counter-web, todo, form, spa, devtools, showcase, dashboard, blog
```

## HMR dev server

```bash
cd examples/todo
cargo run -p ferrum-cli -- dev --port 8080
```

## Tests / quality

```bash
cargo test --workspace
cargo test -p ferrum-conformance -- --nocapture
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
```

## Ferrum UI

```bash
ferrum list
ferrum add button dialog menu tabs toast --dir src/ui
ferrum add --diff button
```

## Benches / size

```bash
cargo bench -p ferrum-bench
cargo build --release --target wasm32-unknown-unknown -p example-realworld
scripts/check-size.sh target/wasm32-unknown-unknown/release/example_realworld.wasm 200
```

## Docs site

```bash
mdbook serve website
```

## Troubleshooting

| Issue | Fix |
|---|---|
| `trunk` missing | `cargo install trunk` |
| wasm target missing | `rustup target add wasm32-unknown-unknown` |
| port busy | `--port 8081` |
| blank page | check `#app` in `index.html` |
| `ferrum add` unknown | `ferrum list` |