# VS Code Extension

> Not committed (`.gitignore` → `/docs/`).

```bash
cd vscode-extension
npm install
npm run build
npm run package     # ferrum-0.1.0.vsix
code --install-extension ferrum-0.1.0.vsix
```

Commands: `Ferrum: Start dev server`, `Build`, `Check`, `New app`,
`Open docs/demo`, `Show panel`.

Settings: `ferrum.cliPath`, `ferrum.devPort`.

Snippets: `ferrum-component`, `ferrum-rsx`, `ferrum-use-state`,
`ferrum-use-effect`.

Develop with `npm run watch` + F5. Publish with
`npx vsce publish -p <VSCE_PAT>`.