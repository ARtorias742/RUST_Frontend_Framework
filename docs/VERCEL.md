# Vercel

> Not committed (`.gitignore` → `/docs/`).

`vercel.json` runs one service:

```json
{
  "services": {
    "website-next": { "root": "website-next", "framework": "nextjs" }
  },
  "rewrites": [
    { "source": "/(.*)", "destination": { "service": "website-next" } }
  ]
}
```

`ferrum-cli` is not a service (CLI binary). No bindings (no service-to-service
calls). Docs/demo are external GitHub Pages links.

Deploy:

```bash
npm install -g vercel
vercel login
vercel --prod
```