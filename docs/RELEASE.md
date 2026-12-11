# Release Guide (0.1.0-alpha)

> Not committed (`.gitignore` → `/docs/`).

## Gate

```bash
scripts/alpha-check.sh
```

## Artifacts

```bash
mkdir -p dist
cargo build --release --target wasm32-unknown-unknown -p example-realworld
cp target/wasm32-unknown-unknown/release/example_realworld.wasm dist/
cargo run -q -p ferrum-cli -- release --version 0.1.0 --sbom-only
cp target/sbom/ferrum-0.1.0.cdx.json dist/
(cd dist && sha256sum example_realworld.wasm > SHA256SUMS)
```

## VS Code

```bash
cd vscode-extension
npm install
npm run build
npm run package
cp ferrum-0.1.0.vsix ../dist/
```

## Tag / push

```bash
git add .gitignore README.md Cargo.toml Cargo.lock crates examples scripts website website-next vscode-extension .github
git commit -m "release: v0.1.0-alpha"
git tag -a v0.1.0-alpha -m "Ferrum 0.1.0-alpha"
git push origin main --follow-tags
```

Docs stay uncommitted. Pushing the tag triggers the release workflow
(wasm, SBOM, VSIX, checksums, GitHub release). crates.io publish needs
`CARGO_REGISTRY_TOKEN`.